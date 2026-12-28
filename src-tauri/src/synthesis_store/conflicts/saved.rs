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
