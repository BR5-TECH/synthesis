//! What the command registry does and does not expose for a task
//! (DRS-FR-12, DRS-FR-13).

use super::*;

#[test]
fn task_command_functions_are_in_scope() {
    // Compile-time references: renaming or removing a command without
    // updating `generate_handler!` / `COMMAND_NAMES` fails to compile here.
    // `graduate_task` is deliberately absent — DRS-FR-18 leaves this module
    // with no command that publishes a prompt at all.
    let _ = list_tasks;
    let _ = create_task::<tauri::Wry>;
    let _ = search_tasks;
    let _ = open_task;
    let _ = rename_task::<tauri::Wry>;
    let _ = set_task_status::<tauri::Wry>;
    let _ = delete_task::<tauri::Wry>;
    let _ = load_task_file_contents;
    let _ = save_task_file_contents::<tauri::Wry>;
}

/// DRS-FR-12 / DRS-FR-13: there is no command that lists a task's files,
/// creates a file or a folder inside one, renames a path within one, or
/// deletes one.
///
/// Asserted against the registry the frontend can actually reach rather than
/// against this module's own surface: a helper left behind here is dead
/// code, but a *command* left behind is an operation a caller could still
/// use to put a task into the state DRS-FR-11 forbids.
#[test]
fn no_registered_command_reaches_inside_a_task() {
    for gone in [
        "list_task_files",
        "create_task_file",
        "create_task_folder",
        "rename_task_path",
        "delete_task_path",
    ] {
        assert!(!crate::COMMAND_NAMES.contains(&gone), "{gone} is still registered",);
    }
}
