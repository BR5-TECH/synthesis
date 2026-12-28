//! Tests for `DST-task-search-tool.md`.
//!
//! The group-wide claims of `TLC-tool-conventions.md` — the definition being
//! fixed, the refusal shapes, the log record's fields — are swept over every
//! tool at once in `../tests.rs`. What is here is this tool's own behaviour:
//! what it searches, what it refuses to search, and what it drops.

use rig::tool::PortableTool;
use tauri::Manager;

use super::*;
use crate::logging::{Domain, LogBuffer, LogFilter, LogLevel};
use crate::tasks::{TaskStatus, ERR_NOT_SINGLE_FILE};
use crate::tools::tests::{agent_session, block_on};

mod contract;
mod dropped_hits;
mod limits;
mod posture;
mod refusals;
mod resolving;
mod searched;

// ---------------------------------------------------------------------------
// Fixture
// ---------------------------------------------------------------------------

/// A mounted project with an agent session over it, plus the tasks a test
/// seeds into it.
///
/// Tasks live outside what the project scan surfaces (ASC-FR-09), so the
/// tasks index is fed from `crate::tasks`' own channel rather than from the
/// watcher (BMI-FR-19). A test that writes a prompt therefore re-runs a pass
/// through [`TaskFixture::reindex`] to stand in for it.
struct TaskFixture {
    fixture: crate::tools::tests::Fixture,
    session: String,
    stored: crate::fs::RootFs,
    _store: tempfile::TempDir,
}

impl TaskFixture {
    fn new() -> Self {
        let fixture = crate::tools::tests::empty_project();
        // SBS-FR-NDTZ: in a store that the agent session does not reach.
        let (stored, store) = crate::tools::tests::mount_with_store(&fixture.app);
        let session = agent_session(&fixture.app, stored.path(), "task-search");
        TaskFixture { fixture, session, stored, _store: store }
    }

    fn root(&self) -> crate::fs::RootFs {
        self.stored.clone()
    }

    /// Create a task holding `body`, and return its id.
    fn task(&self, name: &str, body: &str) -> String {
        let root = self.root();
        let created =
            crate::tasks::create_task_at_root(&root, Some(name)).expect("the scaffold completes");
        let id = created.task.id.clone();
        let prompt = created.task.prompt_path.clone().expect("a created task holds its prompt");
        crate::tasks::save_task_file_impl(&root, &id, &prompt, body).expect("the prompt writes");
        id
    }

    fn archive(&self, id: &str) {
        crate::tasks::set_task_status_impl(&self.root(), id, TaskStatus::Archived)
            .expect("the status writes");
    }

    fn reindex(&self) {
        self.fixture.reindex();
    }

    fn tool(&self) -> TaskSearchTool<tauri::test::MockRuntime> {
        TaskSearchTool::new(self.fixture.handle(), self.session.clone())
    }

    fn logged(&self, buffer: &'static LogBuffer) -> TaskSearchTool<tauri::test::MockRuntime> {
        TaskSearchTool::with_buffer(self.fixture.handle(), self.session.clone(), buffer)
    }

    fn search(&self, query: &str, limit: Option<i64>) -> Vec<TaskSearchMatch> {
        block_on(self.tool().call(TaskSearchArgs { query: query.into(), limit }))
            .expect("the call succeeds")
            .tasks
    }
}

/// Seed a task with a second file in `files/`, which is what DRS-FR-11 forbids
/// and DRS-FR-15 reports (DST-FR-13).
fn make_inconsistent(fixture: &TaskFixture, id: &str) {
    let dir = crate::tasks::task_dir(&fixture.root(), id).expect("the task resolves");
    std::fs::write(dir.join("files").join("intruder.md"), "# second\n").expect("the write lands");
}
