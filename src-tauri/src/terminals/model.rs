//! The payload shapes of the terminal session contract (`TRS-terminal-sessions.md`).

use serde::{Deserialize, Serialize};

use crate::tools::agent_exec::cli_agents;

/// TRS-FR-BGDL: what a session is bound to.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TargetRef {
    Worktree {
        path: String,
    },
    WorkStream {
        #[serde(rename = "streamId", alias = "stream_id")]
        stream_id: String,
    },
}

impl TargetRef {
    /// TRS-FR-BGDL: the queue scope key, the same key as EAC's sandbox scope.
    pub fn queue_scope(&self) -> String {
        match self {
            TargetRef::Worktree { path } => format!("worktree:{path}"),
            TargetRef::WorkStream { stream_id } => stream_id.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalKind {
    HostShell,
    ContainerShell,
    MicrosandboxShell,
    AgentCli,
}

/// A CLI of the registry (IMA-FR-FHPO), by its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct CliVendor(&'static str);

impl<'de> Deserialize<'de> for CliVendor {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let id = String::deserialize(deserializer)?;
        Self::from_id(&id)
            .ok_or_else(|| serde::de::Error::custom(format_args!("unknown CLI vendor `{id}`")))
    }
}

impl CliVendor {
    pub fn all() -> impl Iterator<Item = Self> {
        cli_agents::known().map(|facts| Self(facts.id))
    }

    pub fn id(self) -> &'static str {
        self.0
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::all().find(|vendor| vendor.id() == id)
    }

    /// TRS-FR-LRYH: the display name a label starts with.
    pub fn display_name(self) -> &'static str {
        cli_agents::facts_of(self.0).map_or(self.0, |facts| facts.display_name)
    }

    /// EAC-FR-HTEB: the executable an interactive session runs.
    pub fn executable(self) -> &'static str {
        cli_agents::facts_of(self.0).map_or(self.0, |facts| facts.executable)
    }
}

/// Where a session's process runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunsIn {
    Host,
    Docker,
    Devcontainer,
    Microsandbox,
}

/// TRS-FR-XXPE: why a kind is not available.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnavailableReason {
    DockerUnverified,
    VendorImageUnconfigured,
    DevcontainerNotReady,
    DevcontainerProject,
    IsolationNotMicrosandbox,
    NoVmRunning,
    VendorUnverified,
}

