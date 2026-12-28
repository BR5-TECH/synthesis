//! The Factory state of a project (FOR-FR-NBWQ, FOR-FR-KXZU): one file in the
//! folder of the project in `~/.synthesis`, beside the run store of
//! `GRS-graduation-run-log-storage.md`. Each write replaces the whole file
//! atomically through `FSA-filesystem-access.md`.
//!
//! The file holds ids, hashes, instants, and the reasons of the author's
//! decisions. It holds no item name, description, prompt, agent message, plan
//! item, edge, priority, or setting.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use crate::factory::FactoryError;
use crate::fs::RootFs;
use crate::project::OpenProject as _;

use super::model::{DecidedProposal, FactoryPause, Hold, ItemProfiles, QueueProposal};

/// The folder of the Factory under the store root, beside `q/` and `g/` of the
/// run store.
const FACTORY_DIR: &str = "fy";
const STATE_FILE: &str = "state.json";
/// SPL-FR-NCAH: the spend records, beside the Factory state.
pub const SPEND_FILE: &str = "spend.jsonl";
/// FBR-FR-CJCH: the changes of status, beside the spend records.
const JOURNAL_FILE: &str = "journal.jsonl";
const STATE_VERSION: u32 = 1;

/// FOR-FR-NYEM: an approval.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub item_id: String,
    /// FOR-FR-MKHV, FOR-FR-PGML: the scope fingerprint at the approval.
    pub fingerprint: String,
    /// The text hash of each HLD feature the item cited, by feature id.
    #[serde(default)]
    pub hld_hashes: BTreeMap<String, String>,
    pub at: String,
}

/// FOR-FR-ZNDW: the HLD hashes that a review recorded for an item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HldReview {
    pub item_id: String,
    #[serde(default)]
    pub hld_hashes: BTreeMap<String, String>,
    pub at: String,
}

/// FOR-FR-VZGN: the OpenSpec change that is the task of an item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeLink {
    pub item_id: String,
    pub change: String,
}

/// FOR-FR-KZHC: a task that the Factory state records for one feature, and
/// that is not a task of the plan yet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnpublishedTask {
    pub feature_id: String,
    #[serde(rename = "draftId")]
    pub task_id: String,
    /// FOR-FR-HJIP: the ids of the tasks and the plan items that must merge
    /// first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<String>,
    /// FOR-FR-JWAH: the task, once it exists. The record stays until the whole
    /// action ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    /// FOR-FR-JWAH, GDP-FR-LQWE: the instant from which a second attempt looks
    /// for an issue that the first one made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_attempt_at: Option<String>,
    /// FOR-FR-JWAH, GDP-FR-LQWE: the title of each attempt. The author can
    /// rename the change between two of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attempt_titles: Vec<String>,
    /// FOR-FR-JWAH, GDP-FR-RXUD: the issue that a failed attempt made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<crate::delivery::github::edits::CreatedIssue>,
}

impl UnpublishedTask {
    /// FOR-FR-KZHC: a new record, with no order and no progress.
    pub fn new(feature_id: &str, task_id: &str) -> Self {
        Self { feature_id: feature_id.to_string(), task_id: task_id.to_string(), ..Self::default() }
    }
}

/// FOR-FR-KNKB: the profile overrides of one item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileOverride {
    pub item_id: String,
    #[serde(flatten)]
    pub profiles: ItemProfiles,
}

/// FOR-FR-BIPY: the task record of an item.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemWorkRecord {
    pub item_id: String,
    /// FOR-FR-EHHU: the work stream of the task branch, while it exists.
    #[serde(default)]
    pub stream_id: Option<String>,
    /// FOR-FR-EHHU: the name of the task branch, while it exists.
    #[serde(default)]
    pub branch: Option<String>,
    /// Each run id of the item, in start order.
    #[serde(default)]
    pub runs: Vec<String>,
    /// A merge commit that a record written before the pull request end held.
    /// Read only: no operation writes it now.
    #[serde(default)]
    pub merge_commit: Option<String>,
    /// FOR-FR-OANR: the pull request of the task branch read `merged`.
    #[serde(default)]
    pub merged: bool,
    /// FOR-FR-BIPY: the pull request record, written once it reads `merged`.
    #[serde(default)]
    pub pull_request: Option<crate::graduation::RunPullRequest>,
    /// FMR-FR-HXTN: how the application merged the pull request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_by: Option<crate::factory::merge_rule::model::MergeRecord>,
    /// FMR-FR-FQVU: the refusal of GitHub for one head.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_refusal: Option<crate::factory::merge_rule::model::MergeRefusal>,
}

