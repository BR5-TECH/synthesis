//! PST-FR-HQXB, PST-FR-XJVD: the save of a plan that somebody else changed while it was
//! open. It joins as two computers join, and nobody loses a change.

use git2::{Oid, Repository};
use serde_json::Value;

use super::arrive::{keep, piece_in, version, Line};
use super::desk::Desk;
use super::ledger::{Conflict, Version};
use super::pieces::{Clash, Joined, Piece, PieceKind};
use super::tree::{Unit, UnitKind};
use super::{plan, tree};
use crate::notes::timestamps::{new_note_id, now_rfc3339};

/// The text to write, and how many conflicts the save made.
#[derive(Debug, PartialEq, Eq)]
pub struct Saved {
    pub text: String,
    pub conflicts: usize,
}

/// Who wrote the value that the file has now. `None` is this person: a value that is in
/// no commit is an edit of this computer.
fn written_by_another(
    repo: &Repository,
    unit: &Unit,
    clash: &Clash,
    there: &str,
) -> Option<Version> {
    let head = repo.head().ok()?.peel_to_commit().ok()?;
    let by_file = Piece::new(PieceKind::File, &[]);
    // Two links that do not fit have two keys, so the file says who drew the other one.
    let piece = if clash.piece.kind == PieceKind::Links { &by_file } else { &clash.piece };
    let committed = piece_in(repo, &head.tree().ok()?, unit, piece);
    let now = if piece.key.is_empty() {
        let id = Oid::hash_object(git2::ObjectType::Blob, there.as_bytes()).ok()?;
        Some(Value::from(id.to_string()))
    } else {
        clash.there.clone()
    };
    let line = Line { tip: head.id(), common: None };
    let of = |piece| version(repo, line, unit, piece, clash.there.clone());
    (committed == now).then(|| of(piece)).filter(|version| !version.you)
}

/// Join the text of the author with the one on the disk. `base` is the text that the
/// author started from.
pub fn join_plan(desk: &Desk, base: &str, body: &str, there: &str) -> Saved {
    let path = format!("{}{}", desk.offset, crate::delivery::plan_file::PLAN_FLOW_ID);
    let unit = Unit { kind: UnitKind::Plan, id: None, name: String::new(), path };
    let joined = plan::join(base, body, there).unwrap_or_else(|| {
        let file = |text: &str| {
            let id = desk.repo.blob(text.as_bytes()).ok()?;
            tree::file_value(&desk.repo, Some((id, 0o100_644)))
        };
        let piece = Piece::new(PieceKind::File, &[]);
        let clash = Clash { piece, before: file(base), here: file(body), there: file(there) };
        Joined { text: there.to_string(), clashes: vec![clash], fitted: 0 }
    });
    let mut text = joined.text;
    let mut found = Vec::new();
    for clash in joined.clashes {
        let author = written_by_another(&desk.repo, &unit, &clash, there);
        // Both values are of this person. The one on the screen is the newer one.
        let mine = match (&author, clash.piece.key.is_empty()) {
            (Some(_), _) => None,
            (None, true) => Some(body.to_string()),
            (None, false) if clash.piece.kind == PieceKind::Links => {
                clash.here.as_ref().and_then(|link| plan::put_link(&text, &clash.piece.key, link))
            }
            (None, false) => plan::put(&text, &clash.piece.key, clash.here.clone()),
        };
        match mine {
            Some(next) => text = next,
            None => found.push((clash, author.unwrap_or_default())),
        }
    }
    let conflicts = found.len();
    if conflicts == 0 {
        return Saved { text, conflicts };
    }
    let me = desk.repo.signature().ok().and_then(|s| s.name().ok().map(str::to_string));
    let mine = |value: Option<Value>| Version {
        value,
        by: me.clone().unwrap_or_default(),
        you: true,
        at: now_rfc3339(),
        commit: None,
    };
    let kept = desk.book.change(|ledger| {
        ledger.joined = joined.fitted;
        for (clash, theirs) in found {
            keep(&desk.repo, clash.here.as_ref(), true);
            ledger.arrive(Conflict {
                id: new_note_id(),
                unit: unit.clone(),
                piece: clash.piece,
                before: clash.before,
                in_use: Version { value: clash.there, ..theirs },
                waiting: mine(clash.here),
                shared: true,
                settling: false,
                held: false,
                suggestion: None,
                decision: None,
            });
        }
        Ok(())
    });
    match kept {
        Ok(()) => Saved { text, conflicts },
        // With no place to keep it, the text on the screen is not given up.
        Err(_) => Saved { text: body.to_string(), conflicts: 0 },
    }
}

