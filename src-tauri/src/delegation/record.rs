//! The delegation record (DLG-FR-FYYP): what the delegation card shows. It is
//! kept in the repository machine store and is never committed or shared.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use super::a2a::A2aTaskState;
use super::remote::RemoteTask;
use crate::fs::{EntryKind, FsError, RootFs};

/// DLG-FR-FXKB: the event of a changed record.
pub const DELEGATION_CHANGED: &str = "delegation-changed";

const DIR: &str = "delegations";

/// The refusal of a write for a discussion that was removed (DLG-FR-RWCA).
pub const ERR_DISCUSSION_REMOVED: &str = "discussion_removed";

/// DLG-FR-RWCA: the record folders of the removed discussions. A record of one
/// is not written again. The lock also orders a write and a removal.
static REMOVED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn removed() -> MutexGuard<'static, BTreeSet<PathBuf>> {
    REMOVED.lock().unwrap_or_else(|e| e.into_inner())
}

/// DLG-FR-FDIF, DLG-FR-PIGN: the state of one task as the card shows it.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DelegatedTaskState {
    #[default]
    Queued,
    Working,
    Done,
    Failed,
    Cancelled,
    Interrupted,
    /// A message of a remote task waits for the author (RDG-FR-BIVT).
    AwaitingApproval,
    /// A remote agent asks for more input (RDG-FR-CWLT).
    InputRequired,
    /// The author refused the message of a remote task (RDG-FR-OWRF).
    Refused,
}

impl DelegatedTaskState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Working => "working",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Interrupted => "interrupted",
            Self::AwaitingApproval => "awaiting_approval",
            Self::InputRequired => "input_required",
            Self::Refused => "refused",
        }
    }

    pub fn is_terminal(self) -> bool {
        !matches!(self, Self::Queued | Self::Working | Self::AwaitingApproval | Self::InputRequired)
    }

    /// The A2A state of the task. An interrupted task reads as failed.
    pub fn a2a(self) -> A2aTaskState {
        match self {
            Self::Queued | Self::AwaitingApproval => A2aTaskState::Submitted,
            Self::Working | Self::InputRequired => A2aTaskState::Working,
            Self::Done => A2aTaskState::Completed,
            Self::Cancelled | Self::Refused => A2aTaskState::Canceled,
            Self::Failed | Self::Interrupted => A2aTaskState::Failed,
        }
    }
}

/// Why a task failed. Never a payload of a provider.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskFailure {
    TimedOut,
    AgentUnavailable,
    EmptyReply,
    ModelFailed,
}

impl TaskFailure {
    pub fn label(self) -> &'static str {
        match self {
            Self::TimedOut => "timed_out",
            Self::AgentUnavailable => "agent_unavailable",
            Self::EmptyReply => "empty_reply",
            Self::ModelFailed => "model_failed",
        }
    }
}

/// One tool call of a sub-agent.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DelegatedToolCall {
    pub id: String,
    pub tool: String,
    pub state: String,
    pub key_input: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DelegatedTask {
    pub id: String,
    pub agent: String,
    pub title: String,
    pub state: DelegatedTaskState,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub failure: Option<TaskFailure>,
    #[serde(default)]
    pub tool_calls: Vec<DelegatedToolCall>,
    pub result: Option<String>,
    /// RDG-FR-IYBD: the remote part of a task for a remote agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteTask>,
}

impl DelegatedTask {
    pub fn queued(id: String, agent: String, title: String) -> Self {
        Self {
            id,
            agent,
            title,
            state: DelegatedTaskState::Queued,
            started_at: None,
            ended_at: None,
            failure: None,
            tool_calls: Vec::new(),
            result: None,
            remote: None,
        }
    }

