//! The old copies of the moved set that the code branch still tracks.
//!
//! The migration makes no commit on an author branch (SBM-FR-CSNE), so the
//! drafts, notes and settings that a branch tracked before stay there. The
//! application does not read them. This module counts them for the status, and
//! makes a branch that removes them when the author asks for it.
//!
//! The functions over a repository touch no `HEAD`, no index and no working
//! tree. The only ref they write is the new removal branch.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use git2::{
    BranchType, Commit, ObjectType, Oid, Repository, Sort, Tree, TreeWalkMode, TreeWalkResult,
};

use super::state::SynthesisState;
use super::status::OldCopies;
use super::{repo, MOVED};
use crate::log_fields;
use crate::logging::{self, Domain};
use crate::project::OpenProject as _;
use crate::project_scope::ProjectStores as _;

/// The name of the branch that removes the old copies. A second one takes a
/// number as its suffix.
pub const REMOVAL_BRANCH: &str = "remove-old-synthesis-copies";

/// How many names are tried before the operation gives up.
const MAX_NAMES: u32 = 100;

/// The failure of a project that has no store mounted.
pub const ERR_NO_STORE: &str = "synthesis_store_not_mounted";

/// The commit that the old copies are counted on, with its short name.
struct Base<'r> {
    name: String,
    commit: Commit<'r>,
}

/// The remote-tracking ref of the default branch, else `HEAD` (SBM-FR-PVQN).
fn base_of(repo: &Repository) -> Option<Base<'_>> {
    let remote_base = || {
        let remote = crate::changes::primary_remote_name(repo)?;
        let branch = crate::changes::default_branch(repo).ok()?;
        let name = format!("{remote}/{branch}");
        let reference = repo.find_reference(&format!("refs/remotes/{name}")).ok()?;
        Some(Base { name, commit: reference.peel_to_commit().ok()? })
    };
    remote_base().or_else(|| {
        let head = repo.head().ok()?;
        let name = head.shorthand().ok().unwrap_or("HEAD").to_string();
        let commit = head.peel_to_commit().ok()?;
        Some(Base { name, commit })
    })
}

/// The `.synthesis` folder of the project inside the repository.
fn synthesis_dir(offset: &Path) -> PathBuf {
    offset.join(".synthesis")
}

/// The tree of the project's `.synthesis` folder inside `tree`.
fn synthesis_tree<'r>(repo: &'r Repository, tree: &Tree<'_>, offset: &Path) -> Option<Tree<'r>> {
    let entry = tree.get_path(&synthesis_dir(offset)).ok()?;
    repo.find_tree(entry.id()).ok()
}

/// Paths relative to the `.synthesis` folder of the project, each with the
/// object that holds its content.
type Paths = BTreeMap<String, Oid>;

/// Every path of the moved set, and the ignore file, that `tree` tracks.
fn moved_paths(repo: &Repository, tree: &Tree<'_>, offset: &Path) -> Paths {
    let mut found = Paths::new();
    let Some(folder) = synthesis_tree(repo, tree, offset) else {
        return found;
    };
    for item in MOVED.iter().copied().chain([".gitignore"]) {
        let Some(entry) = folder.get_name(item) else {
            continue;
        };
        if entry.kind() != Some(ObjectType::Tree) {
            found.insert(item.to_string(), entry.id());
            continue;
        }
        let Ok(subtree) = repo.find_tree(entry.id()) else {
            continue;
        };
        let _ = subtree.walk(TreeWalkMode::PreOrder, |dir, entry| {
            if entry.kind() != Some(ObjectType::Tree) {
                if let Ok(name) = entry.name() {
                    found.insert(format!("{item}/{dir}{name}"), entry.id());
                }
            }
            TreeWalkResult::Ok
        });
    }
    found
}

/// Whether the application writes the file itself, so that it holds no work of
/// the author.
fn is_git_file(path: &str) -> bool {
    matches!(path, ".gitignore" | "drafts/.gitignore" | "drafts/.gitattributes")
}

/// Drop from `missing` each path whose content a commit of `synthesis` held at
/// that path (SBM-FR-ROLB). `seen` is a tip whose history was read before.
///
/// The tip answers for almost every path. The rest is read from the oldest
/// commit on, because the first commits hold the copy that the migration made.
fn drop_stored(
    repo: &Repository,
    offset: &Path,
    missing: &mut Paths,
    seen: Option<Oid>,
) -> Result<(), git2::Error> {
    let Some(tip) = repo::local_tip(repo) else {
        return Ok(());
    };
    let mut drop_held_by = |oid: Oid| -> Result<bool, git2::Error> {
        if let Some(folder) = synthesis_tree(repo, &repo.find_commit(oid)?.tree()?, offset) {
            missing.retain(|path, content| {
                !folder.get_path(Path::new(path)).is_ok_and(|entry| entry.id() == *content)
            });
        }
        Ok(missing.is_empty())
    };
    if seen == Some(tip) || drop_held_by(tip)? {
        return Ok(());
    }
    let mut walk = repo.revwalk()?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::REVERSE)?;
    walk.push(tip)?;
    if let Some(seen) = seen {
        walk.hide(seen)?;
    }
    for oid in walk {
        if drop_held_by(oid?)? {
            break;
        }
    }
    Ok(())
}

