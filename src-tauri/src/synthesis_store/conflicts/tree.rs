//! CFR-FR-KNCM: the join of two versions of the branch, unit by unit. It reads three
//! trees and writes one, and it touches no file of the disk and no index.

use std::collections::{BTreeMap, BTreeSet};

use git2::{Oid, Repository, Tree};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::pieces::{outcome, Clash, Joined, Outcome, Piece, PieceKind};
use super::{hld, plan, table, task};
use crate::synthesis_store::shares::{place, Place};

/// What a unit is, in the words of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitKind {
    Plan,
    Task,
    Setting,
    Agent,
    Note,
    FileType,
    Hld,
    Other,
}

/// One thing of the branch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unit {
    pub kind: UnitKind,
    /// The id of a task, a note, or an agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The name for a person. Empty where the thing has none.
    pub name: String,
    /// The file, or the folder of a task, from the root of the repository.
    pub path: String,
}

/// A piece with two values, in its unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub unit: Unit,
    pub clash: Clash,
    /// The joined tree holds the value of this computer, and the one of the remote
    /// waits (CFR-FR-GLLW).
    pub kept_here: bool,
}

/// The result of a join.
#[derive(Debug)]
pub struct TreeJoin {
    pub tree: Oid,
    pub found: Vec<Found>,
    /// Changes that fitted, of both sides.
    pub fitted: usize,
}

/// How the file of a unit joins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    Plan,
    /// A TOML record, by its keys.
    Record,
    /// CFR-FR-RHDC: the HLD store, by its records.
    Hld,
    /// The files of a task, by the rules of `task.rs`.
    Task,
    /// A file that the application writes for itself. The remote has the same one,
    /// or a newer one.
    Ours,
    /// CFR-FR-LTQC: the whole file is one piece.
    Whole,
}

/// CFR-FR-APGI: the join of each path that a commit of the branch can hold. The
/// paths stand below the `.synthesis/` folder of a project. A path with `/` at its
/// end names each file in that folder.
pub const JOINS: &[(&str, UnitKind, Join)] = &[
    (crate::delivery::plan_file::PLAN_FILE_NAME, UnitKind::Plan, Join::Plan),
    ("project.toml", UnitKind::Setting, Join::Record),
    ("library.toml", UnitKind::FileType, Join::Record),
    ("notes/", UnitKind::Note, Join::Record),
    ("agents/", UnitKind::Agent, Join::Record),
    ("hld/", UnitKind::Hld, Join::Hld),
    ("drafts/.gitignore", UnitKind::Other, Join::Ours),
    ("drafts/.gitattributes", UnitKind::Other, Join::Ours),
    ("drafts/", UnitKind::Task, Join::Task),
];

/// The rule of a path from the root of the repository.
pub fn rule_of(path: &str) -> (UnitKind, Join) {
    const FOLDER: &str = ".synthesis/";
    let inside = match path.rfind(&format!("/{FOLDER}")) {
        Some(at) => &path[at + 1 + FOLDER.len()..],
        None => path.strip_prefix(FOLDER).unwrap_or(""),
    };
    JOINS
        .iter()
        .find(|(name, _, _)| match name.strip_suffix('/') {
            Some(_) => inside.starts_with(name),
            None => inside == *name,
        })
        .map(|(_, kind, join)| (*kind, *join))
        // A stray file below the root of the tasks is no task.
        .filter(|(_, join)| *join != Join::Task || matches!(place(path), Place::Task { .. }))
        .unwrap_or((UnitKind::Other, Join::Whole))
}

/// The content of a file and its mode.
pub type File = (Oid, i32);

/// The files of one version of the branch.
#[derive(Default)]
pub struct Side {
    /// The files that are no part of a task, by path.
    pub files: BTreeMap<String, File>,
    /// The tasks by id.
    pub tasks: BTreeMap<String, task::Side>,
}

impl Side {
    pub fn of(tree: Option<&Tree<'_>>) -> Result<Side, git2::Error> {
        let mut side = Side::default();
        let Some(tree) = tree else { return Ok(side) };
        let mut is_safe = true;
        tree.walk(git2::TreeWalkMode::PreOrder, |folder, entry| {
            if entry.kind() == Some(git2::ObjectType::Blob) {
                let Ok(name) = entry.name() else {
                    return git2::TreeWalkResult::Ok;
                };
                let path = format!("{folder}{name}");
                // No path of the branch leads out of its folder.
                let is_out = |part: &str| ["", ".", ".."].contains(&part) || part.contains('\\');
                is_safe &= !path.split('/').any(is_out);
                side.add(path, (entry.id(), entry.filemode()));
            }
            git2::TreeWalkResult::Ok
        })?;
        if !is_safe {
            return Err(git2::Error::from_str("a path leaves its folder"));
        }
        Ok(side)
    }

