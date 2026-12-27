//! The port through which the CLI adapter reaches one coding-agent CLI
//! (`IMA-implementation-agents.md` IMA-FR-SARK to IMA-FR-AGIC, EAC-FR-10).
//!
//! Each CLI is one module below. It transcribes that CLI's protocol
//! specification and nothing else: how the CLI is invoked, and how its output
//! is read. It knows no place where it runs, and the common launch code names
//! no vendor, so a new CLI is one module and one row of [`REGISTRY`].

use super::final_event::FinalEvent;
use super::protocol::{AgentResponseEnvelope, EnvelopeInvalid, ResultContract};
use crate::implementation_agents::activity::{
    summary_line, ActivityKind, TextFilter, VendorActivity,
};
use crate::implementation_agents::call;
use crate::implementation_agents::TurnUsage;

pub mod claude_code;
pub mod codex;
pub mod mistral_vibe;

pub use claude_code::CLAUDE_CODE;
pub use codex::CODEX;
pub use mistral_vibe::MISTRAL_VIBE;

/// IMA-FR-FHPO: what the application knows of a CLI, also of one that it
/// cannot run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CliFacts {
    pub id: &'static str,
    pub display_name: &'static str,
    /// The program that the CLI is started by.
    pub executable: &'static str,
    /// DVC-FR-SEXK: the dev container Feature that installs the CLI.
    pub devcontainer_feature: Option<&'static str>,
}

/// One row of the registry: a CLI, and its adapter where the application can
/// run it.
pub struct CliEntry {
    pub facts: CliFacts,
    pub agent: Option<&'static dyn CliAgent>,
}

/// IMA-FR-NZGV: every CLI, in the stable order that each list shows them.
/// OpenCode has no adapter, so no launch runs it (EAC-FR-04).
pub static REGISTRY: &[CliEntry] = &[
    CliEntry { facts: claude_code::FACTS, agent: Some(&claude_code::ClaudeCode) },
    CliEntry { facts: codex::FACTS, agent: Some(&codex::Codex) },
    CliEntry { facts: mistral_vibe::FACTS, agent: Some(&mistral_vibe::MistralVibe) },
    CliEntry { facts: OPENCODE_FACTS, agent: None },
];

/// AIC-FR-01: OpenCode can be configured and used in a terminal.
pub const OPENCODE_FACTS: CliFacts = CliFacts {
    id: "opencode",
    display_name: "OpenCode",
    executable: "opencode",
    devcontainer_feature: None,
};

/// Every CLI that the application knows, in the order of the registry.
pub fn known() -> impl Iterator<Item = &'static CliFacts> {
    REGISTRY.iter().map(|entry| &entry.facts)
}

/// Every CLI that the application can run, in the order of the registry.
pub fn runnable() -> impl Iterator<Item = &'static CliFacts> {
    REGISTRY.iter().filter(|entry| entry.agent.is_some()).map(|entry| &entry.facts)
}

/// The facts of the CLI `id`.
pub fn facts_of(id: &str) -> Option<&'static CliFacts> {
    known().find(|facts| facts.id == id)
}

/// The adapter of the CLI `id`, where the application can run it.
pub fn cli_agent(id: &str) -> Option<&'static dyn CliAgent> {
    REGISTRY.iter().find(|entry| entry.facts.id == id)?.agent
}

/// What a CLI can do. A CLI that can do less gets less: the common code asks
/// before it uses an ability (IMA-FR-DVMR).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CliAbilities {
    /// EAC-FR-30: continue a session of an earlier turn.
    pub resume: bool,
    /// EAC-FR-HRTK: attach the MCP tools that the application serves.
    pub served_tools: bool,
    /// EAC-FR-WBIF: run the milestone reminder.
    pub milestone_reminder: bool,
    /// EAC-FR-21: take a session identifier that the executor made, and report
    /// it back.
    pub assigns_session: bool,
}

