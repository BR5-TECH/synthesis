//! The tests of task storage — `../../../specifications/ui/DRP-tasks-panel.md`
//! and `../../../specifications/ui/NAW-new-artifact.md`.
//!
//! This file holds what all of them share: the project fixture, the two views
//! of the hierarchy the assertions read, and the small helpers that make a
//! task or look inside one. Each topic file beside it starts with
//! `use super::*;` and holds one subject.

use super::*;
use tempfile::TempDir;

fn project() -> TempDir {
    let dir = TempDir::new().unwrap();
    std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
    dir
}

/// The tasks half of the hierarchy — what almost every assertion below is
/// about. The folders half has its own tests further down.
fn listed(root: &crate::fs::RootFs) -> Vec<TaskSummary> {
    list_tasks_impl(root).tasks
}

/// The folders half, by path.
fn folder_paths(root: &crate::fs::RootFs) -> Vec<String> {
    list_tasks_impl(root).folders.into_iter().map(|f| f.path).collect()
}

/// Write a record back where the task already sits — what a test that has
/// hand-edited one wants. Production code always holds the directory
/// already (see [`write_record_at`]'s note), so only the tests need this.
fn write_record(root: &crate::fs::RootFs, record: &TaskRecord) -> Result<(), String> {
    let dir = task_dir(root, &record.id)?;
    write_record_at(root, &dir, record)
}

/// Where a task is filed right now.
fn folder_of(root: &crate::fs::RootFs, id: &str) -> String {
    listed(root)
        .into_iter()
        .find(|d| d.id == id)
        .map(|d| d.folder)
        .unwrap_or_else(|| panic!("task {id} is not listed"))
}

/// DRS-FR-25: the file a task named `d` — which is most of the tasks below
/// — is created holding.
const FIRST_FILE: &str = "d.md";

/// Create a task and hand back its id — what almost every test below needs.
fn task(root: &crate::fs::RootFs, name: &str) -> String {
    create_task_at_root(root, Some(name)).unwrap().task.id
}

/// The names in a task's `files/`, sorted — what DRS-FR-11 is a claim about.
fn files_in(root: &crate::fs::RootFs, id: &str) -> Vec<String> {
    let dir = task_dir(root, id).unwrap().join(FILES_DIR);
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Every file under a folder, as path → bytes, so a claim that nothing moved
/// is checked against the whole subtree rather than against one file.
fn tree_bytes(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&next) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(bytes) = std::fs::read(&path) {
                out.push((path, bytes));
            }
        }
    }
    out.sort();
    out
}

/// An archived task. Archiving is a record change and nothing else, so this
/// exists to assert that every command answers the same for one (DRS-FR-10).
fn archived_task(root: &crate::fs::RootFs, name: &str) -> String {
    let id = task(root, name);
    set_task_status_impl(root, &id, TaskStatus::Archived).unwrap();
    id
}

/// A husk holding `comments/<name>` with `content`, at tasks-root-relative
/// `at`. What a path composed from a task's id leaves behind.
fn husk_with_log(root: &crate::fs::RootFs, at: &str, name: &str, content: &str) -> PathBuf {
    let husk = root.join(TASKS_REL).join(at);
    std::fs::create_dir_all(husk.join(PROPOSALS_DIR)).unwrap();
    std::fs::write(husk.join(PROPOSALS_DIR).join(name), content).unwrap();
    husk
}

/// A project holding one tasks folder `UI` and one task filed in it.
fn project_with_filed_task() -> (TempDir, String) {
    let dir = project();
    let id = {
        let root = &crate::fs::RootFs::for_root(dir.path());
        create_tasks_folder_impl(root, "", "UI").unwrap();
        create_task_impl(root, Some("spec"), Some("UI")).unwrap().task.id
    };
    (dir, id)
}

mod concurrency;
mod contents;
mod creation;
mod deletion;
mod github_shadow;
mod prompt;
mod prompt_activity;
mod registry;
mod resolution;
mod root_organisation;
mod search;
mod sequence;
mod statistics_log;
mod status_rename;
mod storage;
mod template;
mod validation;