/// FOR-FR-JZSS: one ad-hoc item. It has no plan item. Its task is
/// the task `task_id`; `openspec_change` is the change name that its run
/// takes (FOR-FR-AIUJ).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdhocRecord {
    pub id: String,
    pub name: String,
    #[serde(rename = "draftId")]
    pub task_id: String,
    #[serde(default)]
    pub openspec_change: Option<String>,
    pub created_at: String,
}

/// FOR-FR-VSBY: the prefix of the id of an ad-hoc item.
pub const ADHOC_PREFIX: &str = "AH-";

/// FOR-FR-VSBY: whether the id has the form of the id of an ad-hoc item.
pub fn is_adhoc_id(id: &str) -> bool {
    id.strip_prefix(ADHOC_PREFIX)
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// FOR-FR-KXZU: the whole Factory state of one project.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateFile {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub approvals: Vec<Approval>,
    #[serde(default)]
    pub reviews: Vec<HldReview>,
    #[serde(default)]
    pub change_links: Vec<ChangeLink>,
    /// FOR-FR-KZHC.
    #[serde(default)]
    pub unpublished: Vec<UnpublishedTask>,
    #[serde(default)]
    pub profiles: Vec<ProfileOverride>,
    #[serde(default)]
    pub tasks: Vec<ItemWorkRecord>,
    #[serde(default)]
    pub pause: Option<FactoryPause>,
    #[serde(default)]
    pub holds: Vec<Hold>,
    /// FOR-FR-FJZW: the items that the author started while no slot was free.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accepted_starts: Vec<String>,
    #[serde(default)]
    pub queue_proposals: Vec<QueueProposal>,
    /// FOR-FR-QLXC: the newest decisions, the oldest one first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decided_proposals: Vec<DecidedProposal>,
    /// FOR-FR-JZSS: the ad-hoc items, in creation order.
    #[serde(default)]
    pub adhoc: Vec<AdhocRecord>,
    /// FOR-FR-TNRU: each Go that is not complete.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gos: Vec<super::go::model::GoRecord>,
    /// FBR-FR-CJCH: the statuses of the last computation. `None` before the
    /// first one.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "crate::factory::brief::journal::store_statuses"
    )]
    pub last_statuses: Option<crate::factory::brief::journal::Statuses>,
    /// FBR-FR-ESSI: the last visit of the author.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_visit: Option<String>,
    /// FBR-FR-LIII: the focus proposal that waits for a decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_proposal: Option<crate::factory::brief::model::FocusProposal>,
}

/// FOR-FR-QLXC: how many decisions the state keeps.
const MAX_DECIDED: usize = 100;

impl StateFile {
    /// FOR-FR-JNZO, FOR-FR-QLXC: take a decided proposal out of the waiting
    /// ones, and keep the decision.
    pub fn decide_proposal(&mut self, proposal: &QueueProposal, accepted: bool) {
        self.queue_proposals.retain(|p| p.id != proposal.id);
        self.decided_proposals.push(DecidedProposal {
            id: proposal.id.clone(),
            comment_ref: proposal.comment_ref.clone(),
            accepted,
        });
        let over = self.decided_proposals.len().saturating_sub(MAX_DECIDED);
        self.decided_proposals.drain(..over);
    }

    /// FOR-FR-JZSS: the ad-hoc item with this id.
    pub fn adhoc_item(&self, item_id: &str) -> Option<&AdhocRecord> {
        self.adhoc.iter().find(|a| a.id == item_id)
    }

