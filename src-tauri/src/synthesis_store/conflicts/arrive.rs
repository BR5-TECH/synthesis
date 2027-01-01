//! From the result of a join to the records of the conflicts: who wrote each
//! version, and when (CFR-FR-TDYW), and what the edits that are not shared take from
//! the remote (CFR-FR-GNVQ).

use git2::{Oid, Repository, Tree};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::disk::{same, Disk};
use super::ledger::{Conflict, Decided, Ledger, Notice, Use, Version};
use super::pieces::{Piece, PieceKind};
use super::tree::{rule_of, text_of, Found, Join, Side, Unit, UnitKind};
use super::{plan, table, task};
use crate::notes::timestamps::{format_rfc3339_utc, new_note_id, now_rfc3339};

/// What a decision replaced, as one line of the message of its commit (CFR-FR-CNTL).
/// It names a place in the tree of the commit and the commit of the version that was
/// in use. It holds no name and no value.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Mark {
    pub over: String,
    pub path: String,
    pub kind: String,
    pub key: Vec<String>,
}

/// The start of such a line.
const DECIDED: &str = "Decided: ";

impl Mark {
    /// The mark of a conflict that is decided. `None` where the version in use came
    /// from no commit.
    pub fn of(conflict: &Conflict) -> Option<Mark> {
        Some(Mark {
            over: conflict.in_use.commit.clone()?,
            path: conflict.unit.path.clone(),
            kind: serde_json::to_value(conflict.piece.kind).ok()?.as_str()?.to_string(),
            key: conflict.piece.key.clone(),
        })
    }

    pub fn line(&self) -> String {
        format!("{DECIDED}{}", serde_json::to_string(self).unwrap_or_default())
    }

    fn read(line: &str) -> Option<Mark> {
        serde_json::from_str(line.strip_prefix(DECIDED)?).ok()
    }
}

/// One side of a join: its newest commit, and the common one.
#[derive(Clone, Copy)]
pub struct Line {
    pub tip: Oid,
    pub common: Option<Oid>,
}

fn email_of_this_computer(repo: &Repository) -> Option<String> {
    repo.signature().ok()?.email().ok().map(str::to_string)
}

/// Compares two versions of the branch in one piece.
pub fn piece_in(repo: &Repository, tree: &Tree<'_>, unit: &Unit, piece: &Piece) -> Option<Value> {
    let path = std::path::Path::new(&unit.path);
    if unit.kind == UnitKind::Task {
        let entry = tree.get_path(path).ok()?;
        return Some(Value::from(entry.id().to_string()));
    }
    let id = tree.get_path(path).ok()?.id();
    match (piece.key.is_empty(), rule_of(&unit.path).1) {
        (false, Join::Plan) => plan::get(&text_of(repo, id)?, &piece.key),
        (false, Join::Record) => table::get(&text_of(repo, id)?, &piece.key),
        (false, Join::Hld) => super::hld::get(&text_of(repo, id)?, &piece.key),
        _ => Some(Value::from(id.to_string())),
    }
}

/// A version with the person and the time of a commit.
pub fn version_at(repo: &Repository, id: Oid, value: Option<Value>) -> Option<Version> {
    let commit = repo.find_commit(id).ok()?;
    let author = commit.author();
    let (name, email) = (author.name().ok()?.to_string(), author.email().ok()?.to_string());
    Some(Version {
        value,
        by: name,
        you: email_of_this_computer(repo).as_deref() == Some(email.as_str()),
        at: format_rfc3339_utc(commit.time().seconds()),
        commit: Some(id.to_string()),
    })
}

/// CFR-FR-TDYW: the newest commit of a side that changed the piece, or its unit.
pub fn version(
    repo: &Repository,
    line: Line,
    unit: &Unit,
    piece: &Piece,
    value: Option<Value>,
) -> Version {
    let changed = || -> Result<Option<Oid>, git2::Error> {
        let mut walk = repo.revwalk()?;
        walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::TIME)?;
        walk.push(line.tip)?;
        if let Some(common) = line.common {
            walk.hide(common)?;
        }
        for id in walk {
            let id = id?;
            let commit = repo.find_commit(id)?;
            // A join wrote no value of its own.
            if commit.parent_count() > 1 {
                continue;
            }
            let now = piece_in(repo, &commit.tree()?, unit, piece);
            let was = match commit.parent(0) {
                Ok(parent) => piece_in(repo, &parent.tree()?, unit, piece),
                Err(_) => None,
            };
            if now != was {
                return Ok(Some(id));
            }
        }
        Ok(None)
    };
    let id = changed().ok().flatten().unwrap_or(line.tip);
    version_at(repo, id, value.clone()).unwrap_or_else(|| Version {
        value,
        at: now_rfc3339(),
        ..Version::default()
    })
}

