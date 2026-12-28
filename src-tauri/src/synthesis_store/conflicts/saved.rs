//! PST-FR-HQXB, PST-FR-XJVD: the save of a plan that somebody else changed while it was
//! open. It joins as two computers join, and nobody loses a change.

use git2::{Oid, Repository};
use serde_json::Value;

use super::arrive::{keep, version_of};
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

/// The newest commit of the file, where another person wrote it and the file on the
/// disk is still that version.
fn written_by_another(repo: &Repository, path: &str, there: &str) -> Option<Version> {
    let head = repo.head().ok()?.peel_to_commit().ok()?;
    let id = head.tree().ok()?.get_path(std::path::Path::new(path)).ok()?.id();
    if Oid::hash_object(git2::ObjectType::Blob, there.as_bytes()).ok()? != id {
        return None;
    }
    Some(version_of(repo, head.id(), path)).filter(|version| !version.you)
}

/// Join the text of the author with the one on the disk. `base` is the text that the
/// author started from.
pub fn join_plan(desk: &Desk, base: &str, body: &str, there: &str) -> Saved {
    let path = format!("{}{}", desk.offset, crate::delivery::plan_file::PLAN_FLOW_ID);
    let Some(theirs) = written_by_another(&desk.repo, &path, there) else {
        // Both texts are of this person. The one on the screen is the newer one.
        let text = plan::join(base, there, body).map_or(body.to_string(), |joined| joined.text);
        return Saved { text, conflicts: 0 };
    };
    let joined = plan::join(base, body, there).unwrap_or_else(|| {
        let file = |text: &str| {
            let id = desk.repo.blob(text.as_bytes()).ok()?;
            tree::file_value(&desk.repo, Some((id, 0o100_644)))
        };
        let piece = Piece::new(PieceKind::File, &[]);
        let clash = Clash { piece, before: file(base), here: file(body), there: file(there) };
        Joined { text: there.to_string(), clashes: vec![clash], fitted: 0 }
    });
    let conflicts = joined.clashes.len();
    if conflicts == 0 {
        return Saved { text: joined.text, conflicts };
    }
    let me = desk.repo.signature().ok().and_then(|s| s.name().ok().map(str::to_string));
    let mine = |value: Option<Value>| Version {
        value,
        by: me.clone().unwrap_or_default(),
        you: true,
        at: now_rfc3339(),
        commit: None,
    };
    let unit = Unit { kind: UnitKind::Plan, id: None, name: String::new(), path };
    let kept = desk.book.change(|ledger| {
        ledger.joined = joined.fitted;
        for clash in joined.clashes {
            keep(&desk.repo, clash.here.as_ref(), true);
            ledger.arrive(Conflict {
                id: new_note_id(),
                unit: unit.clone(),
                piece: clash.piece,
                before: clash.before,
                in_use: Version { value: clash.there, ..theirs.clone() },
                waiting: mine(clash.here),
                shared: true,
                suggestion: None,
                decision: None,
            });
        }
        Ok(())
    });
    match kept {
        Ok(()) => Saved { text: joined.text, conflicts },
        // With no place to keep it, the text on the screen is not given up.
        Err(_) => Saved { text: body.to_string(), conflicts: 0 },
    }
}
