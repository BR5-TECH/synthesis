//! The code of a project: its refs, and one pack with the objects that the other
//! side does not have (PMV-FR-NGVA, PMV-FR-HZLH, PMV-FR-MUGP).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use git2::{BranchType, ObjectType, Oid, Repository};
use serde::{Deserialize, Serialize};

use super::{Diverged, MoveError, ERR_DIVERGED, ERR_FAILED};
use crate::fs::{FsAccess, OpenMode};
use crate::synthesis_store::BRANCH as STORE_BRANCH;

/// One repository of the project as the source has it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Code {
    /// The path of a submodule in its parent, and empty for the project itself.
    pub path: String,
    /// The branches, the tags, and the private refs, with the object of each.
    pub refs: BTreeMap<String, String>,
    /// The branch that is checked out, or the commit where there is none.
    pub head: String,
    /// Each remote with no credential.
    pub remotes: BTreeMap<String, String>,
    /// The upstream of each branch: the remote and the ref.
    pub upstreams: BTreeMap<String, (String, String)>,
    pub name: Option<String>,
    pub email: Option<String>,
    /// A first commit, which names the repository where it has no `origin`.
    pub root: String,
    pub lfs: bool,
}

const TAKEN: [&str; 3] = ["refs/heads/", "refs/tags/", "refs/synthesis/"];

fn refs_of(repo: &Repository) -> Result<BTreeMap<String, String>, MoveError> {
    let mut refs = BTreeMap::new();
    for reference in repo.references()? {
        let reference = reference?;
        let (Ok(name), Some(oid)) = (reference.name(), reference.target()) else { continue };
        if TAKEN.iter().any(|prefix| name.starts_with(prefix)) {
            refs.insert(name.to_string(), oid.to_string());
        }
    }
    Ok(refs)
}

/// What the author checked out: a branch, or a commit.
fn head_of(repo: &Repository) -> Result<String, MoveError> {
    let head = repo.head()?;
    let name = head.name().unwrap_or_default().to_string();
    Ok(match head.is_branch() {
        true => name,
        false => head.peel_to_commit()?.id().to_string(),
    })
}

fn root_of(repo: &Repository) -> Result<String, MoveError> {
    let mut walk = repo.revwalk()?;
    walk.push_head()?;
    walk.simplify_first_parent()?;
    let last = walk.filter_map(Result::ok).last();
    Ok(last.map(|oid| oid.to_string()).unwrap_or_default())
}

/// Read the repository of `worktree`. `active` is the worktree whose branch the
/// destination checks out.
pub fn describe(repo: &Repository, active: &Repository, path: &str) -> Result<Code, MoveError> {
    let mut remotes = BTreeMap::new();
    for name in repo.remotes()?.iter().filter_map(|name| name.ok().flatten()) {
        let remote = repo.find_remote(name)?;
        if let Ok(url) = remote.url() {
            remotes.insert(name.to_string(), without_credential(url));
        }
    }
    let config = repo.config()?.snapshot()?;
    let mut upstreams = BTreeMap::new();
    for branch in repo.branches(Some(BranchType::Local))? {
        let (branch, _) = branch?;
        let Ok(Some(name)) = branch.name() else { continue };
        let of = |field: &str| config.get_string(&format!("branch.{name}.{field}")).ok();
        if let (Some(remote), Some(merge)) = (of("remote"), of("merge")) {
            // A remote can be a URL with no name.
            upstreams.insert(name.to_string(), (without_credential(&remote), merge));
        }
    }
    Ok(Code {
        path: path.to_string(),
        refs: refs_of(repo)?,
        head: head_of(active)?,
        remotes,
        upstreams,
        name: config.get_string("user.name").ok(),
        email: config.get_string("user.email").ok(),
        root: root_of(repo)?,
        lfs: uses_lfs(active),
    })
}

/// Whether a file of the project is in Git LFS. Git LFS makes its folder with the first
/// file, also of another branch.
pub fn uses_lfs(repo: &Repository) -> bool {
    let has_filter = |entry: &git2::IndexEntry| {
        (entry.path == b".gitattributes" || entry.path.ends_with(b"/.gitattributes"))
            && repo
                .find_blob(entry.id)
                .is_ok_and(|blob| String::from_utf8_lossy(blob.content()).contains("filter=lfs"))
    };
    crate::fs::probe_exists(&repo.commondir().join("lfs"))
        || repo.index().is_ok_and(|index| index.iter().any(|entry| has_filter(&entry)))
}

fn without_credential(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return url.to_string() };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let Some((user, address)) = host.rsplit_once('@') else { return url.to_string() };
    // The user of an SSH address is no credential.
    let user = match scheme.to_ascii_lowercase().starts_with("http") {
        true => None,
        false => user.split(':').next(),
    };
    let user = user.map(|user| format!("{user}@")).unwrap_or_default();
    let path = if rest.contains('/') { format!("/{path}") } else { String::new() };
    format!("{scheme}://{user}{address}{path}")
}

