//! The shapes of the Maintainer (`MNT-maintainer.md` contract surface), and
//! what the Factory folder keeps of it.

use serde::{Deserialize, Serialize};

/// MNT-FR-NAIU: the actions of one run that the author did not ask for.
pub const RUN_BUDGET: usize = 2;
/// MNT-FR-AZLW: how many actions are kept.
pub const MAX_ACTIONS: usize = 200;
/// FTL-FR-LGPZ: the longest text of an action.
pub const MAX_ACTION_TEXT: usize = 2000;

/// MNT-FR-RXTK: the kinds of a signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalKind {
    NoProgress,
    RepeatedFailure,
    ReviewNotConverging,
    HighSpend,
    RunStopped,
    SameCause,
    ItemMerged,
    ItemStuck,
}

impl SignalKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoProgress => "no_progress",
            Self::RepeatedFailure => "repeated_failure",
            Self::ReviewNotConverging => "review_not_converging",
            Self::HighSpend => "high_spend",
            Self::RunStopped => "run_stopped",
            Self::SameCause => "same_cause",
            Self::ItemMerged => "item_merged",
            Self::ItemStuck => "item_stuck",
        }
    }

    /// MNT-FR-OUGV: a signal of a turn that is live now wakes the agent also at
    /// the first look.
    pub fn is_of_live_turn(self) -> bool {
        matches!(self, Self::NoProgress | Self::RepeatedFailure)
    }
}

/// MNT-FR-UAHW: what a signal is about: one run, or the floor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum SignalSubject {
    Run {
        run_id: String,
        /// MNT-FR-RXLH: the run is stopped, so its discussion is `failure`.
        stopped: bool,
    },
    Floor,
}

impl SignalSubject {
    /// Whether two signals go into one event turn.
    pub fn same_thread(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Run { run_id: a, .. }, Self::Run { run_id: b, .. }) => a == b,
            (Self::Floor, Self::Floor) => true,
            _ => false,
        }
    }
}

/// MNT-FR-RXTK: one signal. The text states its facts in words of the
/// application, and holds no text of an agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Signal {
    pub kind: SignalKind,
    pub subject: SignalSubject,
    pub key: String,
    pub text: String,
    /// MNT-FR-EBMO: a turn for this signal was lost before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub retried: bool,
}

/// MNT contract surface: the kind of an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    Message,
    Restart,
    Hold,
    Pause,
}

impl ActionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Message => "message",
            Self::Restart => "restart",
            Self::Hold => "hold",
            Self::Pause => "pause",
        }
    }
}

/// MNT-FR-CKVS: who caused an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionCause {
    Event,
    Author,
    /// An agent outside the application. No action has this cause now: an earlier
    /// build wrote it (MNT-FR-CKVS).
    External,
}

impl ActionCause {
    /// MNT-FR-NAIU: whether the budget of a run limits the action. The author
    /// asked for it in the application, or nobody did.
    pub fn is_limited(self) -> bool {
        self != Self::Author
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Event => "event",
            Self::Author => "author",
            Self::External => "external",
        }
    }
}

/// MNT-FR-AZLW: what an action did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionOutcome {
    #[default]
    Done,
    /// GRD-FR-IYYT: a restart stopped the turn, and it did not start again.
    StoppedOnly,
}

/// MNT-FR-GIMW: how a run went on after an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultKind {
    Merged,
    StoppedAgain,
    WentOn,
    Ended,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionResult {
    pub kind: ResultKind,
    pub at: String,
}

/// MNT contract surface: `MaintainerAction`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintainerAction {
    pub id: String,
    pub at: String,
    pub kind: ActionKind,
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub item_id: Option<String>,
    pub cause: ActionCause,
    #[serde(default)]
    pub signals: Vec<String>,
    pub reason: String,
    #[serde(default)]
    pub until: Vec<String>,
    #[serde(default)]
    pub outcome: ActionOutcome,
    /// MNT-FR-GIMW: `None` until it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<ActionResult>,
}

/// MNT-FR-DSGE: the event turn that runs now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventTurn {
    /// `None` until the dispatch answers.
    #[serde(default)]
    pub turn_id: Option<String>,
    /// The Synthesis comment that starts the turn.
    pub comment_id: String,
    pub started_at: String,
    pub signals: Vec<String>,
    /// MNT-FR-EBMO: the signals themselves, which a lost turn gives back.
    #[serde(default)]
    pub taken: Vec<Signal>,
}

/// MNT-FR-JDKX: a key that woke the agent already.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeenKey {
    pub key: String,
    /// The run of the signal, so its keys go with the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
}

/// What the Factory folder keeps of the Maintainer of one project.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintainerFile {
    #[serde(default)]
    pub version: u32,
    /// MNT-FR-OUGV: the first look with the setting on is done.
    #[serde(default)]
    pub started: bool,
    #[serde(default)]
    pub seen: Vec<SeenKey>,
    #[serde(default)]
    pub pending: Vec<Signal>,
    #[serde(default)]
    pub turn: Option<EventTurn>,
    /// MNT-FR-DSGE: the end of the event turn before.
    #[serde(default)]
    pub turn_ended_at: Option<String>,
    /// MNT-FR-AZLW: the oldest one first.
    #[serde(default)]
    pub actions: Vec<MaintainerAction>,
}

impl MaintainerFile {
    pub fn has_seen(&self, key: &str) -> bool {
        self.seen.iter().any(|s| s.key == key)
    }

    /// MNT-FR-EBMO: put the signals of a lost turn back as pending, each one time.
    /// Answers how many are back.
    pub fn give_back(&mut self, turn: &EventTurn) -> usize {
        let again: Vec<Signal> = turn
            .taken
            .iter()
            .filter(|s| !s.retried && !self.pending.iter().any(|p| p.key == s.key))
            .map(|s| Signal { retried: true, ..s.clone() })
            .collect();
        let count = again.len();
        self.pending.splice(0..0, again);
        count
    }

    /// MNT-FR-NAIU: how many limited actions the run has left.
    pub fn budget_left(&self, run_id: &str) -> usize {
        let used = self
            .actions
            .iter()
            .filter(|a| {
                a.cause.is_limited()
                    && a.run_id.as_deref() == Some(run_id)
                    && matches!(a.kind, ActionKind::Message | ActionKind::Restart)
            })
            .count();
        RUN_BUDGET.saturating_sub(used)
    }

    /// MNT-FR-AZLW: keep an action, and the newest ones alone.
    pub fn record(&mut self, action: MaintainerAction) {
        self.actions.push(action);
        let over = self.actions.len().saturating_sub(MAX_ACTIONS);
        self.actions.drain(..over);
    }
}
