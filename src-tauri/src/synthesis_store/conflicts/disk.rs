//! CFR-FR-QECI: read and write one piece of a thing on the disk. Each other part of
//! the file stays as it is.

use std::path::PathBuf;

use git2::{Oid, Repository};
use serde_json::{json, Value};

use super::ledger::Conflict;
use super::pieces::{Piece, PieceKind, Place};
use super::task::{folder_of, FOLDER_KEY, TEXT_KEY};
use super::tree::{rule_of, Join, UnitKind};
use super::{hld, plan, table, text};
use crate::fs::RootFs;
use crate::tasks::{self, RECORD_FILE};

/// CFR-FR-UMFR: the file would not be valid with the value.
pub const ERR_INVALID: &str = "conflict_result_invalid";
/// The value cannot be written.
pub const ERR_WRITE: &str = "conflict_write_failed";

/// The hidden worktree and its repository.
pub struct Disk<'a> {
    pub repo: &'a Repository,
    /// The root of the hidden worktree.
    pub root: RootFs,
}

/// Whether two values are one. A file is its content, and a whole task is that of its
/// folder and its files.
pub fn same(a: Option<&Value>, b: Option<&Value>) -> bool {
    let content = |value: Option<&Value>| match value? {
        Value::Object(entries) if entries.contains_key("dir") => {
            Some(json!([entries.get("dir"), entries.get("files")]))
        }
        // What stood above an item is no part of the item.
        Value::Object(entries) if entries.contains_key(plan::ABOVE) => {
            let mut entries = entries.clone();
            entries.remove(plan::ABOVE);
            Some(Value::Object(entries))
        }
        value => value.get("blob").cloned(),
    };
    match (content(a), content(b)) {
        (Some(a), Some(b)) => a == b,
        (Some(a), None) => Some(&a) == b,
        (None, Some(b)) => a == Some(&b),
        _ => a == b,
    }
}

