//! GitHub-shadow tasks (DRS-FR-INCJ, DRS-FR-WFLY, DRS-FR-XDWS,
//! DRS-FR-QPSC, DRS-FR-JYIO, DRS-FR-EZDB).

use super::*;

fn link(number: u64) -> GithubIssueLink {
    GithubIssueLink {
        repository_host: "github.com".into(),
        repository_owner: "acme".into(),
        repository_name: "widgets".into(),
        issue_number: number,
        issue_url: format!("https://github.com/acme/widgets/issues/{number}"),
        project_node_id: "PVT_1".into(),
        claim_state: GithubClaimState::Claimed,
    }
}

fn shadow(root: &crate::fs::RootFs, title: &str, number: u64) -> TaskCreated {
    create_github_shadow_task(root, title, "Line one\nLine two\n", link(number)).unwrap()
}

/// Every file under the tasks root with its bytes, so a refusal can be shown
/// to have changed nothing.
fn tasks_tree(dir: &TempDir) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    fn walk(path: &std::path::Path, out: &mut Vec<(std::path::PathBuf, Vec<u8>)>) {
        let Ok(entries) = std::fs::read_dir(path) else { return };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push((p.clone(), std::fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(&dir.path().join(".synthesis/drafts"), &mut out);
    out.sort();
    out
}

/// DRS-FR-INCJ: the task is created at the tasks root with status
/// `github_shadow`, the given name, the link in its record, and the prompt
/// normalised to the project's line endings — without the template.
#[test]
fn a_shadow_task_is_created_at_the_root_with_its_link_and_no_template() {
    let dir = project();
    let root = &crate::fs::RootFs::for_root(dir.path());
    project_settings::save_project_config_to(
        root,
        project_settings::ProjectConfig {
            line_endings: project_settings::LineEndings::Crlf,
            task_template: Some("# Template\n".to_string()),
            ..Default::default()
        },
    )
    .unwrap();
    create_tasks_folder_impl(root, "", "UI").unwrap();

    let created = shadow(root, "Fix the login page", 4);
    assert_eq!(created.task.name, "Fix the login page");
    assert_eq!(created.task.status, TaskStatus::GithubShadow);
    assert_eq!(created.task.github_issue, Some(link(4)));
    assert_eq!(folder_of(root, &created.task.id), "");
    let body = std::fs::read_to_string(
        task_dir(root, &created.task.id).unwrap().join(FILES_DIR).join(&created.file),
    )
    .unwrap();
    assert_eq!(body, "Line one\r\nLine two\r\n");
    assert!(!body.contains("Template"));

    // A title with no text takes the default name; a very long one is cut.
    let blank = shadow(root, "   ", 5);
    assert!(blank.task.name.starts_with("Untitled"));
    let long = shadow(root, &"x".repeat(400), 6);
    assert!(long.task.name.len() <= 200);
}

/// DRS-FR-WFLY: `github_shadow` is set by creation alone. `set_task_status`
/// cannot set it, and cannot move a shadow task out of it.
#[test]
fn the_shadow_status_is_set_by_creation_alone() {
    let dir = project();
    let root = &crate::fs::RootFs::for_root(dir.path());
    let ordinary = task(root, "d");
    assert_eq!(
        set_task_status_impl(root, &ordinary, TaskStatus::GithubShadow),
        Err(ERR_STATUS_NOT_SETTABLE.to_string())
    );
    let created = shadow(root, "Task", 1);
    for status in [TaskStatus::Active, TaskStatus::Archived] {
        assert_eq!(
            set_task_status_impl(root, &created.task.id, status),
            Err(ERR_GITHUB_SHADOW.to_string())
        );
    }
    assert_eq!(serde_json::to_value(TaskStatus::GithubShadow).unwrap(), "github_shadow");
    // The stored value reads back as itself.
    assert_eq!(read_record(root, &created.task.id).unwrap().status, TaskStatus::GithubShadow);
}

/// DRS-FR-XDWS: the link is reported by `list_tasks`, `open_task`, and
/// `task_record`, on the wire as `githubIssue`, and survives graduation.
#[test]
fn the_link_is_reported_everywhere_and_never_removed() {
    let dir = project();
    let root = &crate::fs::RootFs::for_root(dir.path());
    let created = shadow(root, "Task", 3);
    let ordinary = task(root, "d");

    let row = listed(root).into_iter().find(|d| d.id == created.task.id).unwrap();
    assert_eq!(row.github_issue, Some(link(3)));
    assert_eq!(open_task_impl(root, &created.task.id).unwrap().github_issue, Some(link(3)));
    assert_eq!(task_record(root, &created.task.id).unwrap().github_issue, Some(link(3)));

    let json = serde_json::to_value(&row).unwrap();
    assert_eq!(
        json["githubIssue"],
        serde_json::json!({
            "repositoryHost": "github.com",
            "repositoryOwner": "acme", "repositoryName": "widgets", "issueNumber": 3,
            "issueUrl": "https://github.com/acme/widgets/issues/3",
            "projectNodeId": "PVT_1", "claimState": "claimed"
        })
    );
    let plain = listed(root).into_iter().find(|d| d.id == ordinary).unwrap();
    assert!(serde_json::to_value(&plain).unwrap().get("githubIssue").is_none());

    set_task_graduated(root, &created.task.id, "run-1").unwrap();
    assert_eq!(task_record(root, &created.task.id).unwrap().github_issue, Some(link(3)));
    assert!(is_github_shadow(root, &created.task.id));
    assert!(!is_github_shadow(root, &ordinary));
}

/// DRS-FR-QPSC: a shadow task refuses a prompt write, a rename, a status
/// change, a move, and a deletion with `task_github_shadow`, and nothing on
/// disk changes.
#[test]
fn a_shadow_task_refuses_every_write_and_changes_nothing() {
    let dir = project();
    let root = &crate::fs::RootFs::for_root(dir.path());
    create_tasks_folder_impl(root, "", "UI").unwrap();
    let created = shadow(root, "Task", 1);
    let id = &created.task.id;
    let before = tasks_tree(&dir);
    let refusal = Err(ERR_GITHUB_SHADOW.to_string());

    assert_eq!(save_task_file_impl(root, id, &created.file, "new text").map(|_| ()), refusal);
    assert_eq!(rename_task_impl(root, id, "renamed").map(|_| ()), refusal);
    assert_eq!(set_task_status_impl(root, id, TaskStatus::Archived).map(|_| ()), refusal);
    assert_eq!(move_task_to_folder_impl(root, id, "UI").map(|_| ()), refusal);
    assert_eq!(delete_task_impl(root, root, id), refusal);
    assert_eq!(require_not_github_shadow(root, id), refusal);
    assert_eq!(tasks_tree(&dir), before, "nothing changed");

    // Also once it has graduated: the refusal holds whatever its status.
    set_task_graduated(root, id, "run-1").unwrap();
    assert_eq!(rename_task_impl(root, id, "renamed").map(|_| ()), refusal);

    // An ordinary task passes the guard.
    let ordinary = task(root, "d");
    assert_eq!(require_not_github_shadow(root, &ordinary), Ok(()));
    assert_eq!(require_not_github_shadow(root, "no-such-task"), Ok(()));
}

/// DRS-FR-JYIO: every read answers for a shadow task as for any other.
#[test]
fn every_read_answers_for_a_shadow_task() {
    let dir = project();
    let root = &crate::fs::RootFs::for_root(dir.path());
    let created = shadow(root, "Task", 1);
    let prompt = read_task_prompt(root, &created.task.id).unwrap();
    assert_eq!(prompt.content, "Line one\nLine two\n");
    assert_eq!(prompt.prompt_path, created.file);
    let contents = load_task_file_impl(root, &created.task.id, &created.file).unwrap();
    assert_eq!(contents.body, "Line one\nLine two\n");
    assert!(!listed(root)[0].inconsistent);
    assert_eq!(
        search_tasks_impl(root, "Line two").iter().map(|m| m.task_id.clone()).collect::<Vec<_>>(),
        vec![created.task.id.clone()]
    );
}

/// DRS-FR-EZDB: a shadow task reports `graduated` while a committed run
/// stands and `github_shadow` otherwise — never `active` — and a release keeps
/// its prompt, link, and folder.
#[test]
fn a_shadow_task_reports_graduated_or_github_shadow() {
    let dir = project();
    let root = &crate::fs::RootFs::for_root(dir.path());
    let created = shadow(root, "Task", 1);
    let id = &created.task.id;
    let mut run = crate::graduation::GraduationRun::new_for_test("g1", id, "2026-10-02T09:00:00Z");
    run.commits = vec!["abc123".into()];
    let standing =
        crate::graduation::GraduationQueue { project_key: "p".into(), runs: vec![run.clone()] };
    assert_eq!(
        resolved_shadow_status_for_test(&standing, id, TaskStatus::GithubShadow),
        TaskStatus::Graduated
    );
    // Released: the run is discarded, and the stored `graduated` reads as the
    // shadow status rather than `active`.
    set_task_graduated(root, id, "g1").unwrap();
    run.state = crate::graduation::GraduationRunState::Discarded;
    let released = crate::graduation::GraduationQueue { project_key: "p".into(), runs: vec![run] };
    assert_eq!(
        resolved_shadow_status_for_test(&released, id, TaskStatus::Graduated),
        TaskStatus::GithubShadow
    );
    // An ordinary task in the same position reads `active`.
    assert_eq!(resolved_status_for_test(&released, id, TaskStatus::Graduated), TaskStatus::Active);
    assert_eq!(task_record(root, id).unwrap().github_issue, Some(link(1)));
    assert_eq!(read_task_prompt(root, id).unwrap().content, "Line one\nLine two\n");
    assert_eq!(folder_of(root, id), "");
}