/// The records of the conflicts of a join.
pub fn records(repo: &Repository, here: Line, there: Line, found: Vec<Found>) -> Vec<Conflict> {
    let of = |found: Found| {
        let Found { unit, clash, kept_here } = found;
        let mine = version(repo, here, &unit, &clash.piece, clash.here);
        let theirs = version(repo, there, &unit, &clash.piece, clash.there);
        let (in_use, waiting) = if kept_here { (mine, theirs) } else { (theirs, mine) };
        Conflict {
            id: new_note_id(),
            unit,
            piece: clash.piece,
            before: clash.before,
            in_use,
            waiting,
            shared: true,
            settling: true,
            held: false,
            suggestion: None,
            decision: None,
        }
    };
    found.into_iter().map(of).collect()
}

/// CFR-FR-GNVQ: join the version of the remote into a task that is not shared. The
/// text on the disk takes what fits, and keeps its own value where there are two.
/// `was` is the tip before the join and `now` the tree after it. It writes nothing: the
/// caller keeps the conflicts first, and then calls [`Held::write`].
pub fn into_held(
    disk: &Disk<'_>,
    id: &str,
    was: &Tree<'_>,
    now: &Tree<'_>,
    there: Line,
) -> Result<Held, String> {
    let failed = |e: git2::Error| format!("held task: {:?}", e.code());
    let repo = disk.repo;
    let (mut was, mut now) =
        (Side::of(Some(was)).map_err(failed)?, Side::of(Some(now)).map_err(failed)?);
    let (before, theirs) = (was.tasks.remove(id), now.tasks.remove(id));
    if before == theirs {
        return Ok(Held::default());
    }
    let mine = held_side(disk, before.as_ref().or(theirs.as_ref()), id)?;
    let joined =
        task::join(repo, id, before.as_ref(), theirs.as_ref(), mine.as_ref()).map_err(failed)?;
    let unit = task::unit(repo, id, mine.as_ref().or(theirs.as_ref()));
    let me =
        repo.signature().ok().and_then(|s| s.name().ok().map(str::to_string)).unwrap_or_default();
    let of = |(clash, is_built): (super::pieces::Clash, bool)| {
        // The sides stand in the other order here.
        let theirs = version(repo, there, &unit, &clash.piece, clash.here);
        let mine = Version {
            value: clash.there,
            by: me.clone(),
            you: true,
            at: now_rfc3339(),
            commit: None,
        };
        // CFR-FR-GLLW: the remote implemented the task, so its text is in use here too,
        // and all edits of this computer wait.
        let (in_use, waiting) = if is_built { (theirs, mine) } else { (mine, theirs) };
        Conflict {
            id: new_note_id(),
            unit: unit.clone(),
            piece: clash.piece,
            before: clash.before,
            in_use,
            waiting,
            shared: is_built,
            settling: true,
            held: false,
            suggestion: None,
            decision: None,
        }
    };
    let conflicts = joined.found.into_iter().map(of).collect();
    Ok(Held { conflicts, sides: mine.zip(joined.side) })
}

/// What the join of a held task needs: its conflicts, and the files to write.
#[derive(Default)]
pub struct Held {
    pub conflicts: Vec<Conflict>,
    sides: Option<(task::Side, task::Side)>,
}

impl Held {
    pub fn write(&self, disk: &Disk<'_>) -> Result<(), String> {
        self.sides.as_ref().map_or(Ok(()), |(was, now)| write_side(disk, was, now))
    }
}

/// CFR-FR-SEBT: whether a task has edits that are in no commit. The proof is no text of
/// the author.
pub fn is_held(disk: &Disk<'_>, id: &str, dir: &str) -> bool {
    let head = disk.repo.head().and_then(|head| head.peel_to_tree());
    let tip = head.and_then(|tree| Side::of(Some(&tree))).map(|mut side| side.tasks.remove(id));
    let Ok(tip) = tip else { return true };
    let like = task::Side { dir: dir.to_string(), ..Default::default() };
    let Ok(here) = held_side(disk, tip.as_ref().or(Some(&like)), id) else { return true };
    let content = |side: task::Side| {
        let is_text = |rel: &str| {
            crate::synthesis_store::shares::is_public(id, rel)
                && ![crate::tasks::proof::PROOF_PAGE_FILE, crate::tasks::proof::PROOF_RECORD_FILE]
                    .contains(&rel)
        };
        let files = side.files.into_iter().filter(|(rel, _)| is_text(rel));
        (side.dir, files.map(|(rel, file)| (rel, file.0)).collect::<Vec<_>>())
    };
    match here {
        None => false,
        Some(here) => tip.map(content) != Some(content(here)),
    }
}