    fn add(&mut self, path: String, file: File) {
        match place(&path) {
            Place::Task { id, dir, rel } => {
                let task = self.tasks.entry(id.to_string()).or_default();
                task.dir = dir.to_string();
                task.files.insert(rel.to_string(), file);
            }
            _ => {
                self.files.insert(path, file);
            }
        }
    }

    fn write(&self, repo: &Repository) -> Result<Oid, git2::Error> {
        let mut index = git2::Index::new()?;
        for (path, file) in &self.files {
            index.add(&entry(path, *file))?;
        }
        for task in self.tasks.values() {
            for (rel, file) in &task.files {
                index.add(&entry(&format!("{}/{rel}", task.dir), *file))?;
            }
        }
        index.write_tree_to(repo)
    }
}

fn entry(path: &str, (id, mode): File) -> git2::IndexEntry {
    git2::IndexEntry {
        ctime: git2::IndexTime::new(0, 0),
        mtime: git2::IndexTime::new(0, 0),
        dev: 0,
        ino: 0,
        mode: mode as u32,
        uid: 0,
        gid: 0,
        file_size: 0,
        id,
        flags: 0,
        flags_extended: 0,
        path: path.as_bytes().to_vec(),
    }
}

/// Finds the newest version of a file that both histories hold (CFR-FR-ADDC).
pub type Older<'a> = &'a dyn Fn(&str) -> Result<Option<Oid>, git2::Error>;

/// CFR-FR-KNCM, CFR-FR-FLBQ: join two versions that come from `before`.
pub fn join_trees(
    repo: &Repository,
    before: Option<&Tree<'_>>,
    here: &Tree<'_>,
    there: &Tree<'_>,
    older: Older<'_>,
) -> Result<TreeJoin, git2::Error> {
    let (before, here, there) = (Side::of(before)?, Side::of(Some(here))?, Side::of(Some(there))?);
    let mut joined = Side::default();
    let mut all = Finds { found: Vec::new(), fitted: 0 };
    let paths: BTreeSet<&String> = here.files.keys().chain(there.files.keys()).collect();
    for path in paths {
        let (h, t) = (here.files.get(path).copied(), there.files.get(path).copied());
        let mut b = before.files.get(path).copied();
        if b.is_none() && h.is_some() && t.is_some() && h != t {
            b = older(path)?.map(|id| (id, t.map_or(0o100_644, |file| file.1)));
        }
        let result = match outcome(&b, &h, &t) {
            Outcome::Same => h,
            Outcome::Here => all.fits(h),
            Outcome::There => all.fits(t),
            Outcome::Clash => all.file(repo, path, b, h, t)?,
        };
        if let Some(file) = result {
            joined.files.insert(path.clone(), file);
        }
    }
    let ids: BTreeSet<&String> = here.tasks.keys().chain(there.tasks.keys()).collect();
    for id in ids {
        let (h, t) = (here.tasks.get(id), there.tasks.get(id));
        let old = match (before.tasks.get(id), h, t) {
            (None, Some(h), Some(t)) if h != t => older_task(h, t, older)?,
            _ => None,
        };
        let b = before.tasks.get(id).or(old.as_ref());
        let result = match outcome(&b, &h, &t) {
            Outcome::Same => h.cloned(),
            Outcome::Here => all.fits(h.cloned()),
            Outcome::There => all.fits(t.cloned()),
            Outcome::Clash => {
                let mut joined = task::join(repo, id, b, h, t)?;
                all.fitted += joined.fitted;
                let unit = task::unit(repo, id, t.or(h).or(b));
                all.found.extend(joined.found.drain(..).map(|(clash, kept_here)| Found {
                    unit: unit.clone(),
                    clash,
                    kept_here,
                }));
                joined.side
            }
        };
        if let Some(task) = result {
            joined.tasks.insert(id.clone(), task);
        }
    }
    Ok(TreeJoin { tree: joined.write(repo)?, found: all.found, fitted: all.fitted })
}

/// CFR-FR-ADDC: the version before of a task that no common commit has.
fn older_task(
    here: &task::Side,
    there: &task::Side,
    older: Older<'_>,
) -> Result<Option<task::Side>, git2::Error> {
    let mut side = task::Side { dir: here.dir.clone(), files: BTreeMap::new() };
    if here.dir != there.dir {
        return Ok(None);
    }
    for (rel, file) in &here.files {
        if let Some(id) = older(&format!("{}/{rel}", here.dir))? {
            side.files.insert(rel.clone(), (id, file.1));
        }
    }
    Ok(Some(side).filter(|side| !side.files.is_empty()))
}

struct Finds {
    found: Vec<Found>,
    fitted: usize,
}

impl Finds {
    fn fits<T>(&mut self, side: T) -> T {
        self.fitted += 1;
        side
    }