/// One coding-agent CLI. Only the first three functions are required: each
/// other one has a default for a CLI with fewer abilities (IMA-FR-QXBE).
pub trait CliAgent: Send + Sync {
    fn facts(&self) -> &'static CliFacts;

    /// The whole argument vector of a fresh turn.
    fn fresh_argv(&self, request: &ArgvRequest<'_>) -> Vec<String>;

    /// EAC-FR-19: the answer envelope in the output of the CLI.
    fn read_answer(&self, output: &ExtractContext<'_>) -> Result<Extracted, EnvelopeInvalid>;

    fn abilities(&self) -> CliAbilities {
        CliAbilities::default()
    }

    /// The whole argument vector of a turn that continues `session`. Generated
    /// separately from the fresh one, because a resumed turn is not a fresh
    /// turn with an addition (CDX-FR-09).
    fn resume_argv(&self, request: &ArgvRequest<'_>, session: &str) -> Vec<String> {
        let _ = session;
        self.fresh_argv(request)
    }

    /// EAC-FR-BOXF: the full fixed set of files that the vectors can name.
    fn launch_files(&self) -> Vec<LaunchFile> {
        Vec::new()
    }

    /// Whether the CLI accepts a resolved reasoning effort. A CLI that checks
    /// the value itself gets every identifier.
    fn effort_supported(&self, effort_id: &str) -> bool {
        let _ = effort_id;
        true
    }

    /// The variables that the executor sets on each launch, except those that
    /// the launch environment names in `env_names`.
    fn extra_environment(&self, env_names: &[String]) -> Vec<(String, String)> {
        let _ = env_names;
        Vec::new()
    }

    /// IMA-FR-YIDD, EAC-FR-YNDX: the variables that depend on the turn. None of
    /// them holds a secret.
    fn request_environment(&self, request: &ArgvRequest<'_>) -> Vec<(String, String)> {
        let _ = request;
        Vec::new()
    }

    /// IMA-FR-QKRJ, EAC-FR-ISRB: the report that the CLI writes for this launch,
    /// in a folder of the launch alone, relative to the session-state directory.
    fn report_file(&self, request: &ArgvRequest<'_>) -> Option<String> {
        let _ = request;
        None
    }

    /// IMA-FR-OMUW: the longest served tool call that the CLI holds open, in
    /// milliseconds. `None` where the launch decides it.
    fn longest_served_call(&self) -> Option<u64> {
        None
    }

    /// IMA-FR-KQKY: how the agent of this CLI calls the served tools, where the
    /// CLI does not show them as its other tools.
    fn served_tools_text(&self) -> Option<&'static str> {
        None
    }

    /// EAC-FR-31, EAC-FR-QHIU: the dedicated session directory of the CLI, for
    /// a credential that is a mount or one in the environment. `None` where
    /// the CLI keeps no session, or keeps it in the credential mount.
    fn session_state(&self, credential_is_mount: bool) -> Option<SessionStateDir> {
        let _ = credential_is_mount;
        None
    }

    /// The variable that names the credential mount to the CLI.
    fn credential_mount_env(&self) -> Option<&'static str> {
        None
    }

    /// EAC-FR-IGXZ: why a session that ended with `continuation_token` cannot
    /// continue under the credential mode `mode`.
    fn resume_conflict(
        &self,
        continuation_token: Option<&str>,
        mode: Option<&str>,
    ) -> Option<ResumeConflict> {
        let _ = (continuation_token, mode);
        None
    }

    /// REX-FR-REFU: the code and the sentence for a credential that cannot
    /// leave this machine.
    fn local_credential(&self, mode: Option<&str>) -> Option<(&'static str, &'static str)> {
        let _ = mode;
        None
    }