/// Whether a text of the other side is a plain path below the project.
fn is_below(path: &str) -> bool {
    let is_plain = |part: &str| {
        !matches!(part, "" | "." | "..")
            && !part.eq_ignore_ascii_case(".git")
            && !part.contains(['\\', '\0'])
    };
    path.split('/').all(is_plain)
}

impl Code {
    /// The other side is another computer, so no name of it leaves the project
    /// (PMV-FR-CWJQ).
    fn is_safe(&self) -> bool {
        let is_ref = |name: &str| {
            TAKEN.iter().any(|prefix| name.starts_with(prefix))
                && git2::Reference::is_valid_name(name)
        };
        self.refs.keys().all(|name| is_ref(name))
            && (is_ref(&self.head) || Oid::from_str(&self.head).is_ok())
    }
}

/// The same for the project and its submodules, and the content root.
pub fn are_safe(all: &[Code], offset: &str) -> bool {
    let [project, submodules @ ..] = all else { return false };
    project.path.is_empty()
        && submodules.iter().all(|code| is_below(&code.path))
        && all.iter().all(Code::is_safe)
        && (offset.is_empty() || is_below(offset))
}

/// The folder of a submodule. A link on the way does not lead out of the project.
pub fn folder_of(project: &Repository, path: &str) -> Result<PathBuf, MoveError> {
    let root = project.workdir().ok_or_else(MoveError::damaged)?;
    let root = crate::changes::canonicalize_lenient(root);
    let folder = crate::changes::canonicalize_lenient(&root.join(path));
    match is_below(path) && folder.starts_with(&root) && folder != root {
        true => Ok(folder),
        false => Err(MoveError::damaged()),
    }
}

/// Each object from which the destination already has the whole history.
pub fn haves(repo: &Repository) -> Result<Vec<String>, MoveError> {
    let mut tips = HashSet::new();
    for reference in repo.references()? {
        if let Some(oid) = reference?.target() {
            tips.insert(oid.to_string());
        }
    }
    let mut tips: Vec<String> = tips.into_iter().collect();
    tips.sort();
    Ok(tips)
}

/// How many commits of the checked out branch the other side does not have.
pub fn count_new(repo: &Repository, active: &Path, haves: &[String]) -> Result<usize, MoveError> {
    let mut walk = repo.revwalk()?;
    walk.push(Repository::open(active)?.head()?.peel_to_commit()?.id())?;
    for have in haves {
        let known = Oid::from_str(have).ok().and_then(|oid| repo.find_object(oid, None).ok());
        if let Some(commit) = known.and_then(|object| object.peel_to_commit().ok()) {
            walk.hide(commit.id())?;
        }
    }
    Ok(walk.count())
}

/// PMV-FR-HZLH: write a pack with the objects of `code` that the other side does
/// not have. Gives whether there is one.
pub fn pack(
    repo: &Repository,
    code: &Code,
    haves: &[String],
    fs: &FsAccess,
    into: &Path,
) -> Result<bool, MoveError> {
    let mut walk = repo.revwalk()?;
    let mut others = Vec::new();
    let mut tips: Vec<&str> = code.refs.values().map(String::as_str).collect();
    if !code.head.starts_with("refs/") {
        tips.push(&code.head);
    }
    for tip in tips {
        let oid = Oid::from_str(tip)?;
        let object = repo.find_object(oid, None)?;
        // The object of a tag, and a ref that names no commit.
        if object.kind() != Some(ObjectType::Commit) && !haves.iter().any(|have| have == tip) {
            others.push(oid);
        }
        if let Ok(commit) = object.peel_to_commit() {
            walk.push(commit.id())?;
        }
    }
    for have in haves {
        // The other side can have work that this one never saw.
        let known = Oid::from_str(have).ok().and_then(|oid| repo.find_object(oid, None).ok());
        if let Some(commit) = known.and_then(|object| object.peel_to_commit().ok()) {
            walk.hide(commit.id())?;
        }
    }
    let mut builder = repo.packbuilder()?;
    builder.set_threads(0);
    builder.insert_walk(&mut walk)?;
    for oid in others {
        match repo.find_object(oid, None)?.kind() {
            Some(ObjectType::Tag) => builder.insert_object(oid, None)?,
            _ => builder.insert_recursive(oid, None)?,
        }
    }
    if builder.object_count() == 0 {
        return Ok(false);
    }
    // A pack that an end of the program broke off has another name.
    let name = into.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let begun = into.with_file_name(format!("{name}.new"));
    let mut file = fs.open_file(&begun, OpenMode::Truncate)?;
    let mut written = Ok(());
    let done = builder.foreach(|part| {
        written = file.write_all(part);
        written.is_ok()
    });
    written?;
    done?;
    file.sync()?;
    drop(file);
    fs.rename_path(&begun, &name)?;
    Ok(true)
}