/// DRS-FR-VWNK: the text of a task that something else than its tab changed since `base`: a
/// join, or an answer. The text of the author stays where both changed one passage, and
/// the version of another person waits then (CFR-FR-GNVQ).
pub fn join_task(desk: &Desk, id: &str, base: &str, body: &str, there: &str) -> Saved {
    let joined = super::text::join(base, there, body);
    if joined.passages.is_empty() {
        return Saved { text: joined.text, conflicts: 0 };
    }
    let head = desk.repo.head().and_then(|head| head.peel_to_commit());
    let side = head
        .as_ref()
        .ok()
        .and_then(|head| head.tree().ok())
        .and_then(|tree| tree::Side::of(Some(&tree)).ok()?.tasks.remove(id));
    let path = side.as_ref().and_then(|side| side.text_path(&desk.repo));
    let (Ok(head), Some(side), Some(path)) = (head, side, path) else {
        return Saved { text: joined.text, conflicts: 0 };
    };
    let unit = super::task::unit(&desk.repo, id, Some(&side));
    let mut found = Vec::new();
    for passage in joined.passages {
        if let Some(theirs) = wrote_passage(&desk.repo, head.id(), &path, &passage.here) {
            found.push((passage, theirs));
        }
    }
    let conflicts = found.len();
    if conflicts == 0 {
        return Saved { text: joined.text, conflicts };
    }
    let text = |text: String| Some(Value::from(text));
    let whole = Piece::new(PieceKind::Text, &[super::task::TEXT_KEY]);
    let kept = desk.book.change(|ledger| {
        for (passage, theirs) in found {
            let place = super::pieces::Place { text: joined.text.clone(), span: passage.place };
            ledger.arrive(Conflict {
                id: new_note_id(),
                unit: unit.clone(),
                piece: Piece { passage: Some(place), ..whole.clone() },
                before: text(passage.before),
                in_use: Version {
                    value: text(passage.there),
                    by: name_of_me(desk),
                    you: true,
                    at: now_rfc3339(),
                    commit: None,
                },
                waiting: Version { value: text(passage.here), ..theirs },
                shared: false,
                settling: false,
                held: false,
                suggestion: None,
                decision: None,
            });
        }
        Ok(())
    });
    Saved { text: joined.text, conflicts: kept.map_or(0, |()| conflicts) }
}

/// The other person who wrote a passage of a file. `None` is this person: the passage is in
/// no commit, or a commit of this person brought it. Where no commit says who it was, the
/// newest other person who changed the file counts, so no text goes without a question.
fn wrote_passage(repo: &Repository, tip: Oid, path: &str, passage: &str) -> Option<Version> {
    let path = std::path::Path::new(path);
    let text_in = |commit: &git2::Commit<'_>| -> Option<String> {
        tree::text_of(repo, commit.tree().ok()?.get_path(path).ok()?.id())
    };
    let count = |text: &Option<String>| match passage {
        "" => 0,
        passage => text.as_ref().map_or(0, |text| text.matches(passage).count()),
    };
    let head = text_in(&repo.find_commit(tip).ok()?);
    if !passage.is_empty() && count(&head) == 0 {
        return None;
    }
    let mut walk = repo.revwalk().ok()?;
    walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::TIME).ok()?;
    walk.push(tip).ok()?;
    let mut other = None;
    for id in walk.flatten() {
        let commit = repo.find_commit(id).ok()?;
        if commit.parent_count() > 1 {
            continue;
        }
        let (now, was) = (text_in(&commit), commit.parent(0).ok().and_then(|c| text_in(&c)));
        if now == was {
            continue;
        }
        let author = super::arrive::version_at(repo, id, None)?;
        if count(&now) > count(&was) {
            return Some(author).filter(|author| !author.you);
        }
        if !author.you && other.is_none() {
            other = Some(author);
        }
    }
    other
}

fn name_of_me(desk: &Desk) -> String {
    let name = desk.repo.signature().ok().and_then(|s| s.name().ok().map(str::to_string));
    name.unwrap_or_default()
}
