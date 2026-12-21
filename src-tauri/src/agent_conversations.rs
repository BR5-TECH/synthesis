//! Holding a conversation with an agent. This module carries two specifications:
//! `specifications/core/AGC-agent-conversations.md`, which is how a conversation
//! reaches an agent — the commands, the turn's lifecycle, the per-kind context
//! builders, and the delivery of what comes back — and
//! `specifications/ai/CVL-conversation-loop.md`, which is how the conversation is
//! actually held: the prompt, the tools, the rounds, the retries, and the logging.
//!
//! When an author addresses one of the project's enrolled personas
//! (`crate::agents`) from a conversational surface, this module takes that
//! message, assembles the context a participant in that surface would have,
//! calls the agent's model through the endpoint `crate::ai_api` resolves for it,
//! and delivers the answer back into the surface the question came from — as an
//! ordinary contribution by an agent participant rather than as a notification
//! about one.
//!
//! Three properties shape the code below:
//!
//! - **A turn is never refused for load** (AGC-FR-03). Any number may be in
//!   flight in one conversation, for one agent, and across the application. A
//!   concurrency bound *delays* the call; it never declines the dispatch, on the
//!   principle that a participant asked a second question is answered rather
//!   than silenced.
//! - **Context assembly is a builder per origin kind** (AGC-FR-05). What a
//!   conversation carries differs by the surface it happens in, so adding a
//!   surface adds an origin kind and a builder and changes no command signature.
//! - **One seam reaches the network** (CVL-FR-11). [`CompletionSeam`] is the
//!   only place a model is called, and it is driven through `rig`'s own
//!   completion-model abstraction — so a build under test substitutes a scripted
//!   model wholesale rather than intercepting a URL, and the whole suite runs
//!   with no request leaving the machine and no token spent.
//!
//! A turn is otherwise invisible: it runs on a thread of its own, it answers
//! into a surface the author may not be looking at, and everything interesting
//! about it — which provider carried it, how long the model took, why it
//! produced nothing — is gone the moment it terminates. So each stage reports
//! itself to `crate::logging` under the `ai` domain (`remote` as well wherever
//! the network is involved), which is what the Logs panel reads.
//!
//! **Nothing a participant wrote is logged, and no key ever is** (AGC-FR-26).
//! The records carry the *shape* of the conversation — section tags, character
//! counts, a truncation flag, a duration, a typed failure — and never a body, a
//! prompt, a reply, or a credential: the logging facility redacts nothing
//! (LGC-FR-16), and an exported record travels as far as the bug report it is
//! attached to.

use crate::project_scope::ProjectStores;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::agents::{self, Agent};
use crate::ai_api::{self, reasoning_label, AiApiCall, AiApiIntegrations};
use crate::comments::{self, Discussion, DiscussionTarget, Participant};

/// The roots a turn reads (AGC-FR-06, `CMS-comments-storage.md` CMS-FR-01).
///
/// `worktree` is the active worktree, which holds the material under discussion
/// — an artifact. `synthesis` is the synthesis root, which holds a draft and a
/// note (`SBS-synthesis-branch-storage.md` SBS-FR-HQEU). `store` is the
/// repository machine store, which holds the conversation itself and its
/// attachments (`RMS-repository-machine-storage.md` RMS-FR-MVDU). They are
/// carried as one value so no builder can read a conversation from a worktree,
/// or material from a store, by picking the wrong parameter.
#[derive(Clone, Copy)]
pub struct Roots<'a> {
    pub worktree: &'a crate::fs::RootFs,
    pub synthesis: &'a crate::fs::RootFs,
    pub store: &'a crate::fs::RootFs,
}

/// [`Roots`] owned, for a value that outlives the call that built it — a turn's
/// plan, and a tool bound to a conversation for the whole of a turn.
#[derive(Clone)]
pub struct OwnedRoots {
    pub worktree: crate::fs::RootFs,
    pub synthesis: crate::fs::RootFs,
    pub store: crate::fs::RootFs,
}

impl OwnedRoots {
    /// The roots of a project that has no `synthesis` branch: the synthesis root
    /// is the worktree.
    pub fn new(worktree: crate::fs::RootFs, store: crate::fs::RootFs) -> OwnedRoots {
        OwnedRoots { synthesis: worktree.clone(), worktree, store }
    }

    /// The same roots with the synthesis root named.
    pub fn with_synthesis(mut self, synthesis: crate::fs::RootFs) -> OwnedRoots {
        self.synthesis = synthesis;
        self
    }

    pub fn borrowed(&self) -> Roots<'_> {
        Roots { worktree: &self.worktree, synthesis: &self.synthesis, store: &self.store }
    }
}