/// Put the objects of a pack into the repository. No ref names them yet.
pub fn receive(repo: &Repository, fs: &FsAccess, pack: &Path) -> Result<(), MoveError> {
    use std::io::Write as _;
    let odb = repo.odb()?;
    let mut writer = odb.packwriter()?;
    let mut file = fs.open_file(pack, OpenMode::ReadOnly)?;
    let mut part = vec![0; 1024 * 1024];
    loop {
        let read = file.read(&mut part)?;
        if read == 0 {
            break;
        }
        writer.write_all(&part[..read]).map_err(|_| MoveError::damaged())?;
    }
    writer.commit().map_err(|_| MoveError::damaged())?;
    Ok(())
}

/// PMV-FR-CWJQ: each ref has its commit, and the history below it is whole.
pub fn verify(repo: &Repository, code: &Code) -> Result<(), MoveError> {
    let mut walk = repo.revwalk()?;
    for tip in code.refs.values() {
        let object = Oid::from_str(tip).and_then(|oid| repo.find_object(oid, None));
        let object = object.map_err(|_| MoveError::damaged())?;
        if let Ok(commit) = object.peel_to_commit() {
            walk.push(commit.id()).map_err(|_| MoveError::damaged())?;
        }
    }
    // A part of the history that is on a remote was here before the pack.
    let _ = walk.hide_glob("refs/remotes/*");
    match walk.all(|found| found.and_then(|oid| repo.find_commit(oid)?.tree()).is_ok()) {
        true => Ok(()),
        false => Err(MoveError::damaged()),
    }
}

/// The identity and the remotes of the source (PMV-FR-DGKE). What the
/// destination has stays.
pub fn configure(repo: &Repository, code: &Code) -> Result<(), MoveError> {
    let config = repo.config()?;
    for (key, value) in [("user.name", &code.name), ("user.email", &code.email)] {
        if let Some(value) = value {
            if config.get_string(key).is_err() {
                config.open_level(git2::ConfigLevel::Local)?.set_str(key, value)?;
            }
        }
    }
    for (name, url) in &code.remotes {
        if repo.find_remote(name).is_err() {
            repo.remote(name, url)?;
        }
    }
    let mut local = config.open_level(git2::ConfigLevel::Local)?;
    for (branch, (remote, merge)) in &code.upstreams {
        let key = |field: &str| format!("branch.{branch}.{field}");
        if local.get_string(&key("remote")).is_err() {
            local.set_str(&key("remote"), remote)?;
            local.set_str(&key("merge"), merge)?;
        }
    }
    Ok(())
}

/// Give a new clone each ref of the source and check out its branch.
pub fn settle_new(repo: &Repository, code: &Code) -> Result<(), MoveError> {
    // No branch is checked out while its ref changes.
    if let Ok(head) = repo.head().and_then(|head| head.peel_to_commit()) {
        repo.set_head_detached(head.id())?;
    }
    let made: Vec<String> = repo
        .branches(Some(BranchType::Local))?
        .filter_map(|branch| branch.ok()?.0.get().name().ok().map(str::to_string))
        .collect();
    for name in made.iter().filter(|name| !code.refs.contains_key(*name)) {
        repo.find_reference(name)?.delete()?;
    }
    for (name, oid) in &code.refs {
        repo.reference(name, Oid::from_str(oid)?, true, "move of the project")?;
    }
    match code.head.starts_with("refs/") {
        true => repo.set_head(&code.head)?,
        false => repo.set_head_detached(Oid::from_str(&code.head)?)?,
    }
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.force();
    repo.checkout_head(Some(&mut checkout))?;
    Ok(())
}

/// PMV-FR-MUGP: the branches of a clone that go forward.
pub struct Forward {
    moves: Vec<(String, Oid)>,
    new: Vec<(String, Oid)>,
}

/// Compare the refs of the source with a clone that is there. It changes nothing,
/// and names each branch with new commits on both sides (PMV-FR-CFOI).
pub fn compare(repo: &Repository, code: &Code) -> Result<(Forward, Vec<Diverged>), MoveError> {
    let mut forward = Forward { moves: Vec::new(), new: Vec::new() };
    let mut diverged = Vec::new();
    for (name, tip) in &code.refs {
        let tip = Oid::from_str(tip)?;
        // The branch of the drafts joins as after a fetch (`destination.rs`).
        if *name == format!("refs/heads/{STORE_BRANCH}") {
            continue;
        }
        let Ok(held) = repo.find_reference(name) else {
            forward.new.push((name.clone(), tip));
            continue;
        };
        // A tag or a private ref of the destination stays.
        let (Some(branch), Some(own)) = (name.strip_prefix("refs/heads/"), held.target()) else {
            continue;
        };
        if own == tip || repo.graph_descendant_of(own, tip)? {
            continue;
        }
        if repo.graph_descendant_of(tip, own)? {
            forward.moves.push((branch.to_string(), tip));
            continue;
        }
        let (source, destination) = repo.graph_ahead_behind(tip, own)?;
        diverged.push(Diverged {
            kind: "branch".to_string(),
            name: branch.to_string(),
            source: Some(source),
            destination: Some(destination),
        });
    }
    Ok((forward, diverged))
}