    /// FOR-FR-JZSS: the id `AH-<n>` with the next number that no ad-hoc item
    /// holds.
    pub fn next_adhoc_id(&self) -> String {
        let next = self
            .adhoc
            .iter()
            .filter_map(|a| a.id.strip_prefix(ADHOC_PREFIX)?.parse::<u64>().ok())
            .max()
            .map_or(1, |n| n + 1);
        format!("{ADHOC_PREFIX}{next}")
    }

    pub fn approval(&self, item_id: &str) -> Option<&Approval> {
        self.approvals.iter().find(|a| a.item_id == item_id)
    }

    pub fn change_link(&self, item_id: &str) -> Option<&str> {
        self.change_links.iter().find(|c| c.item_id == item_id).map(|c| c.change.as_str())
    }

    pub fn profiles_of(&self, item_id: &str) -> ItemProfiles {
        self.profiles
            .iter()
            .find(|p| p.item_id == item_id)
            .map(|p| p.profiles.clone())
            .unwrap_or_default()
    }

    pub fn task(&self, item_id: &str) -> Option<&ItemWorkRecord> {
        self.tasks.iter().find(|t| t.item_id == item_id)
    }

    /// The task record of the item, made where it has none.
    pub fn task_mut(&mut self, item_id: &str) -> &mut ItemWorkRecord {
        if let Some(at) = self.tasks.iter().position(|t| t.item_id == item_id) {
            return &mut self.tasks[at];
        }
        self.tasks
            .push(ItemWorkRecord { item_id: item_id.to_string(), ..ItemWorkRecord::default() });
        self.tasks.last_mut().expect("a record was just pushed")
    }

    pub fn hold(&self, item_id: &str) -> Option<&Hold> {
        self.holds.iter().find(|h| h.item_id == item_id)
    }

    /// FOR-FR-FJZW: whether the author started the item and it waits.
    pub fn start_accepted(&self, item_id: &str) -> bool {
        self.accepted_starts.iter().any(|id| id == item_id)
    }

    /// FOR-FR-FJZW: accept the start of the item.
    pub fn accept_start(&mut self, item_id: &str) {
        if !self.start_accepted(item_id) {
            self.accepted_starts.push(item_id.to_string());
        }
    }

    /// The item whose task record holds the run.
    pub fn item_of_run(&self, run_id: &str) -> Option<&str> {
        self.tasks.iter().find(|t| t.runs.iter().any(|r| r == run_id)).map(|t| t.item_id.as_str())
    }

    /// HLI-FR-KMWT, FOR-FR-ZNDW: the latest text hash recorded for the HLD
    /// feature `feature_id` by the approval or a review of the item.
    pub fn recorded_hash(&self, item_id: &str, feature_id: &str) -> Option<String> {
        let approval = self
            .approval(item_id)
            .and_then(|a| a.hld_hashes.get(feature_id).map(|h| (a.at.as_str(), h)));
        let review = self
            .reviews
            .iter()
            .filter(|r| r.item_id == item_id)
            .filter_map(|r| r.hld_hashes.get(feature_id).map(|h| (r.at.as_str(), h)))
            .max_by(|a, b| a.0.cmp(b.0));
        match (approval, review) {
            (Some(a), Some(r)) => Some(if r.0 >= a.0 { r.1 } else { a.1 }.clone()),
            (Some((_, h)), None) | (None, Some((_, h))) => Some(h.clone()),
            (None, None) => None,
        }
    }
}

/// The folder of the Factory files of the open project.
#[derive(Clone)]
pub struct FactoryHome {
    pub dir: RootFs,
    pub project_key: String,
}

impl FactoryHome {
    pub fn state_path(&self) -> PathBuf {
        self.dir.path().join(STATE_FILE)
    }

    pub fn journal_path(&self) -> PathBuf {
        self.dir.path().join(JOURNAL_FILE)
    }

    pub fn spend_path(&self) -> PathBuf {
        self.dir.path().join(SPEND_FILE)
    }
}

/// A project key reduced to one path-safe segment.
pub fn key_segment(key: &str) -> String {
    let mut out: String =
        key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "project".to_string()
    } else {
        out
    }
}