    /// Whether the message of a remote task left this computer, so the task
    /// lives on after a restart (RDG-FR-XCOV).
    pub fn is_sent_remote(&self) -> bool {
        self.remote.as_ref().is_some_and(RemoteTask::was_sent)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Delegation {
    pub id: String,
    pub discussion_id: String,
    pub turn_id: String,
    pub coordinator: String,
    pub created_at: String,
    pub tasks: Vec<DelegatedTask>,
}

impl Delegation {
    pub fn task(&self, task_id: &str) -> Option<&DelegatedTask> {
        self.tasks.iter().find(|t| t.id == task_id)
    }

    pub fn all_ended(&self) -> bool {
        self.tasks.iter().all(|t| t.state.is_terminal())
    }

    /// DLG-FR-PIGN: a task that was not ended, and runs no more, was interrupted.
    pub fn interrupted(mut self) -> Self {
        for task in &mut self.tasks {
            if !task.state.is_terminal() && !task.is_sent_remote() {
                task.state = DelegatedTaskState::Interrupted;
            }
        }
        self
    }

    /// The record as a surface gets it: with no protocol state of a remote task.
    pub fn public(mut self) -> Self {
        for remote in self.tasks.iter_mut().filter_map(|t| t.remote.as_mut()) {
            remote.protocol = None;
        }
        self
    }
}

/// DLG-FR-ZMKD: the folder that holds the records of one discussion.
fn folder_of(discussion_id: &str) -> PathBuf {
    PathBuf::from(DIR).join(discussion_id)
}

fn file_of(delegation_id: &str) -> String {
    format!("{delegation_id}.json")
}

/// Whether `id` is a plain file name, so an id from the frontend cannot name a
/// file elsewhere.
pub fn is_valid_id(id: &str) -> bool {
    crate::notes::is_valid_id(id)
}

/// A record that does not read. The error holds no content of the record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable {
    pub id: String,
    pub error: String,
}

/// The records of one discussion that read, and those that do not.
#[derive(Debug, Default)]
pub struct Listing {
    pub records: Vec<Delegation>,
    pub unreadable: Vec<Unreadable>,
}

pub fn save(store: &RootFs, delegation: &Delegation) -> Result<(), String> {
    if !is_valid_id(&delegation.id) || !is_valid_id(&delegation.discussion_id) {
        return Err("invalid_id".to_string());
    }
    let text = serde_json::to_string(delegation).map_err(|e| e.to_string())?;
    let folder = folder_of(&delegation.discussion_id);
    let removed = removed();
    if removed.contains(&store.path().join(&folder)) {
        return Err(ERR_DISCUSSION_REMOVED.to_string());
    }
    store.write_text_atomic(folder.join(file_of(&delegation.id)), &text).map_err(|e| e.to_string())
}

/// The record at `path`, or `None` where there is no file.
fn read(store: &RootFs, path: PathBuf) -> Result<Option<Delegation>, String> {
    let text = match store.read_text(path) {
        Ok(text) => text,
        Err(FsError::NotFound { .. }) => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    // A parse error can quote a value of the record, so only its place is kept
    // (DLG-FR-XQUJ).
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|e| format!("{:?} error at line {} column {}", e.classify(), e.line(), e.column()))
}

/// The entries of `folder` of one kind. An absent folder has none.
fn names(store: &RootFs, folder: PathBuf, kind: EntryKind) -> Result<Vec<String>, String> {
    match store.list_dir(folder) {
        Ok(entries) => Ok(entries.into_iter().filter(|e| e.kind == kind).map(|e| e.name).collect()),
        Err(FsError::NotFound { .. }) | Err(FsError::NotADirectory { .. }) => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

/// The record of `id`, in whichever discussion folder holds it. `None` where no
/// folder does. A command that names a record alone finds it this way.
pub fn load(store: &RootFs, id: &str) -> Result<Option<Delegation>, String> {
    if !is_valid_id(id) {
        return Ok(None);
    }
    for folder in names(store, PathBuf::from(DIR), EntryKind::Dir)? {
        if let Some(found) = read(store, PathBuf::from(DIR).join(folder).join(file_of(id)))? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

/// DLG-FR-FXKB, DLG-FR-ZMKD: the records of one discussion, oldest first. Only
/// the folder of that discussion is read.
pub fn list(store: &RootFs, discussion_id: &str) -> Result<Listing, String> {
    let mut listing = Listing::default();
    if !is_valid_id(discussion_id) {
        return Ok(listing);
    }
    let folder = folder_of(discussion_id);
    for name in names(store, folder.clone(), EntryKind::File)? {
        let Some(id) = name.strip_suffix(".json").filter(|id| is_valid_id(id)) else { continue };
        match read(store, folder.join(&name)) {
            Ok(Some(record)) => listing.records.push(record),
            Ok(None) => {}
            Err(error) => listing.unreadable.push(Unreadable { id: id.to_string(), error }),
        }
    }
    listing.records.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));
    Ok(listing)
}

/// RDG-FR-JEYM: write one returned file of a remote task, unless its discussion
/// was removed. The lock of the removal holds until the write ends.
pub fn write_file(
    store: &RootFs,
    discussion_id: &str,
    path: PathBuf,
    bytes: &[u8],
) -> Result<(), String> {
    let removed = removed();
    if removed.contains(&store.path().join(folder_of(discussion_id))) {
        return Err(ERR_DISCUSSION_REMOVED.to_string());
    }
    store.write_bytes_atomic(path, bytes).map_err(|e| e.to_string())
}

/// Every record of the store that reads, of every discussion.
pub fn load_all(store: &RootFs) -> Vec<Delegation> {
    let folders = names(store, PathBuf::from(DIR), EntryKind::Dir).unwrap_or_default();
    folders.iter().flat_map(|id| list(store, id).map(|l| l.records).unwrap_or_default()).collect()
}

/// The folder of the returned files of one discussion (RDG-FR-PIKV).
pub fn files_folder_of(discussion_id: &str) -> PathBuf {
    PathBuf::from("remote_files").join(discussion_id)
}

/// DLG-FR-RWCA: remove every record of one discussion, and refuse a later write
/// of one. A discussion with no record has nothing to remove.
pub fn remove_discussion(store: &RootFs, discussion_id: &str) -> Result<(), String> {
    if !is_valid_id(discussion_id) {
        return Ok(());
    }
    let folder = folder_of(discussion_id);
    // RDG-FR-JEYM: cancel its remote tasks first.
    crate::remote_delegation::discussion_removed(store.path(), discussion_id);
    let mut removed = removed();
    removed.insert(store.path().join(&folder));
    // RDG-FR-JEYM: the returned files of its remote tasks go with the records.
    match store.delete_under(store.path(), files_folder_of(discussion_id), true) {
        Ok(()) | Err(FsError::NotFound { .. }) => {}
        Err(e) => {
            removed.remove(&store.path().join(&folder));
            return Err(e.to_string());
        }
    }
    match store.delete_under(store.path(), &folder, true) {
        Ok(()) | Err(FsError::NotFound { .. }) => Ok(()),
        Err(e) => {
            removed.remove(&store.path().join(&folder));
            Err(e.to_string())
        }
    }
}

/// DLG-FR-RWCA: the deletion of a discussion failed after its records went, so
/// the discussion stays and takes new records.
pub fn keep_discussion(store: &RootFs, discussion_id: &str) {
    removed().remove(&store.path().join(folder_of(discussion_id)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str, discussion: &str, created: &str) -> Delegation {
        let mut task = DelegatedTask::queued("t1".into(), "arch".into(), "Map".into());
        task.state = DelegatedTaskState::Working;
        let mut done = DelegatedTask::queued("t2".into(), "sec".into(), "Check".into());
        done.state = DelegatedTaskState::Done;
        Delegation {
            id: id.into(),
            discussion_id: discussion.into(),
            turn_id: "turn-1".into(),
            coordinator: "lead".into(),
            created_at: created.into(),
            tasks: vec![task, done],
        }
    }

    // DLG-FR-FYYP, DLG-FR-FXKB, DLG-FR-ZMKD, DLG-FR-PIGN: records are kept and
    // read by discussion, oldest first. A record that does not read is named
    // with no content of it, and a task that was not ended reads as interrupted.
    #[test]
    fn records_list_by_discussion_and_read_interrupted() {
        let dir = tempfile::tempdir().unwrap();
        let store = RootFs::for_root(dir.path());
        assert!(list(&store, "d").unwrap().records.is_empty());
        save(&store, &record("b", "d", "2026-01-02T00:00:00Z")).unwrap();
        save(&store, &record("a", "d", "2026-01-01T00:00:00Z")).unwrap();
        save(&store, &record("c", "other", "2026-01-01T00:00:00Z")).unwrap();
        assert!(dir.path().join("delegations/other/c.json").is_file());
        store.write_text_atomic("delegations/d/e.json", r#"{"id":"SECRET-TITLE"}"#).unwrap();
        // A file of another discussion that does not read is never opened.
        store.write_text_atomic("delegations/other/f.json", "{").unwrap();
        let listing = list(&store, "d").unwrap();
        let ids: Vec<_> = listing.records.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
        let unreadable: Vec<_> = listing.unreadable.iter().map(|u| u.id.as_str()).collect();
        assert_eq!(unreadable, ["e"]);
        assert!(!listing.unreadable[0].error.contains("SECRET-TITLE"));
        // A command that names a record alone finds it in its folder.
        let states: Vec<_> = load(&store, "c")
            .unwrap()
            .unwrap()
            .interrupted()
            .tasks
            .iter()
            .map(|t| t.state)
            .collect();
        assert_eq!(states, [DelegatedTaskState::Interrupted, DelegatedTaskState::Done]);
        assert!(load(&store, "e").is_err());
        for absent in ["z", "../a"] {
            assert_eq!(load(&store, absent), Ok(None), "{absent}");
        }
    }

    // DLG-FR-RWCA: the removal of a discussion removes its records and no other,
    // succeeds again, and no record of that discussion is written afterwards.
    #[test]
    fn a_removed_discussion_keeps_no_record() {
        let dir = tempfile::tempdir().unwrap();
        let store = RootFs::for_root(dir.path());
        let gone = record("a", "d", "2026-01-01T00:00:00Z");
        save(&store, &gone).unwrap();
        save(&store, &record("c", "other", "2026-01-01T00:00:00Z")).unwrap();
        for _ in 0..2 {
            remove_discussion(&store, "d").unwrap();
        }
        assert_eq!(save(&store, &gone), Err(ERR_DISCUSSION_REMOVED.to_string()));
        // RDG-FR-JEYM: nor a returned file of one of its tasks.
        let file = files_folder_of("d").join("t1/f1");
        assert_eq!(
            write_file(&store, "d", file.clone(), b"x"),
            Err(ERR_DISCUSSION_REMOVED.to_string())
        );
        assert!(!dir.path().join(file).exists());
        assert!(!dir.path().join("delegations/d").exists());
        assert_eq!(list(&store, "other").unwrap().records.len(), 1);
        keep_discussion(&store, "d");
        save(&store, &gone).unwrap();
    }
}
