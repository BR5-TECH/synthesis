//! The pull request desk of a run's turn (`GXD-graduation-execution.md`
//! GXD-FR-XHRB, GXD-FR-WOVQ).

use std::sync::Arc;

use super::GraduationRun;
use crate::log_fields;
use crate::logging::{self, Domain, BUFFER};
use crate::project::OpenProject;
use crate::tools::agent_exec::TurnKind;
use crate::tools::pull_request_tools::live::LiveBackend;
use crate::tools::pull_request_tools::{Access, Binding, PullRequestDesk};

/// GXD-FR-WOVQ: the branch the run's commits go to: the branch of the pinned
/// worktree of a direct run, the local branch of a pull run, else the branch
/// of the stream.
fn own_branch<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &GraduationRun) -> Option<String> {
    let branch = if let Some(pull) = run.merge.as_ref().and_then(|merge| merge.pull.as_ref()) {
        pull.branch.clone()
    } else if let (Some(target), true) = (run.direct_target.as_ref(), run.stream_id.is_empty()) {
        target.branch.clone()
    } else {
        crate::streams::stream_by_id(app, &run.stream_id)?.branch
    };
    Some(branch).filter(|branch| !branch.trim().is_empty())
}

/// GXD-FR-XHRB: what the tools of a turn are bound to. A review gets the read
/// set, because it changes nothing (GRL-FR-YKRI).
pub(crate) fn binding_for<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    turn_kind: TurnKind,
) -> Option<Binding> {
    let root = app.open_project_state().and_then(|state| state.root())?;
    Some(Binding {
        project_key: run.project_key.clone(),
        root,
        own_branch: own_branch(app, run)?,
        default_base: run.target_branch.clone(),
        // AWK-FR-VFLD: a turn of a maintainer attempt reads the state of the
        // pull request, no comment of it, and writes nothing on it.
        access: match turn_kind {
            _ if run.attempt().is_some() => Access::State,
            TurnKind::Work | TurnKind::MergeWork => Access::Full,
            _ => Access::Read,
        },
    })
}

pub(crate) fn desk_for<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    turn_kind: TurnKind,
) -> Option<PullRequestDesk> {
    let binding = binding_for(app, run, turn_kind);
    if binding.is_none() {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation turn gets no pull request tools: its branch cannot be read",
            log_fields! { "run_id" => run.id.clone() },
        );
    }
    let backend = Arc::new(LiveBackend { app: app.clone() });
    binding.map(|binding| PullRequestDesk {
        binding,
        backend,
        scope: crate::project_scope::context::current(),
    })
}
