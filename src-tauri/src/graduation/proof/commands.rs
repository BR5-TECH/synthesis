//! The commands of the proof of delivery (`POD-proof-of-delivery.md` contract
//! surface): `restart_proof_step`, `read_proof`, and `publish_proof`.

use super::*;
use crate::graduation::driver::seams::GraduationDispatch;
use crate::logging::LogLevel;

/// POD-FR-PVYT: the answer of `read_proof`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProofPage {
    pub path: String,
    pub html: String,
    pub size: u64,
}

/// POD-FR-PPPU: the answer of `publish_proof`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishedProof {
    pub url: String,
}

/// The run of `run_id`, with the POD code for a run the store does not hold.
pub(crate) fn load_for_proof<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<GraduationRun, String> {
    crate::graduation::load_run(app, run_id).map_err(|error| {
        if error == ERR_UNKNOWN_RUN {
            ERR_RUN_NOT_FOUND.to_string()
        } else {
            error
        }
    })
}

/// POD-FR-FBSH, POD-FR-AKZX, POD-FR-DZLU: start a new proof step for a
/// `completed` run whose page is missing, on the seam supplied. With
/// `blocking`, the step runs on the calling thread, which a test uses.
pub fn restart_proof_step_with<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    dispatch: std::sync::Arc<dyn GraduationDispatch<R>>,
    blocking: bool,
) -> Result<GraduationRun, String> {
    let state = app.try_project_store::<GraduationState>();
    let guard = state.as_ref().map(|state| state.write_guard());
    let mut run = load_for_proof(app, run_id)?;
    let refusal =
        if run.state != GraduationRunState::Completed || run.proof.state != ProofState::Missing {
            Some(ERR_PROOF_NOT_MISSING)
        } else {
            None
        };
    let refusal = refusal.map(str::to_string).or_else(|| match target_of(app, &run) {
        Some(_) => None,
        None => Some(ERR_PROOF_TARGET_GONE.to_string()),
    });
    if let Some(code) = refusal {
        log_step(
            app,
            LogLevel::Warn,
            "proof of delivery restart refused",
            run_id,
            log_fields! {
                "code" => code.clone(),
            },
        );
        return Err(code);
    }
    let worktree = target_of(app, &run).unwrap_or_default();
    // POD-FR-DZLU: the step holds the queue of the run while its turn runs.
    let Some(claim) = crate::graduation::driver::proof_step::claim_for_restart(app, &run) else {
        log_step(
            app,
            LogLevel::Warn,
            "proof of delivery restart refused",
            run_id,
            log_fields! {
                "code" => ERR_QUEUE_BUSY,
            },
        );
        return Err(ERR_QUEUE_BUSY.to_string());
    };
    run.proof = ProofRecord::of_state(ProofState::Running);
    if let Err(error) = crate::graduation::save_run_logged(app, &mut run, "restart_proof_step") {
        crate::graduation::driver::proof_step::release_restart_claim(app, run_id, claim);
        return Err(error);
    }
    drop(guard);
    log_step(app, LogLevel::Info, "proof of delivery restart started", run_id, log_fields! {});
    crate::graduation::driver::proof_step::run_restart(
        app,
        run.clone(),
        worktree,
        claim,
        dispatch,
        blocking,
    );
    Ok(run)
}

/// POD-FR-AKZX: the working copy that holds the branch of the run, where the
/// branch still exists there. A direct run needs its pinned branch checked out
/// in its pinned worktree (GRD-FR-VAUE).
pub(crate) fn target_of<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> Option<PathBuf> {
    let worktree = crate::graduation::target_worktree(app, run)?;
    if !crate::graduation::commit_target_ok(run, &worktree) || run.base_commit.is_none() {
        return None;
    }
    let repo = git2::Repository::open(&worktree).ok()?;
    repo.head().ok()?;
    Some(worktree)
}

/// POD-FR-PVYT: the repository that holds the commit of the page: the working
/// copy of the run where it stands, or else the project's own repository,
/// which shares its objects with every worktree.
fn repository_of<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &GraduationRun) -> PathBuf {
    if let Some(worktree) = crate::graduation::target_worktree(app, run) {
        return worktree;
    }
    use crate::project::OpenProject as _;
    app.open_project_state()
        .and_then(|state| state.require_root().ok())
        .map(|root| root.to_path_buf())
        .unwrap_or_default()
}

/// POD-FR-PVYT: the saved page of a run, read from the commit that
/// `proof.commit` names.
pub fn read_proof_impl<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<ProofPage, String> {
    let (_, path, bytes) = saved_page(app, run_id)?;
    let size = bytes.len() as u64;
    Ok(ProofPage { path, html: String::from_utf8_lossy(&bytes).into_owned(), size })
}

/// POD-FR-PVYT: the run, the path, and the bytes of its saved page, as the
/// commit that `proof.commit` names holds them.
fn saved_page<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<(GraduationRun, String, Vec<u8>), String> {
    let run = load_for_proof(app, run_id)?;
    let (Some(path), Some(commit)) = (run.proof.path.clone(), run.proof.commit.clone()) else {
        return Err(ERR_PROOF_NOT_SAVED.to_string());
    };
    if run.proof.state != ProofState::Saved {
        return Err(ERR_PROOF_NOT_SAVED.to_string());
    }
    let bytes = git::read_page(&repository_of(app, &run), &commit, &path).map_err(|_| {
        log_step(
            app,
            LogLevel::Warn,
            "proof of delivery page could not be read",
            run_id,
            log_fields! {},
        );
        format!("{ERR_PROOF_NOT_SAVED}: the commit that holds the page cannot be read")
    })?;
    Ok((run, path, bytes))
}

/// POD-FR-PPPU: publish the saved page of a run to the GitHub Pages site of
/// the repository.
pub fn publish_proof_impl<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<PublishedProof, String> {
    // POD-FR-DSXH: the bytes of the commit, unchanged.
    let (run, _, bytes) = saved_page(app, run_id)?;
    let outcome = publish::publish(app, &run, &bytes);
    match &outcome {
        Ok(_) => {
            log_step(app, LogLevel::Info, "proof of delivery published", run_id, log_fields! {})
        }
        Err(code) => log_step(
            app,
            LogLevel::Warn,
            "proof of delivery publish refused",
            run_id,
            log_fields! { "code" => code.split(':').next().unwrap_or_default().to_string() },
        ),
    }
    outcome.map(|url| PublishedProof { url })
}

/// POD contract surface: `"restart proof step (run_id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn restart_proof_step<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<GraduationRun, String> {
    let dispatch = std::sync::Arc::new(crate::graduation::driver::AgentCliDispatch);
    restart_proof_step_with(&app, &run_id, dispatch, false)
}

/// POD contract surface: `"read proof (run_id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn read_proof<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<ProofPage, String> {
    read_proof_impl(&app, &run_id)
}

/// POD contract surface: `"publish proof (run_id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn publish_proof<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<PublishedProof, String> {
    publish_proof_impl(&app, &run_id)
}
