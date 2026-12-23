//! `get_pull_request` and `read_pull_request_comments`.

use super::*;

fn get(world: &Arc<World>) -> Value {
    done(world, GET_TOOL, json!({}))
}

// PRT-FR-ABBX: without a number, the open pull request of the branch, and a
// refusal where there is none.
#[test]
fn the_number_defaults_to_the_pull_request_of_the_branch() {
    let world = world();
    assert_eq!(get(&world)["number"], 7);
    let mut fork = pull(8, "feat/one");
    fork["head"]["repo"]["full_name"] = json!("eve/app");
    world.get(&own_list(""), json!([fork]));
    let text = refused(&world, GET_TOOL, json!({}));
    assert!(text.contains("feat/one has no open pull request"), "{text}");
    let text = refused(&world, GET_TOOL, json!({ "number": 99 }));
    assert!(text.contains("no pull request with that number"), "{text}");
}

// PRT-FR-XQDN: the state and the merge conflicts.
#[test]
fn the_status_names_the_state_and_the_conflicts() {
    let world = world();
    for (field, value, answer, expected) in [
        ("mergeable", json!(true), "mergeable", "yes"),
        ("mergeable", json!(false), "mergeable", "conflicts"),
        ("mergeable", json!(null), "mergeable", "unknown"),
        ("state", json!("closed"), "state", "closed"),
        ("merged_at", json!("2026-12-22T10:00:00Z"), "state", "merged"),
    ] {
        let mut changed = pull(7, "feat/one");
        changed[field] = value;
        world.get("/pulls/7", changed);
        assert_eq!(get(&world)[answer], expected);
    }
}

// PRT-FR-NGSI, PRT-FR-BADS: the state of all checks together. A failed check
// is not hidden by another one of the same name.
#[test]
fn the_checks_have_one_state() {
    let run = |name: &str, conclusion: &str| json!({ "name": name, "status": "completed", "conclusion": conclusion });
    let running = json!({ "name": "slow", "status": "in_progress", "conclusion": null });
    let status = |state: &str| json!({ "context": "ci", "state": state });
    let world = world();
    for (runs, statuses, expected) in [
        (vec![], vec![], "none"),
        (vec![run("a", "success"), run("b", "skipped")], vec![status("success")], "passing"),
        (vec![run("a", "success"), running.clone()], vec![], "pending"),
        (vec![], vec![status("pending")], "pending"),
        (vec![run("a", "failure"), running], vec![], "failing"),
        (vec![run("a", "failure"), run("a", "success")], vec![], "failing"),
        (vec![run("a", "timed_out")], vec![], "failing"),
        (vec![run("a", "cancelled")], vec![], "failing"),
        (vec![run("a", "action_required")], vec![], "failing"),
        (vec![run("a", "startup_failure")], vec![], "failing"),
        (vec![run("a", "stale")], vec![], "failing"),
        (vec![run("a", "neutral")], vec![], "passing"),
        (vec![], vec![status("failure")], "failing"),
        (vec![run("a", "success")], vec![status("error")], "failing"),
    ] {
        world.get("/commits/abc/check-runs", json!({ "check_runs": runs }));
        world.get("/commits/abc/status", json!({ "statuses": statuses }));
        let checks = &get(&world)["checks"];
        assert_eq!(checks["state"], expected, "{checks}");
        assert_eq!(checks["items"].as_array().unwrap().len(), runs.len() + statuses.len());
    }
}

// PRT-FR-VZFG: checks that the credential cannot read leave the rest of the
// answer, and an unreachable GitHub does not read as "no checks".
#[test]
fn unreadable_checks_leave_the_rest() {
    let world = world();
    world.fail("/commits/abc/check-runs", GithubFailure::Rejected);
    let partial = get(&world);
    assert_eq!(partial["checks"], json!({ "state": "none", "partial": true, "items": [] }));
    world.fail("/commits/abc/status", GithubFailure::NotFound);
    let status = get(&world);
    assert_eq!((&status["checks"]["state"], &status["number"]), (&json!("unavailable"), &json!(7)));
    world.fail("/commits/abc/status", GithubFailure::Unreachable);
    assert!(refused(&world, GET_TOOL, json!({})).contains("could not be reached"));

    // PRT-FR-MZPP: a limit is no refused read, and its text names the time.
    world.fail("/commits/abc/check-runs", GithubFailure::RateLimited(1_900_000_000));
    let text = refused(&world, GET_TOOL, json!({}));
    assert!(text.contains("until 2030-03-17T17:46:40Z"), "{text}");
    assert!(text.contains("continue your work"), "{text}");
}