/// The files of a task on the disk that the branch can hold.
pub fn held_side(
    disk: &Disk<'_>,
    like: Option<&task::Side>,
    id: &str,
) -> Result<Option<task::Side>, String> {
    let Some(like) = like else { return Ok(None) };
    let end = like.dir.find(".synthesis/").unwrap_or(0);
    let project = disk.root.rerooted(disk.root.path().join(&like.dir[..end]));
    let Ok(dir) = crate::tasks::task_dir(&project, id) else { return Ok(None) };
    let rel_dir = dir.strip_prefix(disk.root.path()).map_err(|_| "held task: outside")?;
    let rel_dir = rel_dir.to_string_lossy().replace('\\', "/");
    let mut side = task::Side { dir: rel_dir, files: Default::default() };
    let mut folders = vec![dir.clone()];
    while let Some(folder) = folders.pop() {
        for entry in disk.root.list_dir(&folder).map_err(|e| e.to_string())? {
            let path = folder.join(&entry.name);
            if disk.root.is_dir(&path) {
                folders.push(path);
                continue;
            }
            let rel = path.strip_prefix(&dir).map_err(|_| "held task: outside")?;
            let rel = rel.to_string_lossy().replace('\\', "/");
            if crate::synthesis_store::shares::is_public(id, &rel) {
                let bytes = disk.root.read_bytes(&path).map_err(|e| e.to_string())?;
                let blob =
                    disk.repo.blob(&bytes).map_err(|e| format!("held task: {:?}", e.code()))?;
                side.files.insert(rel, (blob, 0o100_644));
            }
        }
    }
    Ok(Some(side))
}

fn write_side(disk: &Disk<'_>, was: &task::Side, now: &task::Side) -> Result<(), String> {
    let text = |e: crate::fs::FsError| e.to_string();
    if was.dir != now.dir {
        let to = disk.root.join(&now.dir);
        if let Some(folder) = to.parent().filter(|folder| !disk.root.is_dir(folder)) {
            disk.root.access().create_dir(folder).map_err(text)?;
        }
        disk.root.access().move_path(disk.root.join(&was.dir), to).map_err(text)?;
    }
    let dir = disk.root.join(&now.dir);
    for (rel, file) in now.files.iter().filter(|(rel, file)| was.files.get(*rel) != Some(file)) {
        let bytes = disk.repo.find_blob(file.0).map_err(|e| e.message().to_string())?;
        disk.root.write_bytes_atomic(dir.join(rel), bytes.content()).map_err(text)?;
    }
    for rel in was.files.keys().filter(|rel| !now.files.contains_key(*rel)) {
        disk.root.access().delete_path(dir.join(rel), false).map_err(text)?;
    }
    Ok(())
}

/// Where a file that is in no commit is kept until its conflict is closed. Git
/// removes an object that nothing names. The push sends no such reference.
pub fn keep(repo: &Repository, value: Option<&Value>, on: bool) {
    // A whole task has many files.
    let files = value.and_then(|v| v.get("files")).and_then(Value::as_object);
    for id in files.into_iter().flat_map(|files| files.values()).filter_map(Value::as_str) {
        keep(repo, Some(&json!({ "blob": id })), on);
    }
    let Some(id) = value.and_then(|v| v.get("blob")).and_then(Value::as_str) else { return };
    let name = format!("refs/synthesis-kept/{id}");
    let _ = match (Oid::from_str(id), on) {
        (Ok(oid), true) => repo.reference(&name, oid, true, "a waiting version").map(|_| ()),
        _ => repo.find_reference(&name).and_then(|mut kept| kept.delete()),
    };
}

/// The conflict is closed, so nothing needs its files any more.
pub fn let_go(repo: &Repository, conflict: &Conflict) {
    [&conflict.in_use, &conflict.waiting].iter().for_each(|v| keep(repo, v.value.as_ref(), false));
}

/// CFR-FR-DZHJ: the author shares a task that has a conflict. The value of the remote
/// goes into the file, and the one of this computer waits. A task that the remote
/// deleted stays: the author shares it as it is.
pub fn give_way(disk: &Disk<'_>, conflict: &mut Conflict) -> Result<(), String> {
    let (piece, now) = disk.now(conflict);
    if conflict.piece.kind == PieceKind::Presence {
        conflict.shared = true;
        conflict.decision =
            Some(Decided { answer: Use::InUse, text: None, at: now_rfc3339(), value: now, piece });
        return Ok(());
    }
    // An earlier call wrote the file and did not come to its end. The text of the author
    // is then in the record alone.
    let is_done = same(now.as_ref(), conflict.waiting.value.as_ref());
    let mine = if is_done { conflict.in_use.value.clone() } else { now };
    keep(disk.repo, mine.as_ref(), true);
    let piece = disk.write(conflict, &piece, conflict.waiting.value.as_ref())?;
    let mine = Version { value: mine, at: now_rfc3339(), ..conflict.in_use.clone() };
    conflict.in_use = std::mem::replace(&mut conflict.waiting, mine);
    conflict.piece = piece;
    conflict.shared = true;
    Ok(())
}

