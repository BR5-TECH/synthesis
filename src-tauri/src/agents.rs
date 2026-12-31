//! The conversational agent registry — `specifications/core/AGR-agent-registry.md`.
//!
//! An **agent** here is a persona and nothing more: a nickname it is addressed
//! by, optionally a title naming the role it takes, a model, the reasoning that
//! model can be asked for, and optionally the instructions it works under
//! (AGR-FR-01). It names no provider: the model is read against the AI API
//! provider active for the open project (AGR-FR-06). No field of it names a tool, a path,
//! a command, or a permission, which is the whole of what separates it from the
//! agent *backends* of `crate::agentic`: one answers, the other acts.
//!
//! A persona has one of two **scopes**:
//!
//! - A **Personal agent** is user-global (AGR-FR-02). A persona describes how
//!   its author wants to be argued with, so it belongs to the machine, is
//!   available before any project is open, and follows the author into every
//!   project.
//! - A **Project agent** lives in the project (AGR-FR-12): one committed file
//!   per agent under the active worktree's `.synthesis/agents/`
//!   ([`project_store`]), shared by every contributor who syncs the project.
//!   The file holds persona fields only and never a provider, a URL, or a key.
//!
//! A Project agent shadows a Personal agent of the same nickname in its project
//! (AGR-FR-15). This module describes *who may be spoken to* and never speaks
//! to them. Holding the conversation is `crate::agent_conversations`'.

use crate::project_scope::events::EmitToProject;
use serde::{Deserialize, Serialize};

use crate::ai_api::{self, ReasoningChoice};
use crate::fs::RootFs;
use crate::global_settings::GlobalSettingsStore;
use crate::notes::{new_note_id, now_rfc3339};
use crate::project::ProjectState;

pub mod card;
pub mod commands;
pub mod default_agent;
pub mod identity;
pub mod project_store;

pub use card::{AgentCard, CardDraft, CardSkill, ERR_CARD_INVALID};
pub use commands::{
    create_agent, delete_agent, list_personal_agents, list_project_agents, load_default_agent,
    save_default_background_model, save_project_default_model, update_agent,
};
pub use default_agent::{DEFAULT_AGENT_ID, DEFAULT_AGENT_NICKNAME};
pub use identity::AgentIdentity;

/// Whether a number is one that an agent keeps for a key.
pub fn accepts_number(key: &[String], value: i64) -> bool {
    use crate::voice_ai::speech_options::{SPEED_MAX_PERCENT, SPEED_MIN_PERCENT};
    let bounds = i64::from(SPEED_MIN_PERCENT)..=i64::from(SPEED_MAX_PERCENT);
    key.last().is_some_and(|key| key == "voiceSpeedPercent") && bounds.contains(&value)
}

/// One write of the agent stores at a time, so the background write of a
/// generated card (AGR-FR-ZHKP) never loses a newer edit.
static AGENT_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn write_lock() -> std::sync::MutexGuard<'static, ()> {
    AGENT_WRITE.lock().unwrap_or_else(|e| e.into_inner())
}

/// AGR-FR-ZRJD: emitted after a create, an update, or a delete of an agent of
/// either scope succeeds, so every window showing agents reads them again. It
/// carries no payload and no agent content.
pub const AGENTS_CHANGED: &str = "agents-changed";

// ---------------------------------------------------------------------------
// Typed errors (AGR contract surface)
// ---------------------------------------------------------------------------

/// The nickname field was empty (AGR-FR-04).
pub const ERR_NICKNAME_EMPTY: &str = "nickname_empty";
/// The nickname carries whitespace or an `@` (AGR-FR-04).
pub const ERR_NICKNAME_INVALID: &str = "nickname_invalid";
/// The nickname is the reserved handle that addresses every agent on the
/// roster (AGR-FR-04).
pub const ERR_NICKNAME_RESERVED: &str = "nickname_reserved";
/// Another agent already answers to that nickname (AGR-FR-05).
pub const ERR_NICKNAME_TAKEN: &str = "nickname_taken";
/// AGR-FR-EPYX.
pub const ERR_VOICE_OPTIONS_INVALID: &str = "voice_options_invalid";
/// No AI API provider is configured at all (AGR-FR-06).
pub const ERR_PROVIDER_UNCONFIGURED: &str = "provider_unconfigured";
/// Providers are configured, but none resolves for the project (AGR-FR-06).
pub const ERR_PROVIDER_NOT_VERIFIED: &str = "provider_not_verified";
/// No agent of that scope carries that id (AGR-FR-10).
pub const ERR_AGENT_NOT_FOUND: &str = "agent_not_found";
/// The agent resolves, but no provider resolves or the active provider does not
/// serve its model (AGR-FR-18).
pub const ERR_AGENT_UNAVAILABLE: &str = "agent_unavailable";
/// AGR-FR-EVUC: the default agent can not be created or deleted.
pub const ERR_AGENT_IS_BUILTIN: &str = "agent_is_builtin";
/// A command of the Project scope was called with no project open (AGR-FR-22).
pub const ERR_NO_PROJECT_OPEN: &str = "no_project_open";

