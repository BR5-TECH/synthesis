//! The Tauri commands of the destination (EDN-FR-VAFA, EDN-FR-GTGG,
//! EDN-FR-QSCR). Their records hold no path and no text (EDN-FR-NQIS).

use serde::Deserialize;
use tauri::{AppHandle, Runtime};

use super::*;
use crate::project::ProjectState;
use crate::prompt_proposals::{self, PromptChangeProposal};

/// EDN-FR-QSCR: what the author chooses.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum EditDestinationChoice {
    Active,
    Worktree { path: String },
    Stream { stream_id: String },
    TaskStart { item_id: String },
    NewStream { name: String },
}

fn roots(project: &ProjectState) -> Result<(RootFs, RootFs), String> {
    let no_project = |_| prompt_proposals::ERR_NO_PROJECT_OPEN.to_string();
    Ok((project.require_root().map_err(no_project)?, project.require_store()?))
}

/// EDN-FR-VAFA: `"get edit destinations"`. With no proposal, no task fits.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_edit_destinations<R: Runtime>(
    app: AppHandle<R>,
    proposal_id: Option<String>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<EditDestinations, String> {
    let (root, store) = roots(&project)?;
    let read = |id: String| prompt_proposals::read_proposal(&store, &id);
    let record = proposal_id.map(read).transpose()?;
    Ok(destinations_of(&app, &root, &store, record.as_ref()))
}

/// EDN-FR-GTGG, EDN-FR-QSCR: `"set prompt change destination"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_prompt_change_destination<R: Runtime>(
    app: AppHandle<R>,
    proposal_id: String,
    choice: EditDestinationChoice,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<EditDestinations, String>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let (root, store) = roots(&project)?;
    let record = choose(&app, &root, &store, &proposal_id, choice).inspect_err(|code| {
        let code = code.lines().next().unwrap_or("").to_string();
        log_warn(
            &app,
            &BUFFER,
            &[Domain::Backend],
            "destination of an edit refused",
            crate::log_fields! { "proposal_id" => &proposal_id, "code" => code },
        );
    })?;
    Ok(destinations_of(&app, &root, &store, Some(&record)))
}

/// EDN-FR-TSRK: record a choice that names a place that stands.
pub(crate) fn choose<R: Runtime>(
    app: &AppHandle<R>,
    root: &RootFs,
    store: &RootFs,
    proposal_id: &str,
    choice: EditDestinationChoice,
) -> Result<PromptChangeProposal, String>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    // Read first, so that a wrong proposal makes no stream.
    prompt_proposals::read_proposal(store, proposal_id)?;
    let destination = match choice {
        EditDestinationChoice::Active => EditDestination::Active,
        EditDestinationChoice::Worktree { path } => EditDestination::Worktree { path },
        EditDestinationChoice::Stream { stream_id } => EditDestination::Stream { stream_id },
        EditDestinationChoice::TaskStart { item_id } => {
            options::settled(app, EditDestination::TaskStart { item_id })
        }
        EditDestinationChoice::NewStream { name } => EditDestination::Stream {
            stream_id: crate::edit_redirect::create_stream_on_active_branch(app, name)?.id,
        },
    };
    target_of(app, root, &destination)?;
    let kind = destination.kind();
    let record = prompt_proposals::set_destination(app, store, proposal_id, destination)?;
    log_info(
        app,
        &BUFFER,
        &[Domain::Backend],
        "destination of an edit chosen",
        crate::log_fields! { "proposal_id" => proposal_id, "kind" => kind },
    );
    Ok(record)
}
