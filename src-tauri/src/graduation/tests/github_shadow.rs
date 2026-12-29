//! A GitHub-shadow task graduates like any other task (GSU-FR-TTAY,
//! GRD-FR-JGEC, and `DRS-task-storage.md` DRS-FR-JYIO).

use super::*;

impl Fixture {
    /// A GitHub-shadow task in the project, as a claim creates it.
    pub(super) fn shadow_task(&self, title: &str, body: &str) -> String {
        let access = self.app.state::<crate::fs::FsAccessState>().get().expect("an instance");
        let root = crate::fs::RootFs::new(self.root(), access);
        let link = crate::tasks::GithubIssueLink {
            repository_host: "github.com".into(),
            repository_owner: "acme".into(),
            repository_name: "widgets".into(),
            issue_number: 4,
            issue_url: "https://github.com/acme/widgets/issues/4".into(),
            project_node_id: "PVT_1".into(),
            claim_state: crate::tasks::GithubClaimState::Claimed,
        };
        crate::tasks::create_github_shadow_task(&root, title, body, link)
            .expect("a shadow task")
            .task
            .id
    }

    fn resolved_status(&self, task_id: &str) -> crate::tasks::TaskStatus {
        let access = self.app.state::<crate::fs::FsAccessState>().get().expect("an instance");
        let root = crate::fs::RootFs::new(self.root(), access);
        let mut record = crate::tasks::task_record(&root, task_id).expect("the record");
        crate::tasks::resolve_graduated_status(&self.app, &mut record);
        record.status
    }
}

/// GSU-FR-TTAY / DRS-FR-JYIO: a shadow task is admitted on the terms of any
/// other task, its prompt is captured whole, and a refused start leaves it
/// `github_shadow` with nothing changed.
#[test]
fn a_shadow_task_is_admitted_to_graduation() {
    let fx = Fixture::new();
    fx.allow_execution();
    let stream = fx.stream("editor");
    let task = fx.shadow_task("Fix the login page", "Make the login page load.\n");

    // A refused start: the stream does not exist.
    let refused = crate::graduation::start_graduation(
        fx.app.clone(),
        task.clone(),
        "no-such-stream".into(),
        StandingWork::Keep,
        None,
        None,
        Default::default(),
    );
    assert!(refused.is_err());
    assert_eq!(fx.resolved_status(&task), crate::tasks::TaskStatus::GithubShadow);
    let queue = crate::graduation::list_graduation_queue(fx.app.clone(), Default::default())
        .expect("the queue");
    assert!(queue.runs.is_empty(), "a refused start made no run");

    fx.hold_stream(&stream.id);
    let run = crate::graduation::start_graduation(
        fx.app.clone(),
        task.clone(),
        stream.id.clone(),
        StandingWork::Keep,
        None,
        None,
        Default::default(),
    )
    .expect("a shadow task starts like any other");
    assert_eq!(run.input.task_id, task);
    assert_eq!(run.input.prompt, "Make the login page load.\n");
    // DRS-FR-JYIO: the graduation lock applies to it unchanged.
    assert!(crate::graduation::require_unlocked_task(&fx.app, &task).is_err());
}

/// GRD-FR-JGEC / DRS-FR-EZDB: a run of a shadow task that commits makes it
/// report `graduated`; once that run is discarded it reports `github_shadow`
/// again, never `active`.
#[test]
fn a_committed_run_makes_a_shadow_task_report_graduated() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let task = fx.shadow_task("Task", "Do it.\n");
    let mut run = fx.enqueue_for(&stream, "Do it.\n", &task);
    run.commits = vec!["abc123".into()];
    run.state = GraduationRunState::Completed;
    crate::graduation::save_run(&fx.app, &mut run).expect("saved");
    assert_eq!(fx.resolved_status(&task), crate::tasks::TaskStatus::Graduated);

    run.state = GraduationRunState::Discarded;
    crate::graduation::save_run(&fx.app, &mut run).expect("saved");
    assert_eq!(fx.resolved_status(&task), crate::tasks::TaskStatus::GithubShadow);
    // The link is untouched by the run.
    let access = fx.app.state::<crate::fs::FsAccessState>().get().expect("an instance");
    let root = crate::fs::RootFs::new(fx.root(), access);
    assert!(crate::tasks::is_github_shadow(&root, &task));
}