/// The result of the last count. It is read again for a new base folder only.
/// A new commit of `synthesis` can only turn a kept path into an old copy.
#[derive(Default)]
pub struct Cache {
    inner: Mutex<Option<Counted>>,
}

struct Counted {
    folder: Oid,
    offset: PathBuf,
    store_tip: Option<Oid>,
    /// Every moved path that the base tracks.
    all: Paths,
    /// The paths of `all` whose content the store never held.
    kept: Paths,
}

impl Counted {
    fn old(&self) -> impl Iterator<Item = &String> {
        self.all.keys().filter(|path| !self.kept.contains_key(*path))
    }

    fn count(&self) -> usize {
        self.all.len() - self.kept.len()
    }
}

/// Bring the count up to date. `None` when the base tracks no old copy.
fn count<'r, 'c>(
    repo: &'r Repository,
    offset: &Path,
    cache: &'c mut Option<Counted>,
) -> Result<Option<(Base<'r>, &'c Counted)>, git2::Error> {
    let Some(base) = base_of(repo) else {
        return Ok(None);
    };
    let tree = base.commit.tree()?;
    let Some(folder) = synthesis_tree(repo, &tree, offset).map(|folder| folder.id()) else {
        return Ok(None);
    };
    let store_tip = repo::local_tip(repo);
    let mut counted = match cache.take() {
        Some(last) if last.folder == folder && last.offset == offset => last,
        _ => {
            let all = moved_paths(repo, &tree, offset);
            let kept = all
                .iter()
                .filter(|(path, _)| !is_git_file(path))
                .map(|(path, content)| (path.clone(), *content))
                .collect();
            Counted { folder, offset: offset.to_path_buf(), store_tip: None, all, kept }
        }
    };
    if !counted.kept.is_empty() {
        drop_stored(repo, offset, &mut counted.kept, counted.store_tip)?;
    }
    counted.store_tip = store_tip;
    let counted = &*cache.insert(counted);
    Ok((counted.count() > 0).then_some((base, counted)))
}

/// The removal branch that is ready, else the first free name.
enum Slot {
    Ready(String),
    Free(String),
}

/// Find the removal branch (SBM-FR-ZNWA). A branch is ready when its merge into
/// the base deletes every old copy: the common ancestor tracks the path and the
/// branch does not.
fn removal_slot(
    repo: &Repository,
    offset: &Path,
    base: &Base<'_>,
    counted: &Counted,
) -> Result<Option<Slot>, git2::Error> {
    let mut free = None;
    for number in 1..=MAX_NAMES {
        let name = if number == 1 {
            REMOVAL_BRANCH.to_string()
        } else {
            format!("{REMOVAL_BRANCH}-{number}")
        };
        let Ok(branch) = repo.find_branch(&name, BranchType::Local) else {
            free = Some(Slot::Free(name));
            break;
        };
        let tip = branch.get().peel_to_commit()?;
        let Ok(ancestor) = repo.merge_base(tip.id(), base.commit.id()) else {
            continue;
        };
        let left = moved_paths(repo, &tip.tree()?, offset);
        let before = moved_paths(repo, &repo.find_commit(ancestor)?.tree()?, offset);
        if counted.old().all(|path| before.contains_key(path) && !left.contains_key(path)) {
            return Ok(Some(Slot::Ready(name)));
        }
    }
    Ok(free)
}

/// The old copies of the project for the status, or `None` when there is none.
fn report(
    repo: &Repository,
    offset: &Path,
    cache: &mut Option<Counted>,
) -> Result<Option<OldCopies>, git2::Error> {
    let Some((base, counted)) = count(repo, offset, cache)? else {
        return Ok(None);
    };
    let branch = match removal_slot(repo, offset, &base, counted)? {
        Some(Slot::Ready(name)) => Some(name),
        _ => None,
    };
    let count = u32::try_from(counted.count()).unwrap_or(u32::MAX);
    Ok(Some(OldCopies { base: base.name, count, branch }))
}