impl Disk<'_> {
    /// The root of the project that holds the thing.
    fn project(&self, conflict: &Conflict) -> RootFs {
        let path = &conflict.unit.path;
        let offset = path.find(".synthesis/").map_or("", |at| &path[..at]);
        self.root.rerooted(self.root.path().join(offset))
    }

    fn text(&self, path: impl AsRef<std::path::Path>) -> Option<String> {
        self.root.read_text(self.root.join(path)).ok()
    }

    pub fn blob(&self, value: &Value) -> Option<Vec<u8>> {
        let id = Oid::from_str(value.get("blob").unwrap_or(value).as_str()?).ok()?;
        Some(self.repo.find_blob(id).ok()?.content().to_vec())
    }

    /// Whether the author deleted the task of a conflict about a part of it.
    pub fn is_gone(&self, conflict: &Conflict) -> bool {
        let is_part =
            conflict.unit.kind == UnitKind::Task && conflict.piece.kind != PieceKind::Presence;
        is_part && self.task_dir(conflict).is_none()
    }

    /// The folder of a task now. It can have moved since the conflict was found.
    fn task_dir(&self, conflict: &Conflict) -> Option<PathBuf> {
        tasks::task_dir(&self.project(conflict), conflict.unit.id.as_deref()?).ok()
    }

    fn task_text_path(&self, conflict: &Conflict) -> Option<PathBuf> {
        let dir = self.task_dir(conflict)?;
        let record = self.root.read_text(dir.join(RECORD_FILE)).ok()?;
        let files = dir.join("files");
        if let Some(prompt) = table::get(&record, &["promptPath".into()]) {
            return Some(files.join(prompt.as_str()?));
        }
        let entries = self.root.list_dir(&files).ok()?;
        let text = entries.into_iter().find(|entry| entry.name.ends_with(".md"))?;
        Some(files.join(text.name))
    }

    /// The value of the piece now, and the piece where it stands now.
    pub fn now(&self, conflict: &Conflict) -> (Piece, Option<Value>) {
        let piece = conflict.decision.as_ref().map_or(&conflict.piece, |d| &d.piece);
        self.look(conflict, piece)
    }

    fn look(&self, conflict: &Conflict, piece: &Piece) -> (Piece, Option<Value>) {
        let mut piece = piece.clone();
        let value = if conflict.unit.kind == UnitKind::Task {
            self.task_now(conflict, &mut piece)
        } else {
            let path = &conflict.unit.path;
            match (piece.kind, rule_of(path).1) {
                (PieceKind::File | PieceKind::Presence, _) if piece.key.is_empty() => {
                    self.file_now(path.into())
                }
                (_, Join::Plan) => self.text(path).and_then(|text| plan::get(&text, &piece.key)),
                (_, Join::Hld) => self.text(path).and_then(|text| hld::get(&text, &piece.key)),
                _ => self.text(path).and_then(|text| table::get(&text, &piece.key)),
            }
        };
        (piece, value)
    }

    fn file_now(&self, path: PathBuf) -> Option<Value> {
        let bytes = self.root.read_bytes(self.root.join(path)).ok()?;
        let id = Oid::hash_object(git2::ObjectType::Blob, &bytes).ok()?;
        let mut value = json!({ "blob": id.to_string(), "size": bytes.len() });
        if let Ok(text) = String::from_utf8(bytes) {
            value["text"] = Value::from(text);
        }
        Some(value)
    }

    fn task_now(&self, conflict: &Conflict, piece: &mut Piece) -> Option<Value> {
        let dir = self.task_dir(conflict)?;
        let key = piece.key.first().map(String::as_str);
        match (piece.kind, key) {
            (PieceKind::Presence, None) => {
                let id = conflict.unit.id.as_deref()?;
                let like =
                    super::task::Side { dir: conflict.unit.path.clone(), ..Default::default() };
                let side = super::arrive::held_side(self, Some(&like), id).ok()??;
                Some(super::task::task_value(self.repo, id, &side))
            }
            (PieceKind::Place, Some(FOLDER_KEY)) => {
                Some(Value::from(folder_of(&dir.to_string_lossy().replace('\\', "/"))))
            }
            (PieceKind::Text | PieceKind::Edits, Some(TEXT_KEY)) => {
                let now = self.root.read_text(self.task_text_path(conflict)?).ok()?;
                let Some(Place { text: then, span }) = &piece.passage else {
                    return Some(Value::from(now));
                };
                let span = text::find(then, *span, &now);
                let value = text::slice(&now, span);
                piece.passage = Some(Place { text: now, span });
                Some(Value::from(value))
            }
            (PieceKind::Image | PieceKind::File, Some(rel)) => {
                self.file_now(dir.strip_prefix(self.root.path()).ok()?.join(rel))
            }
            _ => table::get(&self.root.read_text(dir.join(RECORD_FILE)).ok()?, &piece.key),
        }
    }

    /// CFR-FR-QECI: write a value in the place of the piece, which [`Disk::now`]
    /// gave. Answers the piece where the value stands after it.
    pub fn write(
        &self,
        conflict: &Conflict,
        piece: &Piece,
        value: Option<&Value>,
    ) -> Result<Piece, String> {
        if conflict.unit.kind == UnitKind::Task {
            return self.write_task(conflict, piece, value);
        }
        let path = self.root.join(&conflict.unit.path);
        if piece.key.is_empty() {
            self.write_file(path, value)?;
            return Ok(piece.clone());
        }
        let now = self.root.read_text(&path).map_err(|_| ERR_WRITE)?;
        let text = match (rule_of(&conflict.unit.path).1, piece.kind, value) {
            (Join::Plan, PieceKind::Links, Some(link)) => plan::put_link(&now, &piece.key, link),
            (Join::Plan, PieceKind::Presence, None) => {
                plan::take_out(&now, &piece.key, conflict.waiting.value.as_ref())
            }
            (Join::Plan, _, value) => plan::put(&now, &piece.key, value.cloned()),
            (Join::Hld, _, value) => hld::put(&now, &piece.key, value),
            _ => table::put(&now, &piece.key, value),
        };
        self.put(path, &text.ok_or(ERR_INVALID)?)?;
        Ok(piece.clone())
    }

    fn put(&self, path: PathBuf, text: &str) -> Result<(), String> {
        self.root.write_text_atomic(path, text).map_err(|_| ERR_WRITE.to_string())
    }

    /// Put a file from the repository, or remove it.
    fn write_file(&self, path: PathBuf, value: Option<&Value>) -> Result<(), String> {
        let done = match value {
            Some(value) => {
                let bytes = self.blob(value).ok_or(ERR_WRITE)?;
                self.root.write_bytes_atomic(path, &bytes)
            }
            None => self.root.access().delete_path(path, false),
        };
        done.map_err(|_| ERR_WRITE.to_string())
    }

    fn write_task(
        &self,
        conflict: &Conflict,
        piece: &Piece,
        value: Option<&Value>,
    ) -> Result<Piece, String> {
        let id = conflict.unit.id.as_deref().ok_or(ERR_WRITE)?;
        let project = self.project(conflict);
        let word = || value.and_then(Value::as_str).ok_or(ERR_WRITE);
        let key = piece.key.first().map(String::as_str);
        match (piece.kind, key) {
            (PieceKind::Presence, None) => match value {
                None => {
                    let dir = self.task_dir(conflict).ok_or(ERR_WRITE)?;
                    self.root.access().delete_path(dir, true).map_err(|_| ERR_WRITE)?;
                }
                Some(task) => {
                    let dir =
                        self.root.join(task.get("dir").and_then(Value::as_str).ok_or(ERR_WRITE)?);
                    let files = task.get("files").and_then(Value::as_object).ok_or(ERR_WRITE)?;
                    // The record comes last, so a part of a task is never a task.
                    let (record, others): (Vec<_>, Vec<_>) =
                        files.iter().partition(|(rel, _)| *rel == RECORD_FILE);
                    for (rel, content) in others.into_iter().chain(record) {
                        self.write_file(dir.join(rel), Some(content))?;
                    }
                }
            },
            (PieceKind::Place, Some(FOLDER_KEY)) => {
                let folder = word()?;
                let place = project.join(".synthesis/drafts").join(folder);
                if !project.is_dir(&place) {
                    project.access().create_dir(place).map_err(|_| ERR_WRITE)?;
                }
                tasks::move_task_to_folder_impl(&project, id, folder)?;
            }
            (PieceKind::Value, Some("name")) => {
                tasks::rename_task_impl(&project, id, word()?)?;
            }
            (PieceKind::Text | PieceKind::Edits, Some(TEXT_KEY)) => {
                let path = self.task_text_path(conflict).ok_or(ERR_WRITE)?;
                let Some(Place { text: now, span }) = &piece.passage else {
                    self.put(path, word()?)?;
                    return Ok(piece.clone());
                };
                let next = text::replace(now, *span, word()?);
                self.put(path, &next)?;
                let lines = |text: &str| text.split_inclusive('\n').count();
                let len = (lines(&next) + span.len).saturating_sub(lines(now));
                let place = Place { text: next, span: text::Span { start: span.start, len } };
                return Ok(Piece { passage: Some(place), ..piece.clone() });
            }
            (PieceKind::Image | PieceKind::File, Some(rel)) => {
                self.write_file(self.task_dir(conflict).ok_or(ERR_WRITE)?.join(rel), value)?;
            }
            _ => {
                let path = self.task_dir(conflict).ok_or(ERR_WRITE)?.join(RECORD_FILE);
                let now = self.root.read_text(&path).map_err(|_| ERR_WRITE)?;
                self.put(path, &table::put(&now, &piece.key, value).ok_or(ERR_INVALID)?)?;
            }
        }
        Ok(piece.clone())
    }
}