// PRT-FR-NGSI, PRT-FR-VZFG: a failed check on a later page counts, and a list
// that is longer than the limit says so.
#[test]
fn every_page_of_the_checks_counts() {
    let runs = |count: usize, conclusion: &str| {
        let run = json!({ "name": "a", "status": "completed", "conclusion": conclusion });
        json!({ "check_runs": vec![run; count] })
    };
    let world = world();
    let page = |n: usize| format!("/commits/abc/check-runs?per_page=100&page={n}");
    world.get(&page(1), runs(100, "success"));
    world.get(&page(2), runs(1, "failure"));
    let checks = get(&world)["checks"].clone();
    assert_eq!((&checks["state"], &checks["partial"]), (&json!("failing"), &json!(false)));
    assert_eq!(checks["items"].as_array().unwrap().len(), 101);
    for n in 2..=10 {
        world.get(&page(n), runs(100, "success"));
    }
    assert_eq!(get(&world)["checks"]["partial"], true);
}

// PRT-FR-VGAQ: each reviewer once, with the newest decision.
#[test]
fn each_reviewer_has_the_newest_decision() {
    let review = |user: &str, state: &str| json!({ "user": { "login": user }, "state": state });
    let world = world();
    world.get(
        "/pulls/7/reviews",
        json!([
            review("ann", "CHANGES_REQUESTED"),
            review("bob", "APPROVED"),
            review("cy", "APPROVED"),
            review("ann", "APPROVED"),
            review("ann", "COMMENTED"),
            review("bob", "DISMISSED"),
        ]),
    );
    assert_eq!(
        get(&world)["reviews"],
        json!([
            { "reviewer": "cy", "state": "approved" },
            { "reviewer": "ann", "state": "approved" },
        ])
    );
}

// PRT-FR-AMGA: the three kinds in the order of time, with the ids of a reply.
#[test]
fn the_comments_come_in_the_order_of_time() {
    let world = world();
    let user = json!({ "login": "ann" });
    world.get(
        "/issues/7/comments",
        json!([{ "id": 1, "user": user, "created_at": "2026-01-03", "body": "c" }]),
    );
    world.get(
        "/pulls/7/reviews",
        json!([
            { "id": 2, "user": null, "submitted_at": "2026-01-01", "body": "r", "state": "APPROVED" },
            { "id": 3, "user": user, "submitted_at": "2026-01-01", "body": "", "state": "APPROVED" },
        ]),
    );
    world.get(
        "/pulls/7/comments",
        json!([{
            "id": 4, "user": user, "created_at": "2026-01-02", "body": "n",
            "path": "a.rs", "line": 3, "in_reply_to_id": 9,
        }]),
    );
    let answer = done(&world, COMMENTS_TOOL, json!({}));
    assert_eq!(answer["truncated"], false);
    assert_eq!(
        answer["items"],
        json!([
            { "id": 2, "kind": "review", "author": "ghost", "created_at": "2026-01-01", "body": "r", "review_state": "approved" },
            { "id": 4, "kind": "review_comment", "author": "ann", "created_at": "2026-01-02", "body": "n", "path": "a.rs", "line": 3, "in_reply_to": 9 },
            { "id": 1, "kind": "comment", "author": "ann", "created_at": "2026-01-03", "body": "c" },
        ])
    );
}

// PRT-FR-RBTZ: the newest items stay, and each limit says that it cut.
#[test]
fn the_limits_keep_the_newest_items() {
    let items = |count: usize, length: usize| -> Vec<Value> {
        (0..count).map(|id| json!({ "id": id, "body": "é".repeat(length) })).collect()
    };
    let (kept, cut) = status::bounded(items(100, 600));
    assert_eq!((kept.len(), cut), (100, false));
    let (kept, cut) = status::bounded(items(101, 1));
    assert_eq!((kept.len(), kept[0]["id"].clone(), cut), (100, json!(1), true));
    let (kept, cut) = status::bounded(items(20, 4_001));
    assert_eq!((kept.len(), kept[14]["id"].clone(), cut), (15, json!(19), true));
    assert_eq!(kept[0]["body"].as_str().unwrap().chars().count(), 4_000);
}