    /// A file that both sides changed.
    fn file(
        &mut self,
        repo: &Repository,
        path: &str,
        b: Option<File>,
        h: Option<File>,
        t: Option<File>,
    ) -> Result<Option<File>, git2::Error> {
        let (kind, join) = rule_of(path);
        if join == Join::Ours {
            return Ok(t.or(h));
        }
        let mut result = t;
        let mut clashes = Vec::new();
        match (h, t) {
            (Some(h), Some(t)) => {
                let texts = (
                    b.map_or(Some(String::new()), |b| text_of(repo, b.0)),
                    text_of(repo, h.0),
                    text_of(repo, t.0),
                );
                let joined = match texts {
                    (Some(b), Some(h), Some(t)) => join_texts(join, &b, &h, &t),
                    _ => None,
                };
                match joined {
                    Some(joined) => {
                        self.fitted += joined.fitted;
                        clashes = joined.clashes;
                        result = Some((repo.blob(joined.text.as_bytes())?, t.1));
                    }
                    None => clashes.push(whole(repo, PieceKind::File, &[], b, Some(h), Some(t))),
                }
            }
            // CFR-FR-HESI: one side removed what the other one changed.
            _ => clashes.push(whole(repo, PieceKind::Presence, &[], b, h, t)),
        }
        let unit = unit_of(repo, kind, path, t.or(h).or(b));
        let of = |clash| Found { unit: unit.clone(), clash, kept_here: false };
        self.found.extend(clashes.into_iter().map(of));
        Ok(result)
    }
}

/// The join of a file by its rule. `None` where the file cannot be read by it.
pub fn join_texts(join: Join, before: &str, here: &str, there: &str) -> Option<Joined> {
    match join {
        Join::Plan => plan::join(before, here, there),
        Join::Record => table::join(before, here, there),
        Join::Hld => hld::join(before, here, there),
        Join::Task | Join::Ours | Join::Whole => None,
    }
}

/// The thing at a path of a version of the branch.
pub fn unit_at(repo: &Repository, tree: &Tree<'_>, path: &str) -> Option<Unit> {
    if let Place::Task { id, dir, .. } = place(&format!("{path}/")) {
        let side = Side::of(Some(tree)).ok()?.tasks.remove(id)?;
        return Some(Unit { path: dir.to_string(), ..task::unit(repo, id, Some(&side)) });
    }
    let entry = tree.get_path(std::path::Path::new(path)).ok()?;
    Some(unit_of(repo, rule_of(path).0, path, Some((entry.id(), entry.filemode()))))
}

fn unit_of(repo: &Repository, kind: UnitKind, path: &str, file: Option<File>) -> Unit {
    let stem = path.rsplit('/').next().unwrap_or(path);
    let id = matches!(kind, UnitKind::Note | UnitKind::Agent)
        .then(|| stem.trim_end_matches(".toml").to_string());
    let word = |key: &str| -> Option<String> {
        let text = text_of(repo, file?.0)?;
        table::get(&text, &[key.to_string()])?.as_str().map(str::to_string)
    };
    let name = match kind {
        UnitKind::Agent => word("nickname"),
        UnitKind::Note => word("body").and_then(|body| body.lines().next().map(str::to_string)),
        UnitKind::Other => Some(stem.to_string()),
        _ => None,
    };
    Unit { kind, id, name: name.unwrap_or_default(), path: path.to_string() }
}

/// The most bytes of a text that a value of a whole file carries.
const TEXT_LIMIT: usize = 256 * 1024;

/// A whole file as a value: its content in the repository, its size, and its text
/// where it is a text of a usual size.
pub fn file_value(repo: &Repository, file: Option<File>) -> Option<Value> {
    let (id, _) = file?;
    let size = repo.find_blob(id).map_or(0, |blob| blob.size());
    let mut value = json!({ "blob": id.to_string(), "size": size });
    if let Some(text) = text_of(repo, id).filter(|text| text.len() <= TEXT_LIMIT) {
        value["text"] = Value::from(text);
    }
    Some(value)
}

/// A piece that is a whole file.
pub fn whole(
    repo: &Repository,
    kind: PieceKind,
    key: &[&str],
    b: Option<File>,
    h: Option<File>,
    t: Option<File>,
) -> Clash {
    Clash {
        piece: Piece::new(kind, key),
        before: file_value(repo, b),
        here: file_value(repo, h),
        there: file_value(repo, t),
    }
}

/// The text of a file, or `None` for a file that is no text.
pub fn text_of(repo: &Repository, id: Oid) -> Option<String> {
    let blob = repo.find_blob(id).ok()?;
    String::from_utf8(blob.content().to_vec()).ok().filter(|text| !text.contains('\0'))
}

#[cfg(test)]
mod tests;