/// Make the branch that removes the old copies (SBM-FR-TJXE, SBM-FR-ZNWA).
/// Returns how many paths the new commit removes: 0 when nothing was made. The
/// error is a fixed code, because the text of a Git error can hold a path.
fn make_removal_branch(
    repo: &Repository,
    offset: &Path,
    cache: &mut Option<Counted>,
) -> Result<usize, String> {
    let code = |e: git2::Error| repo::git_code(&e);
    let Some((base, counted)) = count(repo, offset, cache).map_err(code)? else {
        return Ok(0);
    };
    let name = match removal_slot(repo, offset, &base, counted).map_err(code)? {
        Some(Slot::Free(name)) => name,
        Some(Slot::Ready(_)) => return Ok(0),
        None => return Err("no_free_branch_name".to_string()),
    };
    let signature = repo.signature().map_err(|_| super::sync::REASON_NO_IDENTITY.to_string())?;
    let mut scratch = git2::Index::new().map_err(code)?;
    scratch.read_tree(&base.commit.tree().map_err(code)?).map_err(code)?;
    let folder = synthesis_dir(offset);
    for path in counted.old() {
        scratch.remove_path(&folder.join(path)).map_err(code)?;
    }
    let new_tree = scratch.write_tree_to(repo).and_then(|id| repo.find_tree(id)).map_err(code)?;
    let commit = repo
        .commit(
            None,
            &signature,
            &signature,
            "synthesis: remove the old copies of drafts, notes and settings",
            &new_tree,
            &[&base.commit],
        )
        .and_then(|id| repo.find_commit(id))
        .map_err(code)?;
    repo.branch(&name, &commit, false).map_err(code)?;
    Ok(counted.count())
}

/// Tell the store that `HEAD` or a ref can have moved. Never blocks the caller.
pub fn note_refs_changed<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let mounted = app.open_project_state().is_some_and(|project| project.store_root().is_some());
    if mounted {
        let app = app.clone();
        let _ = crate::project_scope::context::thread_spawn(move || refresh(&app));
    }
}

/// The checkout of the open project, when a store is mounted.
struct Site {
    content: crate::fs::RootFs,
    author: Repository,
    offset: PathBuf,
}

fn site<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Result<Site, String> {
    let project = app.open_project_state().ok_or(ERR_NO_STORE)?;
    if project.store_root().is_none() {
        return Err(ERR_NO_STORE.to_string());
    }
    let content = project.require_root().map_err(|_| ERR_NO_STORE.to_string())?;
    let author = Repository::discover(content.path()).map_err(|e| repo::git_code(&e))?;
    Ok(Site { content, author, offset: project.root_offset() })
}

/// Settle the local files and compute the old copies again (SBM-FR-HAUC). A
/// project with no store mounted has none.
pub fn refresh<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let Ok(site) = site(app) else {
        return;
    };
    let state = app.project_store::<SynthesisState>();
    let mut cache = state.old_copies.inner.lock().unwrap_or_else(|e| e.into_inner());
    refresh_with(app, &state, &site, &mut cache);
}

/// [`refresh`] under the lock of the cache. The lock covers the status change
/// too, so an older count never replaces a newer one.
fn refresh_with<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    state: &SynthesisState,
    site: &Site,
    cache: &mut Option<Counted>,
) {
    let kept = repo::Settle::KeepOther;
    if let Err(reason) = repo::settle_local_files(&site.content, &site.author, &site.offset, kept) {
        warn(app, "the local storage files could not be settled", &reason);
    }
    match report(&site.author, &site.offset, cache) {
        Ok(found) => state.set(app, |status| status.migration.old_copies = found),
        Err(error) => {
            warn(app, "the old copies could not be counted", &repo::git_code(&error));
        }
    }
}

/// Make the removal branch for the open project, then bring the status up to
/// date. Two calls at once make one branch, because the lock of the cache
/// covers the whole operation.
pub fn remove<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Result<(), String> {
    const FAILED: &str = "the branch that removes old copies could not be made";
    let domains = &[Domain::Backend];
    logging::log_info(
        app,
        &logging::BUFFER,
        domains,
        "making the branch that removes old copies",
        log_fields! {},
    );
    let site = site(app).inspect_err(|reason| warn(app, FAILED, reason))?;
    let state = app.project_store::<SynthesisState>();
    let mut cache = state.old_copies.inner.lock().unwrap_or_else(|e| e.into_inner());
    let removed = make_removal_branch(&site.author, &site.offset, &mut cache)
        .inspect_err(|reason| warn(app, FAILED, reason))?;
    logging::log_info(
        app,
        &logging::BUFFER,
        domains,
        "the branch that removes old copies is ready",
        log_fields! { "removed" => removed },
    );
    refresh_with(app, &state, &site, &mut cache);
    Ok(())
}

fn warn<R: tauri::Runtime>(app: &tauri::AppHandle<R>, message: &str, reason: &str) {
    logging::log_warn(
        app,
        &logging::BUFFER,
        &[Domain::Backend],
        message,
        log_fields! { "reason" => reason },
    );
}

#[cfg(test)]
mod tests;