impl<'a> Roots<'a> {
    /// The roots of a project that has no `synthesis` branch: the synthesis root
    /// is the worktree.
    pub fn new(worktree: &'a crate::fs::RootFs, store: &'a crate::fs::RootFs) -> Roots<'a> {
        Roots { worktree, synthesis: worktree, store }
    }

    /// The same roots with the synthesis root named.
    pub fn with_synthesis(mut self, synthesis: &'a crate::fs::RootFs) -> Roots<'a> {
        self.synthesis = synthesis;
        self
    }

    /// The pair a test builds over one temporary directory, which serves as
    /// both the worktree and the store.
    #[cfg(test)]
    pub fn same(root: &'a crate::fs::RootFs) -> Roots<'a> {
        Roots { worktree: root, synthesis: root, store: root }
    }

    pub fn owned(&self) -> OwnedRoots {
        OwnedRoots {
            worktree: self.worktree.clone(),
            synthesis: self.synthesis.clone(),
            store: self.store.clone(),
        }
    }
}
use crate::global_settings::GlobalSettingsStore;
use crate::log_fields;
use crate::logging::{self, Domain, LogBuffer};
use crate::notes::now_rfc3339;
use crate::progress::{self, OperationId, OperationState, ProgressRegistry};
use crate::project::ProjectState;
use crate::scanning;

// ---------------------------------------------------------------------------
// The module's parts
// ---------------------------------------------------------------------------
//
// One module, in files. Each part carries `use super::*`, so it reads the
// imports above and every other part's items exactly as one file did, and each
// part's items are re-exported here — a caller outside names
// `crate::agent_conversations::X` and nothing else changes.
//
// Three things stay in this file because a test reads this file as text and
// would otherwise guard nothing: the four prompt templates and their
// `include_str!` (`tests/request_shape.rs`), the three commands that test names
// (`dispatch_agent_turn`, `cancel_agent_turn`, `list_agent_turns`), and
// [`conversation_tools`], whose exclusive attachment of the two proposal tools
// is read by `crate::tools::propose_prompt_changes`.

mod advisors;
mod authority;
mod builders;
mod cancellation;
mod change_material;
mod citation_markers;
mod compaction;
mod context_figures;
mod delivery;
mod dispatch;
pub mod document_language;
mod estimate;
mod factory_context;
mod failures;
mod flow_context;
mod groups;
mod image_probe;
mod key_input;
pub(crate) mod map_context;
mod material;
mod native_calls;
mod openrouter_carrier;
mod overflow;
mod plan_card;
mod plan_references;
mod progress_update;
mod prose_tool_calls;
mod provider_memory;
mod registry;
mod replay;
mod reporting;
mod responses_repair;
mod result_cap;
mod retiring;
mod retries;
mod rig_bridge;
mod rig_messages;
mod seam;
mod sections;
mod served_model;
mod slots;
mod speech;
mod steering;
mod tool_dispatch;
pub(crate) mod tool_wiring;
mod translation;
mod turn_body;
mod wire;

use advisors::*;
pub use authority::*;
pub use builders::*;
pub use cancellation::*;
pub(crate) use citation_markers::strip_citation_markers;
use citation_markers::strip_reply_citation_markers;
pub use context_figures::*;
use delivery::*;
pub use dispatch::*;
pub use estimate::*;
pub use failures::*;
pub use groups::*;
pub use image_probe::*;
use key_input::*;
use native_calls::*;
use openrouter_carrier::*;
pub(crate) use plan_card::agent_turn_runs;
use plan_card::*;
pub use progress_update::*;
use prose_tool_calls::*;
use slots::*;
// The memories are read and written in this module only, so the re-export is
// private. The two seams a test clears them through are reached the same way.
use change_material::*;
use material::*;
use provider_memory::*;
pub use registry::*;
pub use replay::ReplayMemory;
use replay::*;
use reporting::*;
pub use retiring::*;
use retries::*;
pub use rig_bridge::*;
pub use rig_messages::*;
pub use seam::*;
use sections::*;
use served_model::*;
pub use speech::*;
use steering::*;
use tool_dispatch::*;
use tool_wiring::*;
pub use translation::*;
use turn_body::*;
pub use wire::*;

/// The scripted seam, which no shipped build holds (CVL-FR-11).
#[cfg(test)]
mod scripted;
#[cfg(test)]
pub use scripted::*;

// ---------------------------------------------------------------------------
// The prompts (CVL-FR-02 .. CVL-FR-04)
// ---------------------------------------------------------------------------
//
// The four templates are compiled in from `resources/prompts/` and named
// nowhere else, which `tests/request_shape.rs` asserts against this file's own
// text. Moving one to a part would leave that assertion reading a file the
// template is not in, so they stay here.

/// CVL-FR-02: the prompt a remark pinned to a passage is answered under, compiled
/// into the binary at build time.
///
/// Not read from disk on any turn, so a turn is unaffected by what the installed
/// application's directories hold and an author can neither edit nor replace it.
/// A build either carries both prompts or does not build at all — a missing file
/// is a compile error rather than a turn that reaches a model with no instruction.
///
/// It is application data on the same footing as a provider descriptor
/// (AAP-FR-01): nothing in the contract surface accepts it, returns it, or
/// overrides it.
pub const COMMENT_PROMPT_TEMPLATE: &str = include_str!("../../resources/prompts/comment.md");

/// CVL-FR-02 / CVL-FR-03: the prompt a discussion of a **file already in the
/// project** is answered under, on the same terms.
///
/// A template of its own rather than a branch inside the first, because what is
/// asked of the agent differs in kind: the material is a whole document and the
/// question is what to do with it, rather than what is wrong with a line.
pub const DISCUSS_ARTIFACT_PROMPT_TEMPLATE: &str =
    include_str!("../../resources/prompts/discuss-artifact.md");

/// CVL-FR-02 / CVL-FR-03: the prompt a discussion of a **draft** is answered
/// under.
///
/// A third template rather than a shared one with the artifact discussion, for
/// the reason that one is not shared with `comment.md`: a draft is unpublished
/// working material on its way to being handed to an agent that will act on it,
/// so what is asked here is what the prompt it holds will *cause* — and this is
/// the only origin kind that can offer the author a rewrite of the material
/// (CVL-FR-08), which an instruction has to tell the agent it may do.
pub const DISCUSS_DRAFT_PROMPT_TEMPLATE: &str =
    include_str!("../../resources/prompts/discuss-draft.md");

/// CVL-FR-02 / CVL-FR-03: the prompt a discussion of a **note** is answered
/// under.
///
/// A template of its own because the material is a different kind of thing: a
/// few lines the author wrote to themselves about a gap, an issue, or a
/// follow-up, rather than a document. What is asked is what to make of that
/// observation — and the instruction has to say that the scope the note is filed
/// against is where it sits rather than what it is about, which is the one
/// mistake an agent handed a note would otherwise make.
pub const DISCUSS_NOTE_PROMPT_TEMPLATE: &str =
    include_str!("../../resources/prompts/discuss-note.md");

/// CVL-FR-FGGI: a whole OpenSpec change — several files that must agree, and
/// every edit offered as a proposal the author decides.
pub const DISCUSS_CHANGE_PROMPT_TEMPLATE: &str =
    include_str!("../../resources/prompts/discuss-change.md");

/// CVL-FR-LCSN: a Map thread, in which the author plans delivery from the HLD
/// down to milestones, features, and tasks.
pub const DISCUSS_MAP_PROMPT_TEMPLATE: &str =
    include_str!("../../resources/prompts/discuss-map.md");

/// CVL-FR-QKLY: a document of the collection, with or without a fragment.
pub const DISCUSS_DOCUMENT_PROMPT_TEMPLATE: &str =
    include_str!("../../resources/prompts/discuss-document.md");

/// CVL-FR-03: a turn's prompt is selected by its origin kind and by nothing else.
///
/// The selection is the extension point beside the builder of AGC-FR-05: a
/// conversational surface added later brings an origin kind, a builder, and
/// whichever of the prompts already compiled in answers its shape — or a new one
/// of its own — and changes no command signature and no payload shape.
pub fn prompt_template(kind: OriginKind) -> &'static str {
    match kind {
        // Both are a remark pinned to a passage, and are answered under one
        // instruction whichever file the passage is in.
        // CVL-FR-XUJX: a fragment of a file of a change is a remark too.
        OriginKind::ArtifactComment | OriginKind::DraftComment | OriginKind::ChangeComment => {
            COMMENT_PROMPT_TEMPLATE
        }
        // A whole file the project already holds: what is asked is what to do
        // with the document as it stands.
        OriginKind::ArtifactDiscussion => DISCUSS_ARTIFACT_PROMPT_TEMPLATE,
        // A whole draft: unpublished material the author is still shaping, and
        // the one origin kind an agent can propose a rewrite of.
        OriginKind::DraftDiscussion => DISCUSS_DRAFT_PROMPT_TEMPLATE,
        // A note: the material is the author's own observation rather than any
        // file, and the one origin kind whose first section is not `artifact`.
        OriginKind::NoteDiscussion => DISCUSS_NOTE_PROMPT_TEMPLATE,
        // CVL-FR-FGGI: the whole change.
        OriginKind::ChangeDiscussion => DISCUSS_CHANGE_PROMPT_TEMPLATE,
        // CVL-FR-LCSN: the Map.
        OriginKind::MapDiscussion => DISCUSS_MAP_PROMPT_TEMPLATE,
        OriginKind::DocumentComment | OriginKind::DocumentDiscussion => {
            DISCUSS_DOCUMENT_PROMPT_TEMPLATE
        }
        OriginKind::FactoryDiscussion(slot) => crate::factory::discussions::prompt_template(slot),
    }
}