/// The longest nickname this module will store. Not a spec requirement — a
/// nickname is typed inline into a message, so an unbounded one is a way to
/// make a store unreadable rather than a way to name a persona.
const NICKNAME_MAX: usize = 64;

/// AGR-FR-04: the handle that addresses every agent on a project's roster
/// (`../ui/AGT-agents.md` AGT-FR-35). No agent carries it as a nickname, so the
/// handle means one thing in every project and no author describes a persona
/// they would then be unable to summon.
pub const RESERVED_NICKNAME: &str = "all";

// ---------------------------------------------------------------------------
// Wire and persisted shapes (AGR contract surface)
// ---------------------------------------------------------------------------

/// One described persona. The same shape on the wire and on disk, because it
/// carries no secret in any form and names no provider (AGR-FR-20). A stored
/// record from an earlier build that still has a `provider` field loads, the
/// field being ignored, and the next write of the record omits it.
///
/// `#[serde(default)]` matters for the same reason it does on every other
/// record in `synthesis.toml`: a store written before a field existed must load
/// rather than sending the whole file through GSS-FR-13's repair-to-defaults,
/// which would wipe recents and every registry.
///
/// Field order is load-bearing for TOML: every scalar is declared before
/// `reasoning`, which serialises as a table.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Agent {
    /// Opaque, generated at creation, stable for the agent's lifetime
    /// (AGR-FR-03). Derived from neither the nickname nor any other field, so
    /// renaming an agent leaves its id unchanged. For a Project agent it is the
    /// name of the agent's file.
    pub id: String,
    pub nickname: String,
    /// AGR-FR-23: the role this persona takes — `UI/UX designer`, `Developer`.
    /// Stored **trimmed**, with internal whitespace and casing preserved, and
    /// `""` where the author named none. `#[serde(default)]` on the struct is
    /// what makes AGR-FR-24 hold: a record written before the field existed
    /// loads with `""` rather than sending the store through GSS-FR-13's
    /// repair-to-defaults.
    pub title: String,
    pub model_id: String,
    /// Free text, stored verbatim and never parsed here (AGR-FR-08). An empty
    /// value is an ordinary state rather than an unconfigured one.
    pub instructions: String,
    /// AGR-FR-ABCF: a plain voice name that names no provider. `""` means the
    /// provider's default voice.
    pub voice: String,
    /// AGR-FR-EPYX: 50 to 200, or `None` for the provider's speed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_speed_percent: Option<u16>,
    /// AGR-FR-EPYX: `""` means the provider's style.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub voice_style: String,
    /// AGR-FR-IGIL: the paths of the project skills this agent may use. Always
    /// empty for a Personal agent (AGR-FR-QKOV), and omitted from the store
    /// while empty, so the Personal agent registry holds no such field.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    /// AGR-FR-HMVQ: the paths of the synthesis skills this agent may not use.
    /// Held by both scopes, and omitted from the store while empty, so a record
    /// written before the field existed reads as an empty list (AGR-FR-WDZT).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub disabled_skills: Vec<String>,
    /// AGR-FR-KILA: what the memory of this agent belongs to. `None` for an agent
    /// with no memory. No stored agent has it, so it is not read from a record.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub identity: Option<AgentIdentity>,
    /// RFC 3339 UTC. Empty for a Project agent, whose file carries no timestamp.
    pub created_at: String,
    /// RFC 3339 UTC. Empty for a Project agent.
    pub updated_at: String,
    /// `None` means the model's own default (AGR-FR-07). Serialises as a table,
    /// so it sits after every scalar above — TOML assigns a bare `key = value`
    /// to the most recently opened table, and a scalar declared after this one
    /// would land inside it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<ReasoningChoice>,
    /// RAC-FR-LPIS: set for a remote agent alone. No stored agent has it, so it
    /// is not read from a record. A table, so it stays after every scalar.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteMark>,
    /// AGR-FR-KPNV: the agent card. Every read fills it (AGR-FR-QRUT). A table,
    /// so it stays after every scalar.
    #[serde(skip_serializing_if = "AgentCard::is_unset")]
    pub card: AgentCard,
}

/// What the roster says of a remote agent (`RAC-remote-agent-conversations.md`).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteMark {
    /// The effective level on this computer (RAC-FR-XZPM).
    pub level: crate::remote_agents::conversation::Level,
    pub reason: Option<crate::remote_agents::conversation::Unavailable>,
}

/// What `create_agent` and `update_agent` carry: an [`Agent`] without the three
/// fields this module owns.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentDraft {
    pub nickname: String,
    /// AGR-FR-23: carried as the author typed it and normalised by
    /// [`normalise_title`] before validation and before anything is written.
    pub title: String,
    pub model_id: String,
    pub instructions: String,
    /// AGR-FR-ABCF.
    pub voice: String,
    /// AGR-FR-EPYX: 50 to 200, or `None` for the provider's speed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_speed_percent: Option<u16>,
    /// AGR-FR-EPYX: `""` means the provider's style.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub voice_style: String,
    /// AGR-FR-IGIL: the selected project skill paths, normalised by
    /// [`normalise_skills`] before anything is written.
    pub skills: Vec<String>,
    /// AGR-FR-HMVQ: the synthesis skill paths the agent turns off, normalised
    /// by [`normalise_skills`] before anything is written (AGR-FR-CJPB).
    pub disabled_skills: Vec<String>,
    pub reasoning: Option<ReasoningChoice>,
    /// AGR-FR-JBEY: the card the author wrote. `None` keeps the stored card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<CardDraft>,
}

