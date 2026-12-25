//! What a move takes, what it leaves, and what stops it (PMV-FR-JCIW …
//! PMV-FR-AXCP).

use std::path::{Path, PathBuf};

use git2::{Repository, RepositoryState, StatusOptions};

use super::records::{self, Shelves};
use super::{Blocker, Goes, Ground, MoveCheck, Stays};
use crate::fs::RootFs;
use crate::graduation::{GraduationRunState, QueueIndex, StoreBase};
use crate::project_scope::ProjectStores as _;
use crate::project_settings::factory_settings::{load_factory_settings_from, AutonomyLevel};
use crate::runtime::AppHandle;

/// The operations of `PRG-progress-reporting.md` that change the project.
const WORK: [&str; 4] = ["agent", "git", "stream-update", "graduation"];
/// How many ignored files the author reads.
const NAMES: usize = 8;

fn blocker(kind: &str) -> Blocker {
    Blocker { kind: kind.to_string(), ..Default::default() }
}

/// Look at the project of `ground`. `active` is its active worktree. With `app`,
/// the project is open, and its work in memory counts too.
pub fn check(ground: &Ground, active: &Path, app: Option<&AppHandle>) -> MoveCheck {
    let Ok(primary) = Repository::open(&ground.anchor) else {
        return MoveCheck { blockers: vec![blocker("not_git")], ..Default::default() };
    };
    if primary.head().and_then(|head| head.peel_to_commit()).is_err() {
        return MoveCheck { blockers: vec![blocker("no_commit")], ..Default::default() };
    }
    let contents = records::contents(ground).unwrap_or_default();
    let mut blockers = of_runs(ground, &contents.queue);
    if factory_starts(ground) {
        blockers.push(blocker("factory"));
    }
    if let Some(app) = app {
        blockers.extend(live(ground, app, !blockers.is_empty()));
    }
    let copies = crate::streams::StreamStore::new(ground.short.clone());
    let mut worktrees = vec![(active.to_path_buf(), None)];
    worktrees.extend(contents.streams.iter().map(|stream| {
        let name = stream.branch.rsplit('/').next().unwrap_or(&stream.branch);
        (copies.worktree(&stream.id), Some(name.to_string()))
    }));
    worktrees.dedup_by(|(one, _), (other, _)| one == other);
    for (path, title) in &worktrees {
        blockers.extend(of_worktree(path, title.clone()));
    }
    let store = Repository::open(Shelves::new(ground).store());
    if store.is_ok_and(|store| store.state() != RepositoryState::Clean) {
        blockers.push(blocker("drafts_conflict"));
    }
    MoveCheck {
        blockers,
        goes: Goes {
            branches: branches(&primary),
            drafts: drafts(ground),
            streams: contents.streams.len(),
            runs: contents.queue.runs.len(),
        },
        stays: stays(primary, active, &worktrees, app),
    }
}

/// PMV-FR-TUSX: a run that did not end. One that only waits for the merge of its
/// pull request goes along.
fn of_runs(ground: &Ground, queue: &QueueIndex) -> Vec<Blocker> {
    let base = StoreBase::new(ground.short.clone());
    let open = queue.runs.iter().filter(|run| !run.state.is_terminal() && !run.work_is_done());
    open.map(|run| Blocker {
        kind: match run.state {
            GraduationRunState::AwaitingAuthor => "run_waits",
            _ => "run",
        }
        .to_string(),
        count: None,
        run_id: Some(run.run_id.clone()),
        title: crate::graduation::read_run_record(&ground.fs, &base, &run.run_id)
            .ok()
            .map(|run| run.listing_name().to_string()),
    })
    .collect()
}

/// Whether the Factory starts an item with no act of the author.
fn factory_starts(ground: &Ground) -> bool {
    let store = Shelves::new(ground).store();
    let root = crate::synthesis_store::store_root_in(&store, &ground.offset);
    let settings = load_factory_settings_from(&RootFs::new(root, ground.fs.clone()));
    let alone = settings.is_ok_and(|settings| {
        settings.autonomy == AutonomyLevel::NextGate
            || settings.milestone_autonomy.iter().any(|m| m.level == AutonomyLevel::NextGate)
    });
    alone
        && !crate::factory::orchestrator::store::is_paused(&ground.fs, &ground.short, &ground.key())
}

/// The work of an open project that only this program knows.
fn live(ground: &Ground, app: &AppHandle, known: bool) -> Vec<Blocker> {
    let mut found = Vec::new();
    let operations = app
        .try_project_store::<crate::progress::ProgressRegistry>()
        .map(|registry| registry.in_flight())
        .unwrap_or_default();
    let works = operations.iter().filter(|op| WORK.contains(&op.kind.as_str())).count();
    let runs = crate::synthesis_store::live_work::live_work(app).is_some();
    if works > 0 || (runs && !known) {
        found.push(Blocker { count: Some(works.max(1)), ..blocker("turn") });
    }
    let machines = crate::compute::commands::manager(app).map_or(0, |manager| {
        let sessions = manager.ledger.read().sessions;
        sessions.iter().filter(|s| s.project_key == ground.key() && s.holds_machine()).count()
    });
    if machines > 0 {
        found.push(Blocker { count: Some(machines), ..blocker("machine") });
    }
    if crate::synthesis_store::migrates(app) {
        found.push(blocker("drafts_migration"));
    }
    found
}

