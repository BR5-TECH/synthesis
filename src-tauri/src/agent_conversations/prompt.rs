//! The prompt of a turn (CVL-FR-02, CVL-FR-03, CVL-FR-04): one base prompt for
//! every agent and every target, with the surface skill of the target in it.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::*;
use crate::skills::builtin::{builtin_skill_body, surface_skill_body};

/// CVL-FR-02: the base prompt, compiled into the binary.
const BASE_PROMPT: &str = include_str!("../../../resources/prompts/agent.md");

/// TPL-FR-NCRT, CVL-FR-GDFE: the part on the topic tag, for the default agent
/// alone.
pub(crate) const TOPICS_PART: &str = include_str!("../../../resources/prompts/agent-topics.md");
/// CVL-FR-YXLR: the part of the base prompt for an agent with a memory.
pub(crate) const MEMORY_PART: &str = include_str!("../../../resources/prompts/agent-memory.md");
/// CVL-FR-YXLR: what stands there for each other agent.
pub const NO_MEMORY_PART: &str = "## Other discussions\n\nYou keep nothing for other discussions. When the author asks you to remember something, say that it holds in this discussion only.";

/// CVL-FR-04: where the surface skill stands. It is replaced one time for the
/// process, before any value of an agent.
const SURFACE_PLACEHOLDER: &str = "{{ surface }}";

/// CVL-FR-KLVR: the skill that a turn on the plan or on the Factory always has.
const PLAN_WORK: &str = "plan-work";

impl OriginKind {
    /// CVL-FR-03: the surface skill of this kind, as its `surface` key names it.
    pub fn surface(self) -> &'static str {
        match self {
            // A remark on a passage is answered in one way, whichever file the
            // passage is in.
            OriginKind::ArtifactComment | OriginKind::TaskComment | OriginKind::ChangeComment => {
                "comment"
            }
            OriginKind::ArtifactDiscussion => "artifact",
            OriginKind::TaskDiscussion => "task",
            OriginKind::NoteDiscussion => "note",
            OriginKind::ChangeDiscussion => "change",
            OriginKind::MapDiscussion => "map",
            OriginKind::ProjectDiscussion => "project",
            OriginKind::DocumentComment | OriginKind::DocumentDiscussion => "document",
            OriginKind::FactoryDiscussion(slot) => match slot {
                comments::FactorySlot::Floor => "factory-floor",
                comments::FactorySlot::Planning => "factory-planning",
                comments::FactorySlot::Reconcile => "factory-reconcile",
            },
            OriginKind::FactoryIntake => "factory-intake",
        }
    }
}

/// Every surface that has a skill (DSL-FR-LQTT).
pub const SURFACES: [&str; 12] = [
    "comment",
    "artifact",
    "task",
    "note",
    "change",
    "map",
    "project",
    "document",
    "factory-floor",
    "factory-planning",
    "factory-reconcile",
    "factory-intake",
];

/// The text of a skill as a part of the section "This discussion": its headings
/// go below the heading of that section.
fn within_section(body: &str) -> String {
    let deeper = |line: &str| match line.starts_with("# ") || line.starts_with("## ") {
        true => format!("##{line}"),
        false => line.to_string(),
    };
    body.trim().lines().map(deeper).collect::<Vec<_>>().join("\n")
}

/// The base prompt with the skill of `surface` in it.
fn composed(surface: &str) -> String {
    let mut text = surface_skill_body(surface).unwrap_or_default().trim().to_string();
    if surface == "map" || surface.starts_with("factory-") {
        let plan = builtin_skill_body(PLAN_WORK).unwrap_or_default();
        text = format!("{text}\n\n{}", within_section(plan));
    }
    // CVL-FR-29: a comment of the file never reaches a model.
    crate::prompts::instruction_text(BASE_PROMPT).replacen(SURFACE_PLACEHOLDER, &text, 1)
}

static TEMPLATES: LazyLock<HashMap<&'static str, String>> =
    LazyLock::new(|| SURFACES.iter().map(|surface| (*surface, composed(surface))).collect());

/// CVL-FR-03: the prompt of a turn on this kind of target, with the
/// placeholders of the agent and of the language still in it. The agent never
/// changes which one it is.
pub fn prompt_template(kind: OriginKind) -> &'static str {
    surface_prompt(kind.surface())
}

/// [`prompt_template`] by the name of the surface.
pub fn surface_prompt(surface: &str) -> &'static str {
    TEMPLATES.get(surface).map(String::as_str).unwrap_or_default()
}

/// CVL-FR-04: the placeholders of the values.
pub const AGENT_NAME_PLACEHOLDER: &str = "{{ agent-name }}";
pub const AGENT_TITLE_PLACEHOLDER: &str = "{{ agent-title }}";
pub const AGENT_INSTRUCTIONS_PLACEHOLDER: &str = "{{ agent-instructions }}";
pub const SPOKEN_LANGUAGE_PLACEHOLDER: &str = "{{ spoken-language }}";
pub const TOPICS_PLACEHOLDER: &str = "{{ topics }}";
pub const MEMORY_PLACEHOLDER: &str = "{{ memory }}";

/// CVL-FR-04: what an **empty** title substitutes, so no prompt has a sentence
/// with a hole in it. No surface shows it (CTA-FR-KFUF).
pub const AGENT_TITLE_UNDEFINED: &str = "Not defined";

/// CVL-FR-04, CVL-FR-FQMM: the prompt that a turn of `agent` carries, with the
/// language rules of the turn.
pub fn compile_prompt_for(origin_kind: OriginKind, agent: &Agent, spoken_rule: &str) -> String {
    compile_from_template(prompt_template(origin_kind), agent, spoken_rule)
}

/// The composition over any template. The values go in **one pass** over the
/// template and are never scanned, so no value reaches the placeholder of
/// another one. Instructions of blank text are no instructions.
pub(crate) fn compile_from_template(template: &str, agent: &Agent, spoken_rule: &str) -> String {
    let instructions = &agent.instructions;
    let instructions = if instructions.trim().is_empty() { "" } else { instructions };
    let title = match agent.title.trim() {
        "" => AGENT_TITLE_UNDEFINED,
        title => title,
    };
    let part = |text: &str| format!("{}\n\n", crate::prompts::instruction_text(text).trim());
    let (topics, memory) = match agent.id == agents::DEFAULT_AGENT_ID {
        true => (part(TOPICS_PART), part(MEMORY_PART)),
        false => (String::new(), part(NO_MEMORY_PART)),
    };
    substitute_once(
        // CVL-FR-29: before the substitution, so a comment adds no placeholder.
        &crate::prompts::instruction_text(template),
        &[
            (AGENT_NAME_PLACEHOLDER, &agent.nickname),
            (AGENT_TITLE_PLACEHOLDER, title),
            (AGENT_INSTRUCTIONS_PLACEHOLDER, instructions),
            (SPOKEN_LANGUAGE_PLACEHOLDER, spoken_rule),
            (TOPICS_PLACEHOLDER, &topics),
            (MEMORY_PLACEHOLDER, &memory),
        ],
    )
}

/// The prompt of a turn of the agent `arch` on an English document, for a test.
#[cfg(test)]
pub fn compile_prompt(origin_kind: OriginKind, instructions: &str, title: &str) -> String {
    let agent = Agent {
        nickname: "arch".into(),
        title: title.into(),
        instructions: instructions.into(),
        ..Agent::default()
    };
    let rule = document_rule(document_language::FALLBACK_LANGUAGE);
    compile_prompt_for(origin_kind, &agent, &rule)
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