/// Whether an agent can currently be spoken to (AGR-FR-16).
///
/// A property of the AI API registry rather than of the agent, so it is computed
/// at read time rather than stored: a key that expired while the application was
/// closed must read as such on the next launch without anything having written
/// that fact down.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgentAvailability {
    #[default]
    Ready,
    /// No AI API provider is configured at all.
    ProviderUnconfigured,
    /// Providers are configured, but none resolves for the project.
    ProviderUnverified,
    /// The active provider does not offer this model.
    ModelUnavailable,
    /// A Personal agent that a Project agent of the same nickname hides in the
    /// open project (AGR-FR-15).
    Shadowed,
    /// RAC-FR-BGYX: a remote agent that can not answer now.
    RemoteUnavailable,
}

/// Where an agent is stored (AGR-FR-02, AGR-FR-12).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgentScope {
    /// Stored in the project, committed, shared by every contributor.
    Project,
    /// Stored on this machine, available in every project.
    Personal,
    /// AGR-FR-EVUC: the default agent alone.
    Builtin,
    /// A remote agent of the project (RAC-FR-XDSM). It is in no store of agents.
    Remote,
}

/// An agent as a project sees it: with its scope and its availability.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectAgent {
    pub agent: Agent,
    pub scope: AgentScope,
    pub availability: AgentAvailability,
}

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

/// AGR-FR-04: a nickname is typed inline into a message to address its agent
/// (`../ui/AGT-agents.md` AGT-FR-24), and every constraint follows from that —
/// one carrying a space could not be told from the words after it, one carrying
/// an `@` could not be told from the sigil that introduces it, and `all` is the
/// handle that addresses every agent a project has enrolled, which one agent
/// holding that nickname would make ambiguous everywhere it is written.
pub fn validate_nickname(nickname: &str) -> Result<(), &'static str> {
    if nickname.is_empty() {
        return Err(ERR_NICKNAME_EMPTY);
    }
    if nickname.chars().count() > NICKNAME_MAX
        || nickname.chars().any(|c| c.is_whitespace() || c == '@')
    {
        return Err(ERR_NICKNAME_INVALID);
    }
    // Compared the way every other nickname comparison is (AGR-FR-05), so
    // `ALL` and `All` are refused alongside `all` — a reservation that held for
    // one spelling alone would be no reservation at all.
    if same_nickname(nickname, RESERVED_NICKNAME) {
        return Err(ERR_NICKNAME_RESERVED);
    }
    Ok(())
}