/// CVL-FR-29: what a template **says**, which is the file with its authoring
/// comments removed and the blank space they left closed up.
///
/// A comment in one of the four files is a note to whoever maintains it and is
/// never part of the instruction a turn carries. The removal happens here,
/// before [`compile_prompt`] substitutes anything, so a comment can never
/// contribute a placeholder, a substituted value, or a word of what a turn is
/// told — a `{{ agent-instructions }}` written inside a comment is gone before
/// the substitution pass ever sees it.
///
/// A template carrying no comment is returned unchanged, which is every one of
/// the four today; the rule binds whichever of them grows one.
pub fn prompt_instruction(kind: OriginKind) -> String {
    crate::prompts::instruction_text(prompt_template(kind))
}

/// CVL-FR-04: the placeholder the agent's own instructions are substituted
/// into.
pub const AGENT_INSTRUCTIONS_PLACEHOLDER: &str = "{{ agent-instructions }}";

/// CVL-FR-04: the placeholder the agent's title is substituted into.
pub const AGENT_TITLE_PLACEHOLDER: &str = "{{ agent-title }}";

/// CVL-FR-04: what an **empty** title substitutes.
///
/// The one value in this module that fills a placeholder with something rather
/// than with nothing, and deliberately: each template builds a sentence around
/// the title, and an empty value there leaves a model reading a sentence with a
/// hole in it. It belongs to this substitution alone — no surface renders it
/// (CTA-FR-KFUF), and the registry never stores it.
pub const AGENT_TITLE_UNDEFINED: &str = "Not defined";

