//! CFR-FR-YDQW: what waits for a person, kept in the machine store of the
//! repository. The records hold content of the project, so none of them is logged and
//! none is committed.

use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::disk::same;
use super::pieces::Piece;
use super::tree::{Unit, UnitKind};
use crate::fs::RootFs;

/// The file in the machine store (RMS-FR-KVTU).
pub const FILE: &str = "conflicts.json";

/// Where a file that cannot be read stays.
const BROKEN: &str = "conflicts.broken.json";

/// The ledger cannot be read or written.
pub const ERR_LEDGER: &str = "conflict_store_unavailable";

/// One version of a piece. No value is a side that does not have it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub value: Option<Value>,
    /// The name of the person, from Git.
    pub by: String,
    /// The Git identity of this computer wrote it (CFR-FR-TDYW).
    pub you: bool,
    /// RFC 3339 UTC.
    pub at: String,
    /// The commit that brought it. Absent for an edit that is not shared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
}

/// An answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Use {
    InUse,
    Waiting,
    Text,
}

/// CFR-FR-AUZX: what the default agent thinks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    #[serde(default, rename = "use", skip_serializing_if = "Option::is_none")]
    pub answer: Option<Use>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
    pub reason: String,
}

/// What the author decided.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decided {
    #[serde(rename = "use")]
    pub answer: Use,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub at: String,
    /// The value that the decision wrote, and the piece where it stands.
    pub value: Option<Value>,
    pub piece: Piece,
}

/// Two versions of one piece.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub id: String,
    pub unit: Unit,
    pub piece: Piece,
    pub before: Option<Value>,
    pub in_use: Version,
    pub waiting: Version,
    /// `false` while the value in use is in no commit (CFR-FR-GNVQ).
    pub shared: bool,
    /// The join that found it has not ended. Nobody sees it before (CFR-FR-NZAS).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub settling: bool,
    /// The task has other edits that are not shared, so a decision stays on this
    /// computer (CFR-FR-SEBT). Only the list has it, and no record.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<Suggestion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<Decided>,
}

/// CFR-FR-GROJ: what a record says about conflicts: the kinds of their units alone.
pub fn kinds_of<'a>(conflicts: impl Iterator<Item = &'a Conflict>) -> String {
    let kinds: std::collections::BTreeSet<String> = conflicts
        .filter_map(|c| serde_json::to_value(c.unit.kind).ok()?.as_str().map(str::to_string))
        .collect();
    kinds.into_iter().collect::<Vec<_>>().join(" ")
}

impl Conflict {
    pub fn is_open(&self) -> bool {
        self.decision.is_none() && !self.settling
    }

    /// Whether both are about one place of one thing.
    pub fn same_place(&self, unit: &Unit, piece: &Piece) -> bool {
        let same_unit = match (&self.unit.id, &unit.id) {
            (Some(a), Some(b)) => a == b && self.unit.kind == unit.kind,
            _ => self.unit.path == unit.path,
        };
        let same_passage = match (&self.piece.passage, &piece.passage) {
            // The text around a passage can be another one now.
            (Some(old), Some(new)) => {
                let at = super::text::find(&old.text, old.span, &new.text);
                let end = |span: super::text::Span| span.start + span.len;
                at == new.span || (at.start < end(new.span) && new.span.start < end(at))
            }
            (old, new) => old == new,
        };
        same_unit && self.piece.key == piece.key && same_passage
    }

    /// Whether the thing is one of the project at `offset` of the repository.
    pub fn is_in(&self, offset: &str) -> bool {
        is_in(&self.unit.path, offset)
    }
}

/// CFR-FR-NZAS: whether a path is for the project at `offset`. A path that belongs to
/// no project is for each one, so it never waits where nobody sees it.
pub fn is_in(path: &str, offset: &str) -> bool {
    path.starts_with(&format!("{offset}.synthesis/"))
        || !(path.starts_with(".synthesis/") || path.contains("/.synthesis/"))
}

/// CFR-FR-CNTL: another person decided about a value that this person shared.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notice {
    pub id: String,
    pub unit: Unit,
    pub piece: Piece,
    pub was: Version,
    pub now: Version,
}

/// Everything that the file holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ledger {
    pub conflicts: Vec<Conflict>,
    pub notices: Vec<Notice>,
    /// Changes of the last join with a conflict that fitted.
    pub joined: usize,
    /// Records of a newer build. They stay in the file as they are.
    unknown: Stored,
}

/// The file. Each record is read alone, so one that this build does not know hides no
/// other one and stops no sync (CFR-FR-YDQW).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    conflicts: Vec<Value>,
    notices: Vec<Value>,
    joined: usize,
}

fn known<T: serde::de::DeserializeOwned>(records: Vec<Value>) -> (Vec<T>, Vec<Value>) {
    let mut others = Vec::new();
    let mut read = Vec::new();
    for record in records {
        match serde_json::from_value(record.clone()) {
            Ok(value) => read.push(value),
            Err(_) => others.push(record),
        }
    }
    (read, others)
}

impl Ledger {
    fn parse(text: &str) -> Option<Ledger> {
        let stored: Stored = serde_json::from_str(text).ok()?;
        let (conflicts, more) = known(stored.conflicts);
        let (notices, others) = known(stored.notices);
        let unknown = Stored { conflicts: more, notices: others, joined: 0 };
        Some(Ledger { conflicts, notices, joined: stored.joined, unknown })
    }