/// AGR-FR-05: nicknames are compared without regard to case, so a tag resolves
/// to exactly one agent in every project that could hold it.
fn same_nickname(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The nicknames of the remote agents that the project turned on.
fn remote_nicknames(worktree: &RootFs) -> Vec<String> {
    crate::remote_agents::conversation::enabled_nicknames(worktree)
}

/// AGR-FR-13 / AGR-FR-14: the stable order a listing of one scope returns.
fn sort_by_nickname(agents: &mut [Agent]) {
    agents.sort_by(|a, b| {
        a.nickname
            .to_lowercase()
            .cmp(&b.nickname.to_lowercase())
            // Two agents cannot share a nickname (AGR-FR-05), but a store that
            // was hand-edited could; the id breaks the tie so the order is
            // still total rather than dependent on the file's own.
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// Map `crate::ai_api`'s validation vocabulary onto this module's.
///
/// The two differ deliberately: AAP answers about a *provider*, this module
/// answers about an *agent*, and `provider_not_verified` reads correctly on a
/// row that names a persona where AAP's bare `not_verified` would not.
fn map_selection_error(err: &str) -> &'static str {
    match err {
        ai_api::ERR_PROVIDER_UNCONFIGURED | ai_api::ERR_UNKNOWN_PROVIDER => {
            ERR_PROVIDER_UNCONFIGURED
        }
        ai_api::ERR_NOT_VERIFIED => ERR_PROVIDER_NOT_VERIFIED,
        ai_api::ERR_UNKNOWN_MODEL => ai_api::ERR_UNKNOWN_MODEL,
        ai_api::ERR_REASONING_UNSUPPORTED => ai_api::ERR_REASONING_UNSUPPORTED,
        ai_api::ERR_UNKNOWN_EFFORT => ai_api::ERR_UNKNOWN_EFFORT,
        ai_api::ERR_REASONING_MANDATORY => ai_api::ERR_REASONING_MANDATORY,
        // A store error rather than a validation verdict. Reported as
        // unconfigured, which is the conservative reading: nothing usable was
        // found behind that provider.
        _ => ERR_PROVIDER_UNCONFIGURED,
    }
}

/// AGR-FR-16: availability, computed from the AI API registry alone, against the
/// provider the open project resolves to (AAP-FR-APRV).
///
/// Asking `validate_ai_api_selection` with **no** reasoning is what makes this
/// exactly the provider-and-model question: a null choice is the model's own
/// default and is always serviceable (AAP-FR-27), so the only outcomes left are
/// the three degraded provider states and `ready`. Reasoning is validated when
/// an agent is *saved*, not when it is listed — a stored choice cannot have gone
/// stale without the model list having changed, which `model_unavailable`
/// already reports.
///
/// Reads the registry and nothing else: no network request, no keychain access
/// (AAP-FR-33), so a roster renders offline and while the keychain is locked.
pub fn availability_of(
    store: &GlobalSettingsStore,
    project_key: &str,
    agent: &Agent,
) -> AgentAvailability {
    let provider = match ai_api::resolve_agent_provider(store, project_key) {
        Ok(provider) => provider,
        Err(e) => {
            return match map_selection_error(&e) {
                ERR_PROVIDER_UNCONFIGURED => AgentAvailability::ProviderUnconfigured,
                _ => AgentAvailability::ProviderUnverified,
            }
        }
    };
    match ai_api::validate_ai_api_selection(store, &provider, &agent.model_id, None) {
        Ok(()) => AgentAvailability::Ready,
        Err(e) => match map_selection_error(&e) {
            ERR_PROVIDER_UNCONFIGURED => AgentAvailability::ProviderUnconfigured,
            ERR_PROVIDER_NOT_VERIFIED => AgentAvailability::ProviderUnverified,
            _ => AgentAvailability::ModelUnavailable,
        },
    }
}

// ---------------------------------------------------------------------------
// Implementations (testable without a Tauri runtime)
// ---------------------------------------------------------------------------

/// GSS-FR-30 / AGR-FR-QKOV: the Personal agents as the store holds them, with
/// no project skill selection — a hand-edited record that carries one reads
/// back without it. The synthesis opt-outs stay (AGR-FR-HMVQ).
pub fn load_personal(store: &GlobalSettingsStore) -> Result<Vec<Agent>, String> {
    let mut agents = store.load_agent_registry()?;
    agents.iter_mut().for_each(|agent| {
        agent.skills.clear();
        agent.card =
            card::effective(std::mem::take(&mut agent.card), &agent.nickname, &agent.title);
    });
    Ok(agents)
}

/// GSS-FR-30 / AGR-FR-QKOV: write the Personal agents, none of them with a
/// project skill selection, so the registry holds no `skills` field. Their
/// `disabled_skills` are written as they are (AGR-FR-HMVQ).
fn save_personal(store: &GlobalSettingsStore, mut agents: Vec<Agent>) -> Result<(), String> {
    agents.iter_mut().for_each(|agent| agent.skills.clear());
    store.save_agent_registry(agents)
}

/// AGR-FR-02: every Personal agent, ordered by nickname without regard to case.
fn sorted_personal(store: &GlobalSettingsStore) -> Result<Vec<Agent>, String> {
    let mut agents = load_personal(store)?;
    sort_by_nickname(&mut agents);
    Ok(agents)
}

/// AGR-FR-15, AGR-FR-GALU: whether a Project agent of the same nickname, or the
/// default agent, hides this Personal agent.
fn is_shadowed(project: &[Agent], remote: &[String], agent: &Agent) -> bool {
    default_agent::is_reserved_name(&agent.nickname)
        || project.iter().any(|p| same_nickname(&p.nickname, &agent.nickname))
        // RAC-FR-JQZC: a remote agent of the project shadows as a Project agent does.
        || remote.iter().any(|name| same_nickname(name, &agent.nickname))
}

/// AGR-FR-16: one agent with its scope and availability. A shadowed agent
/// reports `shadowed` in place of every provider state.
fn describe(
    store: &GlobalSettingsStore,
    project_key: &str,
    agent: Agent,
    scope: AgentScope,
    shadowed: bool,
) -> ProjectAgent {
    let availability = if shadowed {
        AgentAvailability::Shadowed
    } else {
        availability_of(store, project_key, &agent)
    };
    ProjectAgent { agent, scope, availability }
}

/// AGR-FR-14: the Personal agents, answering whether or not a project is open.
/// With a worktree, the agents a Project agent shadows report `shadowed`.
pub fn list_personal_agents_impl(
    store: &GlobalSettingsStore,
    project_key: &str,
    worktree: Option<&RootFs>,
) -> Result<Vec<ProjectAgent>, String> {
    // A folder that cannot be read costs the shadow marks and nothing else: the
    // Personal agents are the author's own and are listed regardless.
    let project = match worktree {
        Some(root) => project_store::list(root).map(|f| f.agents).unwrap_or_default(),
        None => Vec::new(),
    };
    let remote = worktree.map(remote_nicknames).unwrap_or_default();
    Ok(sorted_personal(store)?
        .into_iter()
        .map(|agent| {
            let shadowed = is_shadowed(&project, &remote, &agent);
            describe(store, project_key, agent, AgentScope::Personal, shadowed)
        })
        .collect())
}

/// AGR-FR-13: the roster of the open project, together with the names of the
/// Project agent files that were skipped (PSS-FR-AGRD): the default agent, then
/// [`others_of`].
pub fn roster_of(
    store: &GlobalSettingsStore,
    project_key: &str,
    worktree: &RootFs,
) -> Result<(Vec<ProjectAgent>, Vec<String>), String> {
    let (others, skipped) = others_of(store, project_key, worktree)?;
    let mut roster = vec![default_agent::describe_default(store, project_key, &others)?];
    roster.extend(others);
    Ok((roster, skipped))
}

/// The roster without the default agent, ordered by nickname without regard to
/// case, a Project agent before a Personal agent of the same nickname.
fn others_of(
    store: &GlobalSettingsStore,
    project_key: &str,
    worktree: &RootFs,
) -> Result<(Vec<ProjectAgent>, Vec<String>), String> {
    let files = project_store::list(worktree)?;
    let mut roster: Vec<ProjectAgent> = Vec::new();
    for agent in &files.agents {
        // AGR-FR-GALU: no file of a project replaces the default agent.
        let shadowed = default_agent::is_reserved_name(&agent.nickname);
        roster.push(describe(store, project_key, agent.clone(), AgentScope::Project, shadowed));
    }
    let remote = remote_nicknames(worktree);
    for agent in sorted_personal(store)? {
        let shadowed = is_shadowed(&files.agents, &remote, &agent);
        roster.push(describe(store, project_key, agent, AgentScope::Personal, shadowed));
    }
    roster.sort_by(|a, b| {
        a.agent
            .nickname
            .to_lowercase()
            .cmp(&b.agent.nickname.to_lowercase())
            .then_with(|| scope_rank(a.scope).cmp(&scope_rank(b.scope)))
            .then_with(|| a.agent.id.cmp(&b.agent.id))
    });
    Ok((roster, files.skipped))
}

fn scope_rank(scope: AgentScope) -> u8 {
    match scope {
        AgentScope::Builtin => 0,
        AgentScope::Project => 1,
        AgentScope::Personal => 2,
        AgentScope::Remote => 3,
    }
}

/// AGR-FR-13: the roster alone.
pub fn list_project_agents_impl(
    store: &GlobalSettingsStore,
    project_key: &str,
    worktree: &RootFs,
) -> Result<Vec<ProjectAgent>, String> {
    roster_of(store, project_key, worktree).map(|(roster, _)| roster)
}

/// The agents of one scope, in the order of the matching read.
fn list_scope_impl(
    store: &GlobalSettingsStore,
    project_key: &str,
    worktree: Option<&RootFs>,
    scope: AgentScope,
) -> Result<Vec<ProjectAgent>, String> {
    match scope {
        AgentScope::Personal => list_personal_agents_impl(store, project_key, worktree),
        AgentScope::Project => {
            let root = require_worktree(worktree)?;
            let mut roster = list_project_agents_impl(store, project_key, root)?;
            roster.retain(|p| p.scope == AgentScope::Project);
            Ok(roster)
        }
        AgentScope::Builtin => Err(ERR_AGENT_IS_BUILTIN.into()),
        AgentScope::Remote => Err(ERR_AGENT_NOT_FOUND.into()),
    }
}

/// AGR-FR-22: a command of the Project scope answers only while a project is open.
fn require_worktree(worktree: Option<&RootFs>) -> Result<&RootFs, String> {
    worktree.ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())
}

/// AGR-FR-23: the stored form of a supplied title.
///
/// Trimming is the whole of the normalisation: leading and trailing whitespace
/// goes under Rust's `str::trim` — the platform's standard semantics, which
/// covers every Unicode `White_Space` codepoint rather than ASCII blanks alone —
/// and internal whitespace, casing, and every other character the author typed
/// survive byte-for-byte. Braces included: a title reading `{{ agent-title }}`
/// is stored as that text and substituted as that text, never re-expanded
/// (CVL-FR-04).
///
/// Whitespace-only collapses to `""`, which is the same value an author who
/// named none stores. Nothing distinguishes the two, and nothing needs to: an
/// empty title is an ordinary state, refused by no validation and named by no
/// error.
pub fn normalise_title(title: &str) -> String {
    title.trim().to_string()
}

/// AGR-FR-GBJL, AGR-FR-CJPB: the stored form of a skill list — a Project
/// agent's selection, or either scope's synthesis opt-outs — each
/// entry trimmed, blank entries removed, later duplicates removed, in the order
/// given. No entry is checked against the registry: a skill can be absent from
/// this worktree and present in another, and an entry that names no project
/// skill has no effect (DSL-FR-VJZD).
pub fn normalise_skills(skills: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for entry in skills {
        let entry = entry.trim();
        if !entry.is_empty() && !out.iter().any(|kept| kept == entry) {
            out.push(entry.to_string());
        }
    }
    out
}

/// The whole of AGR-FR-04 through AGR-FR-07, run against the agents of **one
/// scope** that do not yet contain the draft. `exclude` is the id being
/// updated, so an agent keeping its own nickname is not a collision with itself.
///
/// An update that leaves the nickname as it stands is never `nickname_taken`
/// (AGR-FR-05). Two Project agent files merged from two branches can hold the
/// same nickname, and refusing every edit of either would leave the author no
/// way to correct one of them.
fn validate_draft(
    store: &GlobalSettingsStore,
    project_key: &str,
    agents: &[Agent],
    draft: &AgentDraft,
    exclude: Option<&str>,
) -> Result<(), String> {
    validate_nickname(&draft.nickname)?;
    let keeps_nickname = agents.iter().any(|a| {
        Some(a.id.as_str()) == exclude && a.nickname.eq_ignore_ascii_case(&draft.nickname)
    });
    // AGR-FR-GALU.
    if !keeps_nickname && default_agent::is_reserved_name(&draft.nickname) {
        return Err(ERR_NICKNAME_RESERVED.into());
    }
    if !keeps_nickname
        && agents
            .iter()
            .any(|a| Some(a.id.as_str()) != exclude && same_nickname(&a.nickname, &draft.nickname))
    {
        return Err(ERR_NICKNAME_TAKEN.into());
    }
    validate_choices(store, project_key, draft)
}

/// RAC-FR-JQZC: a Project agent can not take the nickname of a remote agent. An
/// update that keeps the nickname is never refused (AGR-FR-05).
fn refuse_remote_nickname(
    worktree: &RootFs,
    agents: &[Agent],
    draft: &AgentDraft,
    exclude: Option<&str>,
) -> Result<(), String> {
    let keeps = agents
        .iter()
        .any(|a| Some(a.id.as_str()) == exclude && same_nickname(&a.nickname, &draft.nickname));
    let taken = remote_nicknames(worktree).iter().any(|n| same_nickname(n, &draft.nickname));
    match taken && !keeps {
        true => Err(ERR_NICKNAME_TAKEN.into()),
        false => Ok(()),
    }
}

/// AGR-FR-EPYX, AGR-FR-06, AGR-FR-07: the voice options, the model, and the
/// reasoning of a draft.
fn validate_choices(
    store: &GlobalSettingsStore,
    project_key: &str,
    draft: &AgentDraft,
) -> Result<(), String> {
    if !crate::voice_ai::speech_options::valid_options(
        draft.voice_speed_percent,
        draft.voice_style.trim(),
    ) {
        return Err(ERR_VOICE_OPTIONS_INVALID.into());
    }
    validate_model(store, project_key, &draft.model_id, draft.reasoning.as_ref())
}

/// AGR-FR-06 / AGR-FR-07: the model and the reasoning are checked by the same
/// rule that governs a provider's own selection, against the provider the
/// open project resolves to, so an agent can never be saved pointing at a
/// model the active endpoint does not serve.
fn validate_model(
    store: &GlobalSettingsStore,
    project_key: &str,
    model_id: &str,
    reasoning: Option<&ReasoningChoice>,
) -> Result<(), String> {
    let provider = ai_api::resolve_agent_provider(store, project_key)
        .map_err(|e| map_selection_error(&e).to_string())?;
    ai_api::validate_ai_api_selection(store, &provider, model_id, reasoning)
        .map_err(|e| map_selection_error(&e).to_string())
}

/// AGR-FR-03: a new opaque agent id. It is never `synthesis`, the id of the
/// Synthesis participant (CMS-FR-MKEV), and never the id of the default agent.
pub fn new_agent_id() -> String {
    agent_id_from(new_note_id)
}

/// AGR-FR-03: the first id of `next` that is not `synthesis`. A seam, so a
/// test can make the generator answer `synthesis`.
fn agent_id_from(mut next: impl FnMut() -> String) -> String {
    loop {
        let id = next();
        if id != crate::comments::SYNTHESIS_AGENT_ID && id != DEFAULT_AGENT_ID {
            return id;
        }
    }
}

/// AGR-FR-JBEY, AGR-FR-WDMA: the card a save stores. An author card stands, an
/// edited card stays, and a changed persona gets the fallback card, which the
/// caller then replaces by a generated one.
fn card_after_save(
    previous: Option<&Agent>,
    draft: &AgentDraft,
    title: &str,
) -> Result<AgentCard, String> {
    if let Some(written) = &draft.card {
        return card::from_draft(written);
    }
    Ok(match previous {
        Some(old)
            if old.card.edited
                || (old.nickname == draft.nickname
                    && old.title == title
                    && old.instructions == draft.instructions) =>
        {
            old.card.clone()
        }
        _ => card::fallback(&draft.nickname, title),
    })
}

/// AGR-FR-WDMA: whether a generated card is still owed to `agent`: its card is
/// the fallback one and the author did not write it (AGR-FR-WDMA).
pub fn wants_generated_card(agent: &Agent) -> bool {
    !agent.card.edited && agent.card == card::fallback(&agent.nickname, &agent.title)
}

/// The record one draft makes. `skills` is empty for a Personal agent
/// (AGR-FR-QKOV), which keeps its opt-outs (AGR-FR-HMVQ, AGR-FR-CJPB).
fn record_of(
    id: String,
    scope: AgentScope,
    draft: &AgentDraft,
    title: String,
    card: AgentCard,
    (created_at, updated_at): (String, String),
) -> Agent {
    Agent {
        id,
        identity: None,
        remote: None,
        nickname: draft.nickname.clone(),
        title,
        model_id: draft.model_id.clone(),
        instructions: draft.instructions.clone(),
        voice: draft.voice.trim().to_string(),
        voice_speed_percent: draft.voice_speed_percent,
        voice_style: draft.voice_style.trim().to_string(),
        skills: match scope {
            AgentScope::Personal | AgentScope::Builtin | AgentScope::Remote => Vec::new(),
            AgentScope::Project => normalise_skills(&draft.skills),
        },
        disabled_skills: normalise_skills(&draft.disabled_skills),
        created_at,
        updated_at,
        reasoning: draft.reasoning.clone(),
        card,
    }
}

/// AGR-FR-09: validate the whole draft before writing anything, so a rejected
/// creation leaves the store byte-for-byte as it was.
pub fn create_agent_impl(
    store: &GlobalSettingsStore,
    project_key: &str,
    worktree: Option<&RootFs>,
    scope: AgentScope,
    draft: &AgentDraft,
) -> Result<Agent, String> {
    // AGR-FR-23: normalised before it is written, so what the store holds is
    // what every reader of it — a comment's snapshot, a compiled prompt, the
    // editor reopened — sees.
    let title = normalise_title(&draft.title);
    let _write = write_lock();
    match scope {
        AgentScope::Personal => {
            let mut agents = load_personal(store)?;
            validate_draft(store, project_key, &agents, draft, None)?;
            let card = card_after_save(None, draft, &title)?;
            let now = now_rfc3339();
            let agent = record_of(new_agent_id(), scope, draft, title, card, (now.clone(), now));
            agents.push(agent.clone());
            save_personal(store, agents)?;
            Ok(agent)
        }
        AgentScope::Project => {
            let root = require_worktree(worktree)?;
            let existing = project_store::list(root)?.agents;
            validate_draft(store, project_key, &existing, draft, None)?;
            refuse_remote_nickname(root, &existing, draft, None)?;
            let card = card_after_save(None, draft, &title)?;
            let stamps = (String::new(), String::new());
            let agent = record_of(new_agent_id(), scope, draft, title, card, stamps);
            project_store::write(root, &agent)?;
            Ok(agent)
        }
        AgentScope::Builtin => Err(ERR_AGENT_IS_BUILTIN.into()),
        AgentScope::Remote => Err(ERR_AGENT_NOT_FOUND.into()),
    }
}

/// AGR-FR-10: replace every field of the draft under exactly the validation
/// `create_agent` applies. A Personal agent refreshes `updated_at` and keeps
/// `created_at`; the id never changes.
pub fn update_agent_impl(
    store: &GlobalSettingsStore,
    project_key: &str,
    worktree: Option<&RootFs>,
    scope: AgentScope,
    id: &str,
    draft: &AgentDraft,
) -> Result<Agent, String> {
    let title = normalise_title(&draft.title);
    let _write = write_lock();
    match scope {
        AgentScope::Personal => {
            let mut agents = load_personal(store)?;
            let index = agents.iter().position(|a| a.id == id).ok_or(ERR_AGENT_NOT_FOUND)?;
            validate_draft(store, project_key, &agents, draft, Some(id))?;
            let old = &agents[index];
            let card = card_after_save(Some(old), draft, &title)?;
            let stamps = (old.created_at.clone(), now_rfc3339());
            let updated = record_of(old.id.clone(), scope, draft, title, card, stamps);
            agents[index] = updated.clone();
            save_personal(store, agents)?;
            Ok(updated)
        }
        AgentScope::Project => {
            let root = require_worktree(worktree)?;
            let existing = project_store::list(root)?.agents;
            let old = existing.iter().find(|a| a.id == id).ok_or(ERR_AGENT_NOT_FOUND)?;
            validate_draft(store, project_key, &existing, draft, Some(id))?;
            refuse_remote_nickname(root, &existing, draft, Some(id))?;
            let card = card_after_save(Some(old), draft, &title)?;
            let stamps = (String::new(), String::new());
            let updated = record_of(id.to_string(), scope, draft, title, card, stamps);
            project_store::write(root, &updated)?;
            Ok(updated)
        }
        AgentScope::Builtin if id == DEFAULT_AGENT_ID => {
            default_agent::update_default_impl(store, project_key, draft)
        }
        AgentScope::Builtin | AgentScope::Remote => Err(ERR_AGENT_NOT_FOUND.into()),
    }
}

/// One agent of one scope, as it is stored now.
pub fn find_in_scope(
    store: &GlobalSettingsStore,
    worktree: Option<&RootFs>,
    scope: AgentScope,
    id: &str,
) -> Result<Agent, String> {
    let agents = match scope {
        AgentScope::Personal => load_personal(store)?,
        AgentScope::Project => project_store::list(require_worktree(worktree)?)?.agents,
        // AGT-FR-HKEO: no card is made for the default agent.
        AgentScope::Builtin => return Err(ERR_AGENT_IS_BUILTIN.into()),
        AgentScope::Remote => return Err(ERR_AGENT_NOT_FOUND.into()),
    };
    agents.into_iter().find(|a| a.id == id).ok_or_else(|| ERR_AGENT_NOT_FOUND.into())
}

/// The persona fields a generated card was made from (AGR-FR-CMVS).
pub fn card_inputs(agent: &Agent) -> (String, String, String) {
    (agent.nickname.clone(), agent.title.clone(), agent.instructions.clone())
}

/// AGR-FR-ZHKP, AGR-FR-NBRZ: store a generated card. With `analysed`, the card
/// is written only while the agent still holds those inputs and its card is not
/// edited; with `None`, the author asked for it and it replaces any card.
/// `Ok(None)` where nothing was written.
pub fn apply_generated_card(
    store: &GlobalSettingsStore,
    worktree: Option<&RootFs>,
    scope: AgentScope,
    id: &str,
    generated: AgentCard,
    analysed: Option<&(String, String, String)>,
) -> Result<Option<Agent>, String> {
    let _write = write_lock();
    let mut agent = match find_in_scope(store, worktree, scope, id) {
        Ok(agent) => agent,
        Err(e) if e == ERR_AGENT_NOT_FOUND && analysed.is_some() => return Ok(None),
        Err(e) => return Err(e),
    };
    if analysed.is_some_and(|inputs| agent.card.edited || *inputs != card_inputs(&agent)) {
        return Ok(None);
    }
    agent.card = generated;
    match scope {
        AgentScope::Personal => {
            let mut agents = load_personal(store)?;
            let Some(slot) = agents.iter_mut().find(|a| a.id == id) else { return Ok(None) };
            *slot = agent.clone();
            save_personal(store, agents)?;
        }
        AgentScope::Project => project_store::write(require_worktree(worktree)?, &agent)?,
        AgentScope::Builtin => return Ok(None),
        AgentScope::Remote => return Ok(None),
    }
    Ok(Some(agent))
}

/// AGR-FR-11: remove one definition of one scope and return the agents of that
/// scope as they stand afterwards. Idempotent. The caller cancels the turns.
pub fn delete_agent_impl(
    store: &GlobalSettingsStore,
    project_key: &str,
    worktree: Option<&RootFs>,
    scope: AgentScope,
    id: &str,
) -> Result<Vec<ProjectAgent>, String> {
    {
        // AGR-FR-ZHKP: a card write that is under way must not put the agent back.
        let _write = write_lock();
        match scope {
            AgentScope::Personal => {
                let mut agents = load_personal(store)?;
                agents.retain(|a| a.id != id);
                save_personal(store, agents)?;
            }
            AgentScope::Project => {
                project_store::remove(require_worktree(worktree)?, id)?;
            }
            AgentScope::Builtin => return Err(ERR_AGENT_IS_BUILTIN.into()),
            AgentScope::Remote => return Err(ERR_AGENT_NOT_FOUND.into()),
        }
    }
    list_scope_impl(store, project_key, worktree, scope)
}

/// AGR-FR-18: resolve a typed nickname to the agent this project means by it.
///
/// Matched without regard to case against the project's Project agents first —
/// a match there is the result, whatever its availability — and then against
/// the Personal agents that no Project agent shadows. The roster is already
/// ordered with a Project agent before a Personal one of the same nickname, and
/// a shadowed agent is skipped, so the first match is the right one.
///
/// The reserved handle is a nickname no agent can carry (AGR-FR-04), so it
/// matches nothing here and every dispatch reaching this module names one real
/// agent. Expanding `all` into the agents it stands for happens in the surface
/// that read the tag (`../ui/AGT-agents.md` AGT-FR-36) and never here.
///
/// Deliberately **not** a `#[tauri::command]`: it is the read path a dispatch
/// takes (`crate::agent_conversations`).
#[allow(dead_code)]
pub fn resolve_project_agent(
    store: &GlobalSettingsStore,
    project_key: &str,
    worktree: &RootFs,
    nickname: &str,
) -> Result<Agent, String> {
    let roster = list_project_agents_impl(store, project_key, worktree)?;
    let found = roster
        .into_iter()
        .filter(|p| p.availability != AgentAvailability::Shadowed)
        .find(|p| same_nickname(&p.agent.nickname, nickname))
        .ok_or(ERR_AGENT_NOT_FOUND)?;
    match found.availability {
        AgentAvailability::Ready => Ok(found.agent),
        _ => Err(ERR_AGENT_UNAVAILABLE.into()),
    }
}

// ---------------------------------------------------------------------------
// Tauri commands (AGR contract surface)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod default_agent_tests;
#[cfg(test)]
mod disabled_skills_tests;
#[cfg(test)]
mod project_tests;
#[cfg(test)]
mod skills_tests;
#[cfg(test)]
mod tests;