/// CVL-FR-04: the prompt a turn works under, with the agent's title and its own
/// instructions composed into it.
///
/// Both substitutions are literal and performed **in one pass over the
/// template**, which is what keeps either value from reaching the other's
/// placeholder. The pass is built by splitting the template on the two
/// placeholders and joining the pieces around the supplied values, so a
/// substituted value is never itself scanned: an agent whose title reads
/// `{{ agent-instructions }}`, or whose instructions read `{{ agent-title }}`,
/// gets that text back as the literal it was. A `replacen` chain would not hold
/// this — the second call would scan what the first had just substituted, and an
/// agent could reach the rest of the template by writing the other placeholder
/// into a field it controls.
///
/// Instructions that are empty or hold nothing but whitespace are no
/// instructions for the purpose of the call, and their placeholder is replaced
/// with nothing. That is an ordinary state rather than an unconfigured one
/// (AGR-FR-08): an agent carrying none still answers under the whole of the rest
/// of the prompt. A field cleared by selecting its text and pressing space
/// leaves a stray behind, and appending one to the prompt is not a persona.
///
/// An empty **title** is the one value that substitutes something rather than
/// nothing — [`AGENT_TITLE_UNDEFINED`], for the reason stated there. The title
/// arrives already trimmed from the registry (AGR-FR-23); trimming again here
/// costs nothing and keeps a caller that hand-built an `Agent` from producing a
/// prompt the stored path never would.
///
/// What the registry stores is untouched by any of this — a decision about what
/// to *send*, not about what to keep.
///
/// The language rules are those of a turn on an English document with no
/// spoken language (CVL-FR-FQMM), so the result is the prompt such a turn
/// carries.
#[cfg(test)]
pub fn compile_prompt(origin_kind: OriginKind, instructions: &str, title: &str) -> String {
    compile_prompt_spoken(
        origin_kind,
        instructions,
        title,
        &document_rule(document_language::FALLBACK_LANGUAGE),
    )
}

/// CVL-FR-04: the placeholder the spoken-language rule is substituted into.
pub const SPOKEN_LANGUAGE_PLACEHOLDER: &str = "{{ spoken-language }}";

/// CVL-FR-04, CVL-FR-FQMM: [`compile_prompt`] with the rule of the author's
/// spoken language, or `""` where the author set none.
pub fn compile_prompt_spoken(
    origin_kind: OriginKind,
    instructions: &str,
    title: &str,
    spoken_rule: &str,
) -> String {
    compile_from_template_spoken(prompt_template(origin_kind), instructions, title, spoken_rule)
}

/// The composition itself, over whichever template it is handed.
///
/// Split from [`compile_prompt`] so the **order** of the two steps is
/// exercisable: CVL-FR-29 is a claim about stripping happening before
/// substituting, and a test that reaches only `compile_prompt(kind, …)` can
/// only ever see templates that carry no comment, which is every one of the
/// four today. Handed a template that does, this is the path that has to get
/// the order right.
#[cfg(test)]
pub(crate) fn compile_from_template(template: &str, instructions: &str, title: &str) -> String {
    compile_from_template_spoken(template, instructions, title, "")
}

/// [`compile_from_template`] with the spoken-language rule (CVL-FR-FQMM). All
/// three values go in the same single pass.
pub(crate) fn compile_from_template_spoken(
    template: &str,
    instructions: &str,
    title: &str,
    spoken_rule: &str,
) -> String {
    let instructions = if instructions.trim().is_empty() { "" } else { instructions };
    let title = title.trim();
    let title = if title.is_empty() { AGENT_TITLE_UNDEFINED } else { title };
    substitute_once(
        // CVL-FR-29: the template's instruction text rather than the file, and
        // taken **before** the substitution rather than after it, so a comment
        // can never contribute a placeholder or a substituted value.
        &crate::prompts::instruction_text(template),
        &[
            (AGENT_TITLE_PLACEHOLDER, title),
            (AGENT_INSTRUCTIONS_PLACEHOLDER, instructions),
            (SPOKEN_LANGUAGE_PLACEHOLDER, spoken_rule),
        ],
    )
}