    /// GXD-FR-WTPM: what the author does where the login folder of the CLI is
    /// not on this machine.
    fn sign_in_help(&self) -> Option<&'static str> {
        None
    }

    /// EAC-FR-HZIE: the test on a stdout line that ends the turn. A CLI that
    /// declares none ends its run only by exit, cancellation, or the deadline
    /// (EAC-FR-QHAY).
    fn final_event(&self) -> Option<FinalEvent> {
        None
    }

    /// EAC-FR-33: one line of stdout as an activity, with each agent text
    /// block passed through `filter` in the order the CLI wrote them. Total: a
    /// line that the reading does not cover is `unrecognized`.
    fn activity_filtered(&self, line: &str, filter: TextFilter<'_>) -> VendorActivity {
        let _ = filter;
        VendorActivity { kind: ActivityKind::Unrecognized, summary: summary_line(line) }
    }

    /// EAC-FR-XVPD: the parts of one line with the facts of its calls, or
    /// `None` where the line is one part.
    fn call_parts(&self, line: &str, mask: TextFilter<'_>) -> Option<Vec<call::ActivityPart>> {
        let _ = (line, mask);
        None
    }

    /// EAC-FR-21: the session that a turn reported, read without the envelope.
    /// A refused document has no envelope, and the caller still needs the
    /// session to ask the turn again.
    fn reported_session(&self, stdout: &str) -> Option<String> {
        let _ = stdout;
        None
    }

    /// EAC-FR-KBVA: the failure message of a failed run, as the CLI wrote it.
    /// `report` is the text of [`Self::report_file`]. The caller masks the
    /// message before it goes anywhere.
    fn reported_failure(&self, stdout: &str, stderr: &str, report: Option<&str>) -> Option<String> {
        let _ = (stdout, stderr, report);
        None
    }

    /// IMA-FR-GEXQ: the tokens and the money that the CLI reported, in its
    /// output or in the text of [`Self::report_file`].
    fn reported_usage(&self, stdout: &str, report: Option<&str>) -> Option<TurnUsage> {
        let _ = (stdout, report);
        None
    }
}

impl dyn CliAgent + '_ {
    /// EAC-FR-33: [`CliAgent::activity_filtered`] with the text as it came.
    pub fn activity(&self, line: &str) -> VendorActivity {
        self.activity_filtered(line, &|text| text.to_string())
    }

    /// The argument vector of one turn, fresh or resumed.
    pub fn argv(&self, request: &ArgvRequest<'_>) -> Vec<String> {
        match request.resume_session {
            Some(session) if self.abilities().resume => self.resume_argv(request, session),
            _ => self.fresh_argv(request),
        }
    }

    /// The envelope of a turn that named `result_contract` (EAC-FR-RBLI), and
    /// the session that the run itself reported, which is what makes a later
    /// resume possible.
    pub fn extract_for(
        &self,
        stdout: &str,
        assigned_session_id: Option<&str>,
        result_contract: Option<ResultContract>,
    ) -> Result<(AgentResponseEnvelope, Option<String>), EnvelopeInvalid> {
        let read =
            self.read_answer(&ExtractContext { stdout, assigned_session_id, result_contract })?;
        Ok((read.envelope, read.session_id))
    }

    /// EAC-FR-XVPD: what one line of stdout is for a durable sink: one part
    /// for each block. Each decoded text goes through `mask` (EAC-FR-29).
    pub fn parts(
        &self,
        line: &str,
        read: &VendorActivity,
        mask: TextFilter<'_>,
    ) -> Vec<call::ActivityPart> {
        self.call_parts(line, mask)
            .unwrap_or_else(|| vec![call::ActivityPart::plain(read.kind, read.summary.clone())])
    }
}

#[cfg(test)]
impl dyn CliAgent + '_ {
    /// The argument vector of a turn with no reminder and no served tools.
    pub fn vendor_args(
        &self,
        model_id: Option<&str>,
        effort_id: Option<&str>,
        assigned_session_id: &str,
        resume_session: Option<&str>,
        result_contract: Option<ResultContract>,
    ) -> Vec<String> {
        self.argv(&ArgvRequest {
            model_id,
            effort_id,
            assigned_session_id,
            resume_session,
            result_contract,
            ..Default::default()
        })
    }

    /// [`Self::extract_for`] for a task that named no contract.
    pub fn extract(
        &self,
        stdout: &str,
        assigned_session_id: Option<&str>,
    ) -> Result<(AgentResponseEnvelope, Option<String>), EnvelopeInvalid> {
        self.extract_for(stdout, assigned_session_id, None)
    }
}