/// PMV-FR-CQNT.
fn of_worktree(path: &Path, title: Option<String>) -> Vec<Blocker> {
    let mut found = Vec::new();
    let Ok(repo) = Repository::open(path) else { return found };
    if repo.state() != RepositoryState::Clean {
        found.push(Blocker { title: title.clone(), ..blocker("git_operation") });
    }
    let files = crate::streams::uncommitted_paths(path, false).len();
    if files > 0 {
        found.push(Blocker { count: Some(files), title, ..blocker("uncommitted") });
    }
    found
}

/// The branches of the author. Those of the application come with its records.
fn branches(repo: &Repository) -> usize {
    let own = |name: &str| {
        !crate::synthesis_store::is_store_branch_name(name)
            && !name.starts_with(crate::synthesis_store::WORK_PREFIX)
    };
    let found = repo.branches(Some(git2::BranchType::Local));
    found.map_or(0, |found| {
        found.filter_map(|b| b.ok()?.0.name().ok()?.map(str::to_string)).filter(|n| own(n)).count()
    })
}

fn drafts(ground: &Ground) -> usize {
    let mut waiting = vec![Shelves::new(ground).drafts()];
    let mut found = 0;
    while let Some(folder) = waiting.pop() {
        let entries = ground.fs.list_dir(&folder).unwrap_or_default();
        if entries.iter().any(|entry| entry.name == "draft.toml") {
            found += 1;
            continue;
        }
        let folders = entries.into_iter().filter(|entry| entry.kind == crate::fs::EntryKind::Dir);
        waiting.extend(folders.map(|entry| folder.join(entry.name)));
    }
    found
}

fn stays(
    mut primary: Repository,
    active: &Path,
    moved: &[(PathBuf, Option<String>)],
    app: Option<&AppHandle>,
) -> Vec<Stays> {
    let mut found = Vec::new();
    let mut add = |kind: &str, count: usize, names: Vec<String>| {
        if count > 0 {
            found.push(Stays { kind: kind.to_string(), count: Some(count), names });
        }
    };
    let ignored = ignored(active);
    add("ignored", ignored.len(), ignored.into_iter().take(NAMES).collect());
    let mut stashes = 0;
    let _ = primary.stash_foreach(|_, _, _| {
        stashes += 1;
        true
    });
    add("stash", stashes, Vec::new());
    let real = |path: &Path| crate::repository_store::normalize_identity(path);
    let known: Vec<String> = moved.iter().map(|(path, _)| real(path)).collect();
    let others = primary
        .worktrees()
        .map(|names| {
            let names = names.iter().filter_map(|name| name.ok().flatten().map(str::to_string));
            names
                .filter_map(|name| primary.find_worktree(&name).ok())
                .filter(|tree| !crate::synthesis_store::is_store_worktree_path(tree.path()))
                .map(|tree| tree.path().to_path_buf())
                .chain(std::iter::once(primary.workdir().unwrap_or(active).to_path_buf()))
                .filter(|path| !known.contains(&real(path)))
                .filter(|path| !crate::streams::uncommitted_paths(path, false).is_empty())
                .count()
        })
        .unwrap_or_default();
    add("other_worktree", others, Vec::new());
    let terminals = app.and_then(|app| crate::terminals::service::list(app).ok());
    let live = terminals.map_or(0, |list| list.iter().filter(|t| t.state.is_live()).count());
    add("terminal", live, Vec::new());
    let config = primary.config().and_then(|mut config| config.snapshot());
    let signs = config.is_ok_and(|config| config.get_bool("commit.gpgsign").unwrap_or(false));
    add("signing", usize::from(signs), Vec::new());
    add("lfs", usize::from(super::code::uses_lfs(&primary)), Vec::new());
    found
}

/// The ignored files and folders at the top, the files first.
fn ignored(worktree: &Path) -> Vec<String> {
    let Ok(repo) = Repository::open(worktree) else { return Vec::new() };
    let mut options = StatusOptions::new();
    options.include_ignored(true).include_untracked(false).exclude_submodules(true);
    let Ok(statuses) = repo.statuses(Some(&mut options)) else { return Vec::new() };
    let mut names: Vec<String> = statuses
        .iter()
        .filter(|entry| entry.status().is_ignored())
        .filter_map(|entry| entry.path().ok().map(str::to_string))
        .filter(|path| !path.trim_end_matches('/').contains('/') && path != ".synthesis/")
        .collect();
    names.sort_by_key(|name| (name.ends_with('/'), name.clone()));
    names
}

#[cfg(test)]
mod tests;