/// One left-to-right pass over `template`, replacing the **first** occurrence of
/// each placeholder in `pairs` with its value and copying everything else
/// through untouched.
///
/// The pass is what makes CVL-FR-04's non-recursion hold for more than one
/// placeholder at a time: the scan only ever advances past text it has already
/// emitted, so a value carrying another placeholder is emitted and left behind
/// rather than reconsidered. A placeholder absent from the template simply never
/// matches, which is how a template that names only one of the two still
/// compiles.
fn substitute_once(template: &str, pairs: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    // Which placeholders are still eligible: each substitutes at most once, so a
    // template naming one twice keeps its second occurrence as literal text.
    let mut pending: Vec<(&str, &str)> = pairs.to_vec();
    while !pending.is_empty() {
        // The earliest pending placeholder still ahead of us. Earliest rather
        // than first-in-`pairs`, so the result does not depend on the order the
        // caller happened to list them in.
        let Some((at, index)) = pending
            .iter()
            .enumerate()
            .filter_map(|(i, (needle, _))| rest.find(needle).map(|at| (at, i)))
            .min()
        else {
            break;
        };
        let (needle, value) = pending.remove(index);
        out.push_str(&rest[..at]);
        out.push_str(value);
        rest = &rest[at + needle.len()..];
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------------------
// The tools a turn is offered (CVL-FR-08)
// ---------------------------------------------------------------------------
//
// The rest of the wiring is in `tool_wiring`. This one function stays because
// `crate::tools::propose_prompt_changes` reads this file's text to assert that
// the two proposal tools are attached exclusively (CVL-FR-08 / PPC-FR-21).

/// CVL-FR-08: the tools attached to a turn, decided by its **origin kind** and by
/// nothing else.
///
/// Named here rather than fetched from a registry, because `TLC-tool-conventions.md`
/// publishes none (TLC-FR-19): a capability reaches a model only where a caller
/// wrote its name down, so a tool added to that group cannot silently widen what
/// a conversation can do.
///
/// Eleven go to every turn. A turn on a **discussion** origin gets
/// `ask_discussion_questions` beside them, because a discussion is where
/// material is decided rather than corrected and an agent reading a whole
/// document finds several open points where one reading a passage finds one
/// (ADQ-FR-LFDX). A turn on a **draft** origin gets `propose_draft_changes`,
/// because there is unpublished working material for it to offer a rewrite of —
/// which a file already in the project is not. Nothing else varies the set: no
/// agent, project, or model widens or narrows what the origin kind decides, so
/// two turns of one kind were offered byte-identical definitions of byte-identical
/// tools.
///
/// `search_drafts` and `read_draft` go everywhere for the reason
/// `search_specifications` and `read_file` do: reading what the project has
/// *planned* is the same kind of move as reading what it has decided, and an
/// agent that could reach the drafts only while discussing one would give a
/// worse answer about a published file than about an unpublished one. Reading a
/// draft and rewriting one are separate reaches — `read_draft` loads any draft's
/// current prompt from any origin and changes nothing (RDT-FR-16), while
/// `propose_draft_changes` offers a rewrite of the one draft its constructor
/// bound it to.
///
/// `search_notes` goes everywhere on the same principle: a note is where a gap
/// or a small thing still to be done is written down, so work of any kind is
/// answered better by an agent that can tell whether the project already holds a
/// note that work would close (NST-FR-04). A `note_discussion` turn is no
/// exception and is no special case either — searching the notes and rewriting a
/// prompt are unrelated reaches, so that turn is attached the eleven and neither
/// proposal tool, there being nothing about a note to rewrite.
///
/// `search_documents` and `get_document` go everywhere on the same principle: a
/// reference document the user selected is material any work may rest on, so an
/// agent of any kind can find one and read it by id (SDT-FR-LNNL, GDT-FR-LITM).
///
/// `skills` is the skill filter of the turn's agent (CVL-FR-VZZR): the three
/// skill tools answer only with the built-in skills and the project skills the
/// agent's persona selects. It changes what they answer and never which tools
/// the turn carries or their definitions (CVL-FR-08).
///
/// `session` is the agent session the turn runs inside (CVL-FR-24). The four
/// tools that touch the filesystem take it — `read_file`, `search_drafts`,
/// `read_draft`, and `search_notes` — so an agent's whole reach is that
/// session's one `FsAccess` instance (FSA-FR-29), and binding it here is what
/// makes RFT-FR-05 a property of the tools rather than a convention.
///
/// The turn-ending tools take rather more: `ask_user_comment` posts into *this*
/// conversation as *this* agent, and both are bound here rather than named in an
/// argument (AUC-FR-03) — the model chooses what to ask and never where the
/// question lands. `ask_discussion_questions` records against *this* discussion
/// as *this* agent on the same terms (ADQ-FR-HTGC). `asked`, `asked_questions`
/// and `proposed` come back the other way, so the loop can tell a contribution
/// that went out from one that was refused (CVL-FR-15).
// Each argument binds a different tool to this one turn — its session, its
// conversation, its author, its flags, its budget, and its agent's skills — and
// a struct that held them together would be read by this function alone.
#[allow(clippy::too_many_arguments)]
fn conversation_tools<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    session: &str,
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    author: &Participant,
    flags: ContributionFlags<'_>,
    budget: DocumentBudget,
    skills: &crate::skills::SkillFilter,
) -> Vec<rig::tool::DynamicTool> {
    // CVL-FR-ETSC: a Factory turn has a set of its own.
    if origin.is_factory() {
        return factory_turn_tools(app, session, roots, origin, author, flags, budget, skills);
    }
    let ContributionFlags { asked, asked_questions, proposed, plan_card } = flags;
    let mut tools = vec![
        erase_tool(crate::tools::spec_search::SpecSearchTool::new(app.clone())),
        erase_tool(crate::tools::file_read::FileReadTool::new(app.clone(), session)),
        erase_tool(crate::tools::draft_search::DraftSearchTool::new(app.clone(), session)),
        erase_tool(crate::tools::draft_read::DraftReadTool::new(app.clone(), session)),
        erase_tool(crate::tools::note_search::NoteSearchTool::new(app.clone(), session)),
        // CVL-FR-08: the two that reach the user's reference documents. Neither
        // takes the agent session: they read through the Documents collection's
        // own read-only instance and never through the session's (GDT-FR-HCYY).
        erase_tool(crate::tools::document_search::SearchDocumentsTool::new(app.clone())),
        erase_tool(crate::tools::document_get::GetDocumentTool::new(app.clone())),
        erase_tool(crate::tools::skill_search::SkillSearchTool::new(app.clone(), skills.clone())),
        erase_tool(crate::tools::skill_list::SkillListTool::new(app.clone(), skills.clone())),
        erase_tool(crate::tools::skill_load::SkillLoadTool::new(app.clone(), skills.clone())),
        // CVL-FR-08, MDT-FR-EEFA: bound to this turn's window and percent.
        erase_tool(crate::tools::measure_document::MeasureDocumentTool::new(
            app.clone(),
            session,
            budget,
        )),
        erase_tool(crate::tools::ask_user_comment::AskUserCommentTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(asked),
        )),
        // CVL-FR-08 / RDX-FR-DFXB: every turn can ask the author to export a
        // document. A posted request asks the author for something, so it ends
        // the turn on the flag a posted question sets (CVL-FR-15).
        erase_tool(crate::tools::request_document_export::RequestDocumentExportTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(asked),
        )),
        // CVL-FR-08 / SSF-FR-DNZK: every turn can show the author a panel. A
        // posted panel waits on the author, so it ends the turn on the flag a
        // posted question sets (CVL-FR-15).
        erase_tool(crate::tools::show_surface::ShowSurfaceTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(asked),
        )),
    ];
    // CVL-FR-DPWP: the three OpenSpec read tools, while OpenSpec mode is active
    // and its CLI is available at the start of the turn. A project that does
    // not use OpenSpec gets exactly the set it gets without OpenSpec support.
    // CVL-FR-TPHR: they end no turn, and an advisor keeps them.
    // The decision reads only the kept CLI check, because this runs on the
    // thread of a synchronous command: where no check is kept, the turn goes
    // without the tools and a check starts on a blocking thread.
    let openspec =
        tauri::Manager::try_state::<crate::openspec::OpenSpec>(app).is_some_and(|seam| {
            seam.read_tools_attached_now(Some(roots.worktree), || {
                crate::openspec::warm_cli_check(app)
            })
        });
    if openspec {
        tools.push(erase_tool(crate::tools::openspec_list_specs::ListOpenSpecSpecsTool::new(
            app.clone(),
            session,
        )));
        tools.push(erase_tool(crate::tools::openspec_read_spec::ReadOpenSpecSpecTool::new(
            app.clone(),
            session,
        )));
        tools.push(erase_tool(crate::tools::openspec_list_changes::ListOpenSpecChangesTool::new(
            app.clone(),
            session,
        )));
    }
    // CVL-FR-08: a discussion origin is attached `ask_discussion_questions`
    // beside the nine, and an anchored comment origin is attached none — a
    // passage under review being one remark rather than a set of open points
    // (ADQ-FR-LFDX). Bound to this discussion by its constructor for the reason
    // `ask_user_comment` is (ADQ-FR-HTGC): the model chooses what to ask and
    // never where the questions land.
    if origin.is_discussion() {
        tools.push(erase_tool(
            crate::tools::ask_discussion_questions::AskDiscussionQuestionsTool::new(
                app.clone(),
                roots.owned(),
                origin.clone(),
                author.clone(),
                Arc::clone(asked_questions),
            ),
        ));
    }
    // CVL-FR-08: the proposal tool, and which one it is depends on the origin kind
    // alone. A draft origin is about a draft's own prompt; an artifact origin is
    // about a file of the project, whose rewrite is offered only where that
    // file's resolved type is `prompt` — a condition the tool itself checks
    // (PPC-FR-06), the origin kind saying which **store** is in play rather than
    // what the file turned out to be. The two are never attached together, and a
    // note origin is attached neither: there is nothing about a note to rewrite.
    //
    // Each is bound to this conversation by its constructor for the reason
    // `ask_user_comment` is (PDC-FR-03, PPC-FR-03): the model chooses what to
    // propose and never what to propose it into.
    if origin.is_draft() {
        tools.push(erase_tool(crate::tools::propose_draft_changes::ProposeDraftChangesTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(proposed),
        )));
    } else if origin.is_artifact() {
        tools.push(erase_tool(
            crate::tools::propose_prompt_changes::ProposePromptChangesTool::new(
                app.clone(),
                roots.owned(),
                origin.clone(),
                author.clone(),
                Arc::clone(proposed),
            ),
        ));
    } else if origin.is_change() {
        // CVL-FR-EZKH / PCE-FR-FVPF: a change turn proposes edits to its change.
        tools.push(erase_tool(crate::tools::propose_change_edits::ProposeChangeEditsTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(proposed),
        )));
        // CVL-FR-PEFM: and proposes one new change of a split.
        tools.push(erase_tool(crate::tools::propose_new_change::ProposeNewChangeTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(proposed),
        )));
        // CVL-FR-XHKB / RCA-FR-KZIJ: and asks the author to apply or rework the
        // change. A posted request asks the author for a decision, so it ends
        // the turn on the flag a posted question sets (CVL-FR-15).
        tools.push(erase_tool(crate::tools::request_change_action::RequestChangeActionTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(asked),
        )));
    }
    // CVL-FR-08 / PDM-FR-ZXQE: the diagram tool goes to a draft origin and to an
    // artifact origin, beside the proposal tool of that origin. It is bound to
    // this conversation by its constructor for the reason the others are
    // (PDM-FR-LJGN) and ends the turn on the same flag (CVL-FR-15).
    if origin.is_draft() || origin.is_artifact() {
        tools.push(erase_tool(
            crate::tools::propose_diagram_changes::ProposeDiagramChangesTool::new(
                app.clone(),
                roots.owned(),
                origin.clone(),
                author.clone(),
                Arc::clone(proposed),
            ),
        ));
    }
    // CVL-FR-08 / DDC-FR-UOLP / DPC-FR-RFEF: the decision tool, by the same
    // rule. Never both, none on a note, and neither ends the turn (CVL-FR-15).
    if origin.is_draft() {
        // DDC-FR-ELAE: bound to this turn, whose received comments carry the
        // author's authority.
        tools.push(erase_tool(crate::tools::decide_draft_changes::DecideDraftChangesTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            session,
        )));
    } else if origin.is_artifact() {
        tools.push(erase_tool(crate::tools::decide_prompt_changes::DecidePromptChangesTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            session,
        )));
    } else if origin.is_change() {
        // CVL-FR-EZKH / DCE-FR-WYJP.
        tools.push(erase_tool(crate::tools::decide_change_edits::DecideChangeEditsTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            session,
        )));
    }
    // CVL-FR-RWQB: the plan tools of every turn, while the delivery source
    // allows them. Decided at the start of this turn.
    tools.extend(plan_tools_for_turn(app, roots, origin, author, plan_card));
    // CVL-FR-HDQY, PND-FR-YFES: the HLD read tools go to every turn, and
    // `propose_new_change` to every turn except one on an OpenSpec change, which
    // has `propose_new_openspec_change`. A call of `propose_new_change` outside a
    // draft conversation is refused by the tool.
    tools.extend(plan_work_tools(app, roots, origin, author, proposed));
    // CVL-FR-TJZI: the tools of the ready MCP servers of the project, last.
    tools.extend(crate::mcp::conversation_tools(app));
    tools
}