    fn write(&self) -> Option<String> {
        fn all<T: Serialize>(known: &[T], others: &[Value]) -> Option<Vec<Value>> {
            let known = known.iter().map(|record| serde_json::to_value(record).ok());
            known.chain(others.iter().cloned().map(Some)).collect()
        }
        let stored = Stored {
            conflicts: all(&self.conflicts, &self.unknown.conflicts)?,
            notices: all(&self.notices, &self.unknown.notices)?,
            joined: self.joined,
        };
        serde_json::to_string(&stored).ok()
    }
}

impl Ledger {
    pub fn open_in(&self, offset: &str) -> usize {
        self.conflicts.iter().filter(|c| c.is_open() && c.is_in(offset)).count()
    }

    pub fn notices_in(&self, offset: &str) -> usize {
        self.notices.iter().filter(|notice| is_in(&notice.unit.path, offset)).count()
    }

    pub fn find(&mut self, id: &str) -> Option<&mut Conflict> {
        self.conflicts.iter_mut().find(|conflict| conflict.id == id)
    }

    /// The conflicts of a task whose value in use is in no commit.
    pub fn unshared(&mut self) -> impl Iterator<Item = &mut Conflict> {
        let is_unshared =
            |c: &&mut Conflict| c.is_open() && !c.shared && c.unit.kind == UnitKind::Task;
        self.conflicts.iter_mut().filter(is_unshared)
    }

    /// Add a conflict. One about the same place takes the new versions (CFR-FR-HJGR), so
    /// a join that runs two times makes nothing twice. CFR-FR-GUGD: another version of
    /// this person that waits already stays as a conflict of its own.
    pub fn arrive(&mut self, new: Conflict) {
        let takes = |old: &&mut Conflict| {
            old.decision.is_none()
                && old.same_place(&new.unit, &new.piece)
                && (!old.waiting.you
                    || same(old.waiting.value.as_ref(), new.waiting.value.as_ref()))
        };
        let old = self.conflicts.iter_mut().find(takes);
        match old {
            Some(old) => {
                let id = std::mem::take(&mut old.id);
                *old = Conflict { id, ..new };
            }
            None => self.conflicts.push(new),
        }
    }
}

impl Ledger {
    /// Add a notice. A join that runs two times tells it once.
    pub fn tell(&mut self, new: Notice) {
        let same =
            |old: &Notice| (&old.unit, &old.piece, &old.now) == (&new.unit, &new.piece, &new.now);
        if !self.notices.iter().any(same) {
            self.notices.push(new);
        }
    }
}

/// CFR-FR-YDQW: a file that is no ledger stops no sync. It stays beside the new one.
fn set_aside(store: &RootFs) -> Ledger {
    let moved = store.access().move_path(store.join(FILE), store.join(BROKEN)).is_ok();
    crate::logging::log_warn(
        &crate::logging::Unpublished,
        &crate::logging::BUFFER,
        &[crate::logging::Domain::Backend],
        "the list of conflicts could not be read",
        crate::log_fields! { "set_aside" => moved },
    );
    Ledger::default()
}

/// One writer at a time: the background thread and the commands share the file.
static GATE: Mutex<()> = Mutex::new(());

/// The ledger of one repository.
#[derive(Clone)]
pub struct Book {
    store: Option<RootFs>,
}

impl Book {
    /// The ledger in the machine store of a repository. A store that cannot be
    /// opened gives a book that refuses each change.
    pub fn new(store: Option<RootFs>) -> Book {
        Book { store }
    }

    /// Another folder that the same file access reaches: the hidden worktree.
    pub fn reach(&self, folder: &std::path::Path) -> Result<RootFs, String> {
        let store = self.store.as_ref().ok_or(ERR_LEDGER)?;
        Ok(store.rerooted(folder.to_path_buf()))
    }

    fn gate() -> MutexGuard<'static, ()> {
        GATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn load(&self) -> Result<Ledger, String> {
        let store = self.store.as_ref().ok_or(ERR_LEDGER)?;
        match store.read_text(FILE) {
            Ok(text) => Ok(Ledger::parse(&text).unwrap_or_else(|| set_aside(store))),
            Err(_) if !store.is_file(FILE) => Ok(Ledger::default()),
            Err(_) => Err(ERR_LEDGER.to_string()),
        }
    }

    /// Whether a machine store is there. Without one, nothing can wait.
    pub fn is_there(&self) -> bool {
        self.store.is_some()
    }

    /// What waits now.
    pub fn read(&self) -> Result<Ledger, String> {
        let _gate = Book::gate();
        self.load()
    }

    /// Change the ledger, and answer what the change answers. A change that fails
    /// writes nothing.
    pub fn change<T>(
        &self,
        change: impl FnOnce(&mut Ledger) -> Result<T, String>,
    ) -> Result<T, String> {
        let _gate = Book::gate();
        let mut ledger = self.load()?;
        let before = ledger.clone();
        let answer = change(&mut ledger)?;
        if ledger != before {
            let store = self.store.as_ref().ok_or(ERR_LEDGER)?;
            let text = ledger.write().ok_or(ERR_LEDGER)?;
            store.write_text_atomic(FILE, &text).map_err(|_| ERR_LEDGER)?;
        }
        Ok(answer)
    }
}