impl UnavailableReason {
    pub fn code(self) -> &'static str {
        match self {
            UnavailableReason::DockerUnverified => "docker_unverified",
            UnavailableReason::VendorImageUnconfigured => "vendor_image_unconfigured",
            UnavailableReason::DevcontainerNotReady => "devcontainer_not_ready",
            UnavailableReason::DevcontainerProject => "devcontainer_project",
            UnavailableReason::IsolationNotMicrosandbox => "isolation_not_microsandbox",
            UnavailableReason::NoVmRunning => "no_vm_running",
            UnavailableReason::VendorUnverified => "vendor_unverified",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KindAvailability {
    pub kind: TerminalKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vendor: Option<CliVendor>,
    pub runs_in: RunsIn,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<UnavailableReason>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalTarget {
    pub target: TargetRef,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub is_active_worktree: bool,
    pub busy_run_id: Option<String>,
    pub kinds: Vec<KindAvailability>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalState {
    Starting,
    Running,
    Exited,
    TargetGone,
}

impl TerminalState {
    /// Whether the process may still run.
    pub fn is_live(self) -> bool {
        matches!(self, TerminalState::Starting | TerminalState::Running)
    }

    pub fn code(self) -> &'static str {
        match self {
            TerminalState::Starting => "starting",
            TerminalState::Running => "running",
            TerminalState::Exited => "exited",
            TerminalState::TargetGone => "target_gone",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    StartFailed,
    VmStopped,
    /// TRS-FR-CKIC, TRS-FR-HKHF: no tmux client shows the session, and its
    /// tmux session stays.
    ClientLost,
    TargetGone,
}

/// TRS-FR-DOMD: the theme override of a session (`TRM-terminals.md` TRM-FR-CFXM).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalTheme {
    Paper,
    Sand,
    Mist,
    Night,
    Ember,
}

impl TerminalTheme {
    pub const ALL: [TerminalTheme; 5] = [
        TerminalTheme::Paper,
        TerminalTheme::Sand,
        TerminalTheme::Mist,
        TerminalTheme::Night,
        TerminalTheme::Ember,
    ];

    pub fn id(self) -> &'static str {
        match self {
            TerminalTheme::Paper => "paper",
            TerminalTheme::Sand => "sand",
            TerminalTheme::Mist => "mist",
            TerminalTheme::Night => "night",
            TerminalTheme::Ember => "ember",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|theme| theme.id() == id)
    }
}

/// TRS-FR-BTMT: the most characters a label holds after the trim.
pub const MAX_LABEL_CHARS: usize = 64;

/// TRS-FR-BTMT: the trimmed label, or `invalid_label`.
pub fn clean_label(label: &str) -> Result<String, TerminalError> {
    let trimmed = label.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_LABEL_CHARS {
        return Err(TerminalError::new("invalid_label"));
    }
    Ok(trimmed.to_string())
}

/// TRS-FR-DOMD: the theme of a theme id, `None` for null, or `invalid_theme`.
pub fn parse_theme(theme: Option<&str>) -> Result<Option<TerminalTheme>, TerminalError> {
    match theme {
        None => Ok(None),
        Some(id) => TerminalTheme::from_id(id).map(Some).ok_or(TerminalError::new("invalid_theme")),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSummary {
    pub id: String,
    pub label: String,
    pub target: TargetRef,
    pub target_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub kind: TerminalKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vendor: Option<CliVendor>,
    pub runs_in: RunsIn,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub environment_name: Option<String>,
    pub state: TerminalState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_reason: Option<EndReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_detail: Option<String>,
    pub pinned: bool,
    /// TRS-FR-DOMD: the theme override, or null.
    pub theme: Option<TerminalTheme>,
    pub busy_run_id: Option<String>,
    pub has_history: bool,
    /// TRS-FR-FKVW: the session runs in the application's tmux server.
    pub persistent: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalAttachment {
    pub state: TerminalState,
    pub history_bytes: usize,
    /// TRS-FR-VQNB: the position of the output at the end of that history.
    pub position: u64,
    /// The history starts at the position that the tab asked for.
    pub continued: bool,
}

/// How much of the history an attach sends.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AttachWish {
    /// TRS-FR-VQNB: the position that the tab has.
    pub after: Option<u64>,
    /// TRS-FR-MOLC.
    pub most: Option<usize>,
}

/// The typed errors of the contract surface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalError {
    pub code: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<UnavailableReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl TerminalError {
    pub fn new(code: &'static str) -> Self {
        Self { code, reason: None, message: None }
    }

    pub fn with_message(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, reason: None, message: Some(message.into()) }
    }

    pub fn kind_unavailable(reason: UnavailableReason) -> Self {
        Self { code: "kind_unavailable", reason: Some(reason), message: None }
    }
}

impl std::fmt::Display for TerminalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (&self.reason, &self.message) {
            (Some(reason), _) => write!(f, "{}: {}", self.code, reason.code()),
            (None, Some(message)) => write!(f, "{}: {message}", self.code),
            (None, None) => f.write_str(self.code),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TRS-FR-BGDL: the queue scope matches EAC's sandbox scope key.
    #[test]
    fn queue_scope_of_a_worktree_and_of_a_stream() {
        let worktree = TargetRef::Worktree { path: "/repo/wt".into() };
        let stream = TargetRef::WorkStream { stream_id: "s-1".into() };
        assert_eq!(worktree.queue_scope(), "worktree:/repo/wt");
        assert_eq!(stream.queue_scope(), "s-1");
    }

    // TRS-FR-DVBF, TRS-FR-CKIC: the end reasons of the contract, and no
    // exit code in a summary.
    #[test]
    fn the_end_reasons_of_the_contract() {
        let reasons = [
            (EndReason::StartFailed, "\"start_failed\""),
            (EndReason::VmStopped, "\"vm_stopped\""),
            (EndReason::ClientLost, "\"client_lost\""),
            (EndReason::TargetGone, "\"target_gone\""),
        ];
        for (reason, text) in reasons {
            assert_eq!(serde_json::to_string(&reason).unwrap(), text);
        }
        assert!(serde_json::from_str::<EndReason>("\"process_exited\"").is_err());
        let session = crate::terminals::session::Session::new(
            crate::terminals::session::tests::spec("t1"),
            TerminalState::Running,
            None,
        );
        session.process_ended(EndReason::ClientLost);
        let json = serde_json::to_value(session.summary()).unwrap();
        assert_eq!(json["endReason"], "client_lost");
        assert!(json.get("exit_code").is_none() && json.get("exitCode").is_none());
    }

    // TRS-FR-BTMT: a label is trimmed, and an empty or too long one is refused.
    #[test]
    fn a_label_is_trimmed_and_bounded() {
        assert_eq!(clean_label("  build box  ").unwrap(), "build box");
        assert_eq!(clean_label(&"é".repeat(64)).unwrap(), "é".repeat(64));
        assert_eq!(clean_label(&format!(" {} ", "a".repeat(64))).unwrap(), "a".repeat(64));
        for bad in ["", "   ", "\t\n"] {
            assert_eq!(clean_label(bad).unwrap_err().code, "invalid_label");
        }
        assert_eq!(clean_label(&"a".repeat(65)).unwrap_err().code, "invalid_label");
    }

    // TRS-FR-DOMD: the five theme ids and null are accepted; any other value is refused.
    #[test]
    fn a_theme_is_one_of_five_or_null() {
        assert_eq!(parse_theme(None).unwrap(), None);
        for theme in TerminalTheme::ALL {
            assert_eq!(parse_theme(Some(theme.id())).unwrap(), Some(theme));
            assert_eq!(serde_json::to_value(theme).unwrap(), theme.id());
        }
        for bad in ["", "dark", "Paper", "app"] {
            assert_eq!(parse_theme(Some(bad)).unwrap_err().code, "invalid_theme");
        }
    }

    // TRS-FR-BGDL: a target is read from the frontend's shape.
    #[test]
    fn target_ref_reads_the_frontend_shape() {
        let stream: TargetRef =
            serde_json::from_str(r#"{"kind":"work_stream","streamId":"s-9"}"#).unwrap();
        assert_eq!(stream, TargetRef::WorkStream { stream_id: "s-9".into() });
        let worktree: TargetRef =
            serde_json::from_str(r#"{"kind":"worktree","path":"/a"}"#).unwrap();
        assert_eq!(worktree, TargetRef::Worktree { path: "/a".into() });
    }
}

#[cfg(test)]
mod known_to_tests {
    use super::CliVendor;

    impl CliVendor {
        pub const CLAUDE_CODE: Self = Self("claude_code");
        pub const CODEX: Self = Self("codex");
        pub const OPENCODE: Self = Self("opencode");
    }
}
