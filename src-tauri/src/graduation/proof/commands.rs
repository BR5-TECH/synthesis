//! The commands of the proof of delivery (`POD-proof-of-delivery.md` contract
//! surface): `restart_proof_step`, `read_proof`, `read_draft_proof`, the two
//! status reads, and `publish_proof`.

use super::*;
use crate::drafts::proof::StoredProof;
use crate::graduation::driver::seams::GraduationDispatch;
use crate::logging::LogLevel;

/// POD-FR-PVYT, POD-FR-QNZY: the answer of `read_proof` and of
/// `read_draft_proof`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProofPage {
    pub html: String,
    pub size: u64,
    pub run_id: String,
    pub run_name: String,
}

impl From<StoredProof> for ProofPage {
    fn from(stored: StoredProof) -> Self {
        ProofPage {
            size: stored.page.len() as u64,
            html: String::from_utf8_lossy(&stored.page).into_owned(),
            run_id: stored.record.run_id,
            run_name: stored.record.run_name,
        }
    }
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
    let checked =
        if run.state != GraduationRunState::Completed || run.proof.state != ProofState::Missing {
            Err(ERR_PROOF_NOT_MISSING)
        } else if target_of(app, &run).is_none() {
            Err(ERR_PROOF_TARGET_GONE)
        } else {
            draft_of_restart(app, &run)
        };
    let draft_id = match checked {
        Ok(draft_id) => draft_id,
        Err(code) => {
            log_step(
                app,
                LogLevel::Warn,
                "proof of delivery restart refused",
                run_id,
                log_fields! { "code" => code },
            );
            return Err(code.to_string());
        }
    };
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
    run.proof = ProofRecord::of_state(ProofState::Running, Some(draft_id));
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

/// POD-FR-AKZX: the source draft of a restarted step, where the draft holds no
/// proof of a run that was created after `run`.
fn draft_of_restart<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> Result<String, &'static str> {
    let root = crate::factory::settings::project_root(app).map_err(|_| ERR_PROOF_NO_DRAFT)?;
    let draft_id = match &run.proof.draft_id {
        Some(id) if crate::drafts::draft_dir(&root, id).is_ok() => id.clone(),
        Some(_) => return Err(ERR_PROOF_NO_DRAFT),
        // A record from before the source draft was recorded.
        None => source_draft(app, run).ok_or(ERR_PROOF_NO_DRAFT)?,
    };
    let newer = crate::drafts::proof::read_stored_proof_record(&root, &draft_id)
        .is_some_and(|record| record.run_id != run.id && record.run_created_at > run.created_at);
    if newer {
        return Err(ERR_PROOF_SUPERSEDED);
    }
    Ok(draft_id)
}

/// POD-FR-PVYT: the run of `run_id` and the stored proof that it made.
fn page_of_run<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<(GraduationRun, StoredProof), String> {
    let run = load_for_proof(app, run_id)?;
    let Some(draft_id) =
        run.proof.draft_id.clone().filter(|_| run.proof.state == ProofState::Saved)
    else {
        return Err(ERR_PROOF_NOT_SAVED.to_string());
    };
    let stored = stored_page(app, &draft_id, ERR_PROOF_NOT_HERE)?;
    if stored.record.run_id != run.id {
        return Err(ERR_PROOF_REPLACED.to_string());
    }
    Ok((run, stored))
}

/// The stored proof of a draft of the project, or `absent` where it holds none.
fn stored_page<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    draft_id: &str,
    absent: &str,
) -> Result<StoredProof, String> {
    let root =
        crate::factory::settings::project_root(app).map_err(|_| ERR_NO_PROJECT_OPEN.to_string())?;
    // DRS: a draft that is not in the project is its "not found".
    crate::drafts::draft_dir(&root, draft_id)?;
    crate::drafts::proof::read_stored_proof(&root, draft_id).ok_or_else(|| {
        if super::status::remote_holds(&root, draft_id) {
            ERR_PROOF_NOT_HERE.to_string()
        } else {
            absent.to_string()
        }
    })
}

/// POD-FR-PVYT: the stored proof that the run of `run_id` made.
pub fn read_proof_impl<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<ProofPage, String> {
    let (_, stored) = page_of_run(app, run_id)?;
    Ok(stored.into())
}

/// POD-FR-QNZY: the stored proof of a draft. It needs no run and no branch.
pub fn read_draft_proof_impl<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    draft_id: &str,
) -> Result<ProofPage, String> {
    Ok(stored_page(app, draft_id, ERR_PROOF_NOT_SAVED)?.into())
}

/// POD-FR-PPPU: publish the saved page of a run to the GitHub Pages site of
/// the repository.
pub fn publish_proof_impl<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<PublishedProof, String> {
    // POD-FR-DSXH: the bytes of the stored page, unchanged.
    let (run, stored) = page_of_run(app, run_id)?;
    let outcome = publish::publish(app, &run, &stored.page);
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

/// POD contract surface: `"read draft proof (draft_id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn read_draft_proof<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    draft_id: String,
) -> Result<ProofPage, String> {
    read_draft_proof_impl(&app, &draft_id)
}

/// POD contract surface: `"get draft proof status (draft_id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_draft_proof_status<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    draft_id: String,
) -> Result<ProofStatus, String> {
    super::status::draft_status(&app, &draft_id)
}

/// POD contract surface: `"get change proof status (stream_id, change)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_change_proof_status<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    stream_id: Option<String>,
    change: String,
) -> Result<ProofStatus, String> {
    super::status::change_status(&app, stream_id.as_deref(), &change)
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