/// EAC-FR-31: a Synthesis-owned directory mounted at `target` and named to the
/// CLI by `env`. It carries transcripts and no credential.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionStateDir {
    pub env: &'static str,
    pub target: &'static str,
}

/// EAC-FR-IGXZ: the credential mode a session was made under, and the one of
/// this launch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResumeConflict {
    pub recorded: String,
    pub current: String,
}

/// What extraction is handed.
pub struct ExtractContext<'a> {
    pub stdout: &'a str,
    /// The identifier the executor assigned before the run, for a vendor that
    /// permits one. `None` on a resumed turn and for a vendor that does not.
    pub assigned_session_id: Option<&'a str>,
    /// EAC-FR-43: the result contract the task named, for a vendor whose
    /// reading of the answer depends on it (EAC-FR-RBLI).
    pub result_contract: Option<ResultContract>,
}

/// What extraction produces.
pub struct Extracted {
    pub envelope: AgentResponseEnvelope,
    /// Whatever session identity the run itself reported, which is what makes a
    /// later resume possible.
    pub session_id: Option<String>,
}

/// What one turn's vendor argument vector, and its launch files, are made
/// from (EAC-FR-10, EAC-FR-BOXF).
#[derive(Clone, Copy, Debug, Default)]
pub struct ArgvRequest<'a> {
    pub model_id: Option<&'a str>,
    pub effort_id: Option<&'a str>,
    /// EAC-FR-21: the identifier the executor generated, for a vendor that
    /// takes one. A vendor that reports its own ignores it.
    pub assigned_session_id: &'a str,
    /// EAC-FR-30: the session a resumed turn continues. `None` for a fresh turn.
    pub resume_session: Option<&'a str>,
    /// EAC-FR-43: the result contract the task named. What a vendor does with
    /// it is that vendor's own protocol.
    pub result_contract: Option<ResultContract>,
    /// EAC-FR-WBIF: whether this launch carries the vendor's milestone reminder.
    pub milestone_reminder: bool,
    /// EAC-FR-PSOV: the endpoint URL of the served tools, where the launch
    /// attaches them.
    pub served_tools_url: Option<&'a str>,
    /// EAC-FR-ELDP: the digest of the served tool set, with the URL.
    pub served_tools_digest: Option<&'a str>,
    /// EAC-FR-QFQT: the MCP tool timeout of the served tools, in milliseconds,
    /// where the launch attaches the author tools.
    pub served_tool_timeout_ms: Option<u64>,
}

/// EAC-FR-BOXF / EAC-FR-VTLG: one fixed file a vendor's argument vector names.
/// It holds fixed text compiled into the binary and nothing of the task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchFile {
    pub name: &'static str,
    pub contents: Vec<u8>,
}

/// EAC-FR-BOXF: where a launch's files are mounted, read-only, in the container.
pub const LAUNCH_FILES_TARGET: &str = "/opt/synthesis/vendor";

/// EAC-FR-BOXF: the SHA-256 of what `files` hold, as the name of the directory
/// that holds them. Each file's name and length are hashed before its bytes, in
/// name order, so two different sets never share a name.
pub fn launch_files_digest(files: &[LaunchFile]) -> String {
    use sha2::{Digest, Sha256};

    let mut sorted: Vec<&LaunchFile> = files.iter().collect();
    sorted.sort_by_key(|file| file.name);
    let mut hasher = Sha256::new();
    for file in sorted {
        hasher.update(file.name.as_bytes());
        hasher.update([0u8]);
        hasher.update((file.contents.len() as u64).to_le_bytes());
        hasher.update(&file.contents);
    }
    hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