/// CFR-FR-HJGR: bring each open conflict to the files as they are now. One whose
/// waiting value is in use is closed.
pub fn refresh(disk: &Disk<'_>, ledger: &mut Ledger, tip: Option<Line>) {
    let me = email_of_this_computer(disk.repo).is_some();
    ledger.conflicts.retain_mut(|conflict| {
        if !conflict.is_open() {
            return true;
        }
        // The author deleted the task, and the other version is in the branch.
        if !conflict.shared && disk.is_gone(conflict) {
            return false;
        }
        let (piece, now) = disk.now(conflict);
        if same(now.as_ref(), conflict.waiting.value.as_ref()) {
            // CFR-FR-GUGD: a value that is in no commit is not dropped. It waits.
            if !conflict.shared && conflict.piece.kind != PieceKind::Presence {
                std::mem::swap(&mut conflict.in_use, &mut conflict.waiting);
                conflict.shared = true;
                conflict.piece = piece;
                return true;
            }
            return false;
        }
        let is_link = conflict.piece.kind == PieceKind::Links;
        if !is_link && !same(now.as_ref(), conflict.in_use.value.as_ref()) {
            let from_join = tip
                .map(|line| version(disk.repo, line, &conflict.unit, &conflict.piece, now.clone()));
            conflict.in_use = from_join.unwrap_or_else(|| Version {
                value: now,
                by: conflict.waiting.by.clone(),
                you: me,
                at: now_rfc3339(),
                commit: None,
            });
        }
        conflict.piece = piece;
        true
    });
}

/// The conflicts of a join that came to its end, or that stopped. One whose value of
/// this computer is still in the file was not joined: the next join finds it again.
pub fn settle(disk: &Disk<'_>, ledger: &mut Ledger) {
    ledger.conflicts.retain_mut(|conflict| {
        if !conflict.settling {
            return true;
        }
        conflict.settling = false;
        let is_here = same(disk.now(conflict).1.as_ref(), conflict.waiting.value.as_ref());
        !(is_here && conflict.waiting.you)
    });
}

/// CFR-FR-CNTL: the notices of the commits that a join brings. Another person decided
/// over a version of this person.
pub fn notices(repo: &Repository, there: Line) -> Result<Vec<Notice>, git2::Error> {
    let me = email_of_this_computer(repo);
    let wrote =
        |commit: &git2::Commit<'_>| me.is_some() && commit.author().email().ok() == me.as_deref();
    let mut walk = repo.revwalk()?;
    walk.push(there.tip)?;
    if let Some(common) = there.common {
        walk.hide(common)?;
    }
    let mut all = Vec::new();
    for id in walk {
        let commit = repo.find_commit(id?)?;
        if wrote(&commit) || commit.parent_count() != 1 {
            continue;
        }
        let message = commit.message().unwrap_or_default().to_string();
        for mark in message.lines().filter_map(Mark::read) {
            let over = Oid::from_str(&mark.over).and_then(|id| repo.find_commit(id));
            let Ok(kind) = serde_json::from_value(Value::from(mark.kind)) else { continue };
            if !over.is_ok_and(|over| wrote(&over)) {
                continue;
            }
            let piece = Piece { kind, key: mark.key, passage: None };
            let (was, now) = (commit.parent(0)?.tree()?, commit.tree()?);
            let unit = super::tree::unit_at(repo, &now, &mark.path)
                .or_else(|| super::tree::unit_at(repo, &was, &mark.path));
            let Some(unit) = unit else { continue };
            let by = commit.author().name().unwrap_or_default().to_string();
            all.push(Notice {
                id: new_note_id(),
                was: Version {
                    value: shown_in(repo, &was, &unit, &piece),
                    you: true,
                    ..Version::default()
                },
                now: Version {
                    value: shown_in(repo, &now, &unit, &piece),
                    by,
                    at: format_rfc3339_utc(commit.time().seconds()),
                    ..Version::default()
                },
                unit,
                piece,
            });
        }
    }
    Ok(all)
}

/// The value of a piece for a notice. A text and an image are only named: the author
/// opens them.
fn shown_in(repo: &Repository, tree: &Tree<'_>, unit: &Unit, piece: &Piece) -> Option<Value> {
    if unit.kind != UnitKind::Task {
        return piece_in(repo, tree, unit, piece);
    }
    let side = Side::of(Some(tree)).ok()?.tasks.remove(unit.id.as_deref()?)?;
    match piece.kind {
        PieceKind::Place => Some(Value::from(task::folder_of(&side.dir))),
        PieceKind::Value => {
            table::get(&text_of(repo, side.files.get(crate::tasks::RECORD_FILE)?.0)?, &piece.key)
        }
        _ => Some(json!({ "dir": side.dir })),
    }
}