impl Forward {
    /// Move each branch forward, with the files of the worktree that has it. A
    /// file that differs stops the move and is not overwritten.
    pub fn apply(&self, repo: &Repository) -> Result<(), MoveError> {
        for (name, tip) in &self.new {
            repo.reference(name, *tip, false, "move of the project")?;
        }
        for (branch, tip) in &self.moves {
            if let Some(holder) = crate::streams::worktree_with(repo, branch) {
                let commit = holder.find_commit(*tip)?;
                let mut checkout = git2::build::CheckoutBuilder::new();
                checkout.safe();
                holder.checkout_tree(commit.as_object(), Some(&mut checkout))?;
            }
            repo.reference(&format!("refs/heads/{branch}"), *tip, true, "move of the project")?;
        }
        Ok(())
    }
}

pub fn diverged(what: Vec<Diverged>) -> MoveError {
    let message = "Both copies of the project changed. Move this one to a new folder, or join the copies with Git first.";
    MoveError { diverged: what.into(), ..MoveError::new(ERR_DIVERGED, message) }
}

/// The initialized submodules at each depth, with their path in the project.
pub fn submodules(repo: &Repository) -> Vec<(String, Repository)> {
    let mut found = Vec::new();
    let mut waiting = vec![(String::new(), Repository::open(repo.path()).ok())];
    while let Some((prefix, parent)) = waiting.pop() {
        let Some(parent) = parent else { continue };
        for submodule in parent.submodules().unwrap_or_default() {
            let Ok(own) = submodule.open() else { continue };
            if own.head().is_err() {
                continue;
            }
            let path = submodule.path().to_string_lossy().replace('\\', "/");
            let path = if prefix.is_empty() { path } else { format!("{prefix}/{path}") };
            waiting.push((path.clone(), Repository::open(own.path()).ok()));
            found.push((path, own));
        }
    }
    // A parent stands before what is in it.
    found.sort_by(|(one, _), (other, _)| one.cmp(other));
    found
}

/// The parent of the submodule at `path`, and the path in it. The parent is the
/// project or another submodule.
fn parent_of(root: &Path, path: &str) -> Option<(Repository, String)> {
    let parts: Vec<&str> = path.split('/').collect();
    (0..parts.len()).rev().find_map(|cut| {
        let (above, below) = (parts[..cut].join("/"), parts[cut..].join("/"));
        let parent = Repository::open(root.join(&above)).ok()?;
        let is_parent = parent.find_submodule(&below).is_ok();
        is_parent.then_some((parent, below))
    })
}

/// PMV-FR-MUGP: give each submodule the commit that its parent names now. No branch
/// of a submodule changes here.
pub fn follow_parents(project: &Repository) -> Result<(), MoveError> {
    let root = project.workdir().map(PathBuf::from).unwrap_or_default();
    // A parent stands before what is in it.
    for (path, own) in submodules(project) {
        let Some((parent, below)) = parent_of(&root, &path) else { continue };
        let tree = parent.head()?.peel_to_tree()?;
        let Ok(named) = tree.get_path(Path::new(&below)).map(|entry| entry.id()) else { continue };
        let Ok(commit) = own.find_commit(named) else { continue };
        let head = own.head()?;
        if head.target() == Some(named) {
            continue;
        }
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout.safe();
        own.checkout_tree(commit.as_object(), Some(&mut checkout))?;
        own.set_head_detached(named)?;
    }
    Ok(())
}

/// The repository of a submodule on the destination, which is made where it is
/// not there.
pub fn open_submodule(project: &Repository, path: &str) -> Result<(Repository, bool), MoveError> {
    let folder = folder_of(project, path)?;
    let root = project.workdir().map(PathBuf::from).unwrap_or_default();
    if let Ok(own) = Repository::open(folder) {
        return Ok((own, false));
    }
    let missing = || MoveError::new(ERR_FAILED, "A submodule of the project cannot be made.");
    let (parent, below) = parent_of(&root, path).ok_or_else(missing)?;
    let mut submodule = parent.find_submodule(&below)?;
    submodule.init(false)?;
    Ok((submodule.repo_init(true)?, true))
}

#[cfg(test)]
mod tests;