/// The Factory folder of the project with this key, below the store root.
pub(crate) fn folder_in(root: &std::path::Path, key: &str) -> PathBuf {
    root.join(FACTORY_DIR).join(key_segment(key))
}

/// FOR-FR-QJMR: whether the author paused the Factory of a project. The project can
/// be closed.
pub(crate) fn is_paused(fs: &crate::fs::FsAccess, root: &std::path::Path, key: &str) -> bool {
    let bytes = fs.read_bytes(folder_in(root, key).join(STATE_FILE)).unwrap_or_default();
    serde_json::from_slice::<StateFile>(&bytes).is_ok_and(|state| state.pause.is_some())
}

/// FOR-FR-NBWQ: the Factory folder of the open project, or `no_project_open`.
pub fn home<R: Runtime>(app: &AppHandle<R>) -> Result<FactoryHome, FactoryError> {
    crate::factory::settings::project_root(app)?;
    let key = app.open_project_state().map(|p| p.slot_key()).unwrap_or_default();
    if key.is_empty() {
        return Err(FactoryError::no_project());
    }
    let fs = crate::graduation::store_fs(app).map_err(|_| FactoryError::no_project())?;
    let base = crate::graduation::store_base(app).map_err(|_| FactoryError::state_unavailable())?;
    let dir = folder_in(&base.root, &key);
    Ok(FactoryHome { dir: RootFs::new(dir, fs), project_key: key })
}

/// FOR-FR-NBWQ: the stored state. A project with no file has the empty state.
/// A file that cannot be read is an error, so no write replaces it with less.
pub fn load(home: &FactoryHome) -> Result<StateFile, FactoryError> {
    let path = home.state_path();
    if !home.dir.is_file(&path) {
        return Ok(StateFile::default());
    }
    let text = home.dir.read_text(&path).map_err(|_| FactoryError::state_unavailable())?;
    serde_json::from_str(&text).map_err(|_| FactoryError::state_unavailable())
}

/// FOR-FR-NBWQ: replace the whole state atomically.
pub fn save(home: &FactoryHome, state: &StateFile) -> Result<(), FactoryError> {
    let mut stored = state.clone();
    stored.version = STATE_VERSION;
    let text =
        serde_json::to_string_pretty(&stored).map_err(|_| FactoryError::state_unavailable())?;
    home.dir
        .write_text_atomic(home.state_path(), &text)
        .map_err(|_| FactoryError::state_unavailable())
}

/// The lock of one project's Factory state. Each read-change-write of the
/// state, and each start, holds it, so two callers never write over each
/// other and an item never starts twice (FOR-FR-VCOV).
pub fn lock_for(project_key: &str) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
    let locks = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = locks.lock().unwrap_or_else(|p| p.into_inner());
    map.entry(project_key.to_string()).or_insert_with(|| Arc::new(Mutex::new(()))).clone()
}

/// The lock that each start of a run holds, apart from the state lock, so a
/// start can read and write the state while it holds it (FOR-FR-VCOV).
pub fn start_lock_for(project_key: &str) -> Arc<Mutex<()>> {
    lock_for(&format!("start:{project_key}"))
}

/// FOR-FR-JWAH: the lock that each creation of the tasks of a feature holds
/// from its check to the removal of the records, so two calls never create two
/// tasks for one task.
pub fn publish_lock_for(project_key: &str) -> Arc<Mutex<()>> {
    lock_for(&format!("publish:{project_key}"))
}

/// FOR-FR-TNRU: the lock that a Go holds, so two of them never run together.
pub fn go_lock_for(project_key: &str) -> Arc<Mutex<()>> {
    lock_for(&format!("go:{project_key}"))
}

/// Read, change, and write the state under the project lock. A change that
/// returns an error writes nothing (FOR-FR-UTFO).
pub fn update<T>(
    home: &FactoryHome,
    change: impl FnOnce(&mut StateFile) -> Result<T, FactoryError>,
) -> Result<T, FactoryError> {
    let lock = lock_for(&home.project_key);
    let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut state = load(home)?;
    let before = state.clone();
    let out = change(&mut state)?;
    if state != before {
        save(home, &state)?;
    }
    Ok(out)
}