// ---------------------------------------------------------------------------
// Tauri commands (AGC contract surface)
// ---------------------------------------------------------------------------

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn dispatch_agent_turn<R: tauri::Runtime>(
    nickname: String,
    origin: ConversationOrigin,
    trigger_comment_id: String,
    app: tauri::AppHandle<R>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<AgentTurn, String> {
    let key = project.anchor().ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    let root = project.require_root().map_err(|_| ERR_NO_PROJECT_OPEN.to_string())?;
    let synthesis = project.require_synthesis_root()?;
    // RMS-FR-HAJC: the store's own refusal, passed through rather than rewritten
    // as "no project open" — a project *is* open, and the two are different
    // things for the surface to say.
    let store = project.require_store()?;
    dispatch_impl(
        &app,
        Roots::new(&root, &store).with_synthesis(&synthesis),
        &key,
        &nickname,
        origin,
        &trigger_comment_id,
    )
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn cancel_agent_turn<R: tauri::Runtime>(
    turn_id: String,
    app: tauri::AppHandle<R>,
    turns: crate::project_scope::Scoped<'_, TurnRegistry>,
    progress_registry: crate::project_scope::Scoped<'_, ProgressRegistry>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<AgentTurn, String> {
    if project.anchor().is_none() {
        return Err(ERR_NO_PROJECT_OPEN.to_string());
    }
    cancel_impl(&app, &turns, &progress_registry, &turn_id)
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_agent_turns(
    origin: Option<ConversationOrigin>,
    turns: crate::project_scope::Scoped<'_, TurnRegistry>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Vec<AgentTurn>, String> {
    if project.anchor().is_none() {
        return Err(ERR_NO_PROJECT_OPEN.to_string());
    }
    Ok(turns.in_flight(origin.as_ref()))
}

/// AGC-FR-31: the recovery registry — at most one turn per conversation, each
/// `failed`, each carrying `retry_permitted`, most recently failed first.
///
/// What a surface remounted after a card was closed reads to recover the offer
/// to retry it would otherwise have lost with the event it was not listening
/// for. A turn returned here is not outstanding, so `list_agent_turns` returns
/// it under neither form.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_recoverable_agent_turn_failures(
    origin: Option<ConversationOrigin>,
    turns: crate::project_scope::Scoped<'_, TurnRegistry>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Vec<AgentTurn>, String> {
    if project.anchor().is_none() {
        return Err(ERR_NO_PROJECT_OPEN.to_string());
    }
    Ok(turns.recoverable_failures(origin.as_ref()))
}

/// AGC-FR-39: the notice registry — at most one turn per conversation, each
/// having ended with `images_omitted` true, most recent first.
///
/// What a surface mounted after a turn ended reads to say that the pictures were
/// not sent, exactly as `list_recoverable_agent_turn_failures` is what it reads
/// to recover an offer to retry (per `../ui/CMT-comments.md` CTA-FR-XSGX). What it
/// answers is the **current state** of each conversation rather than a history
/// of it: an entry is replaced by a later turn that also omitted images and
/// retired by a later turn that carried its images successfully or carried none
/// at all.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_agent_turn_image_notices(
    origin: Option<ConversationOrigin>,
    turns: crate::project_scope::Scoped<'_, TurnRegistry>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Vec<AgentTurn>, String> {
    if project.anchor().is_none() {
        return Err(ERR_NO_PROJECT_OPEN.to_string());
    }
    Ok(turns.image_notices(origin.as_ref()))
}

/// AGC-FR-32: register a **new** turn for the failed one's agent, origin, and
/// trigger comment.
///
/// Refuses any turn that is not its conversation's current entry — one that
/// never failed, one whose failure was not recoverable, one already retried, and
/// one displaced by a later failure alike — and a refusal registers nothing and
/// removes nothing. Nothing of the failed turn carries over: the new turn
/// assembles its input afresh (AGC-FR-13), begins its own session, and resolves
/// its own endpoint and key, so the failed turn is neither mutated nor
/// resurrected and keeps its own id and terminal state.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn retry_agent_turn<R: tauri::Runtime>(
    turn_id: String,
    app: tauri::AppHandle<R>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<AgentTurn, String> {
    let key = project.anchor().ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    let root = project.require_root().map_err(|_| ERR_NO_PROJECT_OPEN.to_string())?;
    let synthesis = project.require_synthesis_root()?;
    // RMS-FR-HAJC: the store's own refusal, passed through rather than rewritten
    // as "no project open" — a project *is* open, and the two are different
    // things for the surface to say.
    let store = project.require_store()?;
    retry_impl(&app, Roots::new(&root, &store).with_synthesis(&synthesis), &key, &turn_id)
}

/// AGC-FR-32's whole behaviour, reachable without the Tauri runtime.
pub fn retry_impl<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    project_key: &str,
    turn_id: &str,
) -> Result<AgentTurn, String> {
    let turns = app.project_store::<TurnRegistry>();

    // The entry is taken under one lock, so two retries issued together leave
    // exactly one new turn: the loser finds nothing to take and is refused,
    // exactly as a retry of a displaced turn is.
    let Some((failed, entry_project_key)) = turns.take_recoverable(turn_id) else {
        logging::log_warn(
            app,
            turns.buffer(),
            &[Domain::Ai, Domain::Backend],
            "agent turn retry refused",
            log_fields! {
                "turnId" => turn_id,
                "reason" => ERR_TURN_NOT_FOUND,
            },
        );
        return Err(ERR_TURN_NOT_FOUND.to_string());
    };

    logging::log_info(
        app,
        turns.buffer(),
        &[Domain::Ai, Domain::Backend],
        "retrying a failed agent turn",
        log_fields! {
            "failedTurnId" => &failed.id,
            "agent" => &failed.nickname,
            "agentId" => &failed.agent_id,
            "failure" => failed.failure.as_deref().unwrap_or("none"),
            "originKind" => failed.origin.kind().as_str(),
            "discussionId" => failed.origin.discussion_id(),
        },
    );

    // `dispatch_impl` reads the registry off the app handle itself. The `State`
    // here is only a shared reference and holds no lock, so the two do not
    // contend.
    // AGC-FR-ANBX: an entry always names its trigger comment, because a turn
    // with none is never entered.
    let Some(trigger_comment_id) = failed.trigger_comment_id.clone() else {
        return Err(ERR_TURN_NOT_FOUND.to_string());
    };
    dispatch_impl(
        app,
        roots,
        project_key,
        &failed.nickname,
        failed.origin.clone(),
        &trigger_comment_id,
    )
    .inspect_err(|reason| {
        // AGC-FR-32 / CTA-FR-UUXA: a dispatch refused synchronously leaves the
        // author exactly where they were — the entry goes back, so the surface
        // restores its failed contribution and the offer is there to take again.
        // Without this a resolved thread would silently swallow the only route
        // back to a turn that never happened.
        let turns = app.project_store::<TurnRegistry>();
        turns.remember_recoverable(failed.clone(), entry_project_key.clone());
        logging::log_warn(
            app,
            turns.buffer(),
            &[Domain::Ai, Domain::Backend],
            "agent turn retry was refused; the offer stands",
            log_fields! {
                "failedTurnId" => &failed.id,
                "agent" => &failed.nickname,
                "reason" => reason.as_str(),
            },
        );
    })
}

#[cfg(test)]
mod tests;
