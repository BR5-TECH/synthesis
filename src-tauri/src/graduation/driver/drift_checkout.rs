//! The disposable checkout of a drift run (GRD-FR-PFSB, DRF-FR-TYFD).
//!
//! It stands at `short_data_dir()/g/<run-id>/dr-<nonce>/`, detached at the pinned
//! commit, with the HLD files of the active worktree over it. All turns of the
//! run use it, one after the other, also after the run gave its slot back. A run
//! that continues in a new process makes a new one at the same commit, because
//! this process does not know what stands in the old one.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use super::throwaway_checkout::Throwaway;
use super::*;
use crate::factory::drift::sources::{clean_path, Sources};
use crate::project::OpenProject as _;

/// The checkout that this process made for a run, with the HLD texts that it
/// copied.
#[derive(Clone)]
struct Held {
    directory: PathBuf,
    hld: BTreeMap<String, String>,
}

static HELD: LazyLock<Mutex<HashMap<String, Held>>> = LazyLock::new(Mutex::default);

fn held() -> std::sync::MutexGuard<'static, HashMap<String, Held>> {
    HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Where the turns of a drift run stand, and what the application checks their
/// answers against.
pub(super) struct DriftCheckout {
    pub directory: PathBuf,
    pub sources: Sources,
}

/// DRF-FR-TYFD: the commit that the active worktree has checked out.
pub(super) fn active_commit<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<git2::Oid, String> {
    let root = crate::factory::settings::project_root(app).map_err(|e| e.code)?;
    let repo = crate::changes::open_repo(root.path())?;
    let head = repo.head().and_then(|head| head.peel_to_commit()).map_err(|e| e.to_string())?;
    Ok(head.id())
}

fn pinned(run: &GraduationRun) -> Result<git2::Oid, String> {
    let commit = run.drift.as_ref().and_then(|data| data.commit.as_deref());
    let commit = commit.ok_or_else(|| "the run has no pinned commit".to_string())?;
    git2::Oid::from_str(commit).map_err(|e| e.to_string())
}

fn offset<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> PathBuf {
    app.open_project_state().map(|state| state.root_offset()).unwrap_or_default()
}

/// GRD-FR-PFSB: the checkout that this process holds for the run, or a new one.
pub(super) fn obtain<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> Result<DriftCheckout, String> {
    let commit = pinned(run)?;
    let fs = crate::graduation::store_fs(app)?;
    let main = crate::graduation::pr_summary::project_repo(app)?;
    let known = held().get(&run.id).cloned().filter(|known| fs.is_dir(&known.directory));
    let known = match known {
        Some(known) => known,
        None => {
            let made = make(app, run, &fs, &main, commit)?;
            held().insert(run.id.clone(), made.clone());
            made
        }
    };
    let sources = Sources::new(main, commit, &offset(app), known.hld);
    Ok(DriftCheckout { directory: known.directory, sources })
}

fn make<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    fs: &crate::fs::FsAccess,
    main: &git2::Repository,
    commit: git2::Oid,
) -> Result<Held, String> {
    let throwaway = Throwaway::drift(crate::graduation::store_base(app)?, &run.id);
    if let Err(reason) = throwaway.reclaim(fs, main) {
        logging::log_warn(
            app,
            &crate::logging::BUFFER,
            &[Domain::Backend],
            "graduation could not remove an earlier checkout of a drift run",
            log_fields! { "run_id" => run.id.clone(), "reason" => reason },
        );
    }
    let (_, directory) = throwaway.make(fs, main, commit)?;
    // DRF-FR-TYFD: no agent stood in the checkout yet, so each write goes where
    // the commit put the folder.
    let hld = hld_files(app)?;
    let project = directory.join(offset(app));
    for (path, text) in &hld {
        fs.write_text_atomic(project.join(path), text).map_err(|e| e.to_string())?;
    }
    logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[Domain::Backend],
        "graduation created the checkout of a drift run",
        log_fields! {
            "run_id" => run.id.clone(),
            "commit" => commit.to_string(),
            "hld_files" => hld.len() as i64,
        },
    );
    Ok(Held { directory, hld })
}

/// HLI-FR-MNWL: the HLD files of the active worktree, by their project path.
fn hld_files<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<BTreeMap<String, String>, String> {
    let root = crate::factory::settings::project_root(app).map_err(|e| e.code)?;
    let record = crate::factory::settings::read_record(&root).map_err(|e| e.code)?;
    let paths = crate::factory::hld::index::hld_paths(&root, &record);
    Ok(paths
        .iter()
        .filter_map(|path| clean_path(path))
        .filter_map(|path| root.read_text(&path).ok().map(|text| (path, text)))
        .collect())
}

/// Forget the checkout, so the next dispatch makes a new one. For a container
/// that may still write into it.
pub(super) fn forget(run_id: &str) {
    held().remove(run_id);
}

/// GRD-FR-XKGC: remove every checkout of the run, its registration, and its
/// scratch branch.
pub(crate) fn release<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> Result<(), String> {
    forget(&run.id);
    let fs = crate::graduation::store_fs(app)?;
    let main = crate::graduation::pr_summary::project_repo(app)?;
    Throwaway::drift(crate::graduation::store_base(app)?, &run.id).reclaim(&fs, &main)
}

/// Whether anything of a checkout still stands.
pub(crate) fn stands<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &GraduationRun) -> bool {
    let (Ok(base), Ok(fs), Ok(main)) = (
        crate::graduation::store_base(app),
        crate::graduation::store_fs(app),
        crate::graduation::pr_summary::project_repo(app),
    ) else {
        return false;
    };
    Throwaway::drift(base, &run.id).stands(&fs, &main)
}

/// What a new process knows of the checkout of a run: nothing.
#[cfg(test)]
pub(crate) fn forget_for_test(run_id: &str) {
    forget(run_id);
}
