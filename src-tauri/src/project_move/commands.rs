//! The commands of the laptop for a move (`PMV-project-move.md`, "Contract
//! surface").

use tauri::State;

use super::runner::{self, Checked, Move, Moves, Wish};
use super::MoveError;
use crate::runtime::AppHandle;

#[tauri::command]
pub async fn check_project_move(project: String, app: AppHandle) -> Result<Checked, MoveError> {
    runner::check(&app, &project).await
}

/// `to` is `laptop` or the id of an environment.
#[project_scope_macros::blocking_command]
pub fn start_project_move(
    project: String,
    to: String,
    folder: Option<String>,
    new_folder: Option<bool>,
    app: AppHandle,
) -> Result<(), MoveError> {
    let to = (to != "laptop").then_some(to);
    runner::start(&app, Wish { project, to, folder, new_folder: new_folder.unwrap_or(false) })
}

#[project_scope_macros::blocking_command]
pub fn get_project_move(project: String, moves: State<'_, Moves>) -> Option<Move> {
    moves.get(&project)
}

#[project_scope_macros::blocking_command]
pub fn cancel_project_move(project: String, moves: State<'_, Moves>) {
    moves.cancel(&project);
}

/// The recent project of this laptop that moved to or from a project of an
/// environment. It needs no connection.
#[tauri::command]
pub async fn find_laptop_copy(project: String, app: AppHandle) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || runner::laptop_copy(&app, &project))
        .await
        .ok()
        .flatten()
}
