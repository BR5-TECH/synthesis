//! `update_pull_request` and `comment_on_pull_request`.

use super::*;

// PRT-FR-IUOR: only the given fields change, and `ready` ends a draft alone.
#[test]
fn an_update_changes_the_given_fields() {
    let world = world();
    let updated = done(&world, UPDATE_TOOL, json!({ "title": " New ", "ready": true }));
    assert_eq!(updated["number"], 7);
    assert_eq!(world.changes(), ["PATCH /repos/acme/app/pulls/7"]);
    assert_eq!(held(&world.sent)[0], json!({ "title": "New" }));

    let mut draft = pull(7, "feat/one");
    draft["draft"] = json!(true);
    world.get("/pulls/7", draft);
    done(&world, UPDATE_TOOL, json!({ "ready": true }));
    assert_eq!(world.changes()[1..], ["GRAPHQL ready"]);
    assert_eq!(held(&world.sent)[1], json!({ "id": "PR_7" }));

    // An empty description is a description.
    done(&world, UPDATE_TOOL, json!({ "body": "" }));
    assert_eq!(held(&world.sent)[2], json!({ "body": "" }));
}

// PRT-FR-YUIE: a pull request that is not open is not changed.
#[test]
fn a_closed_pull_request_is_not_changed() {
    let world = world();
    let mut closed = pull(7, "feat/one");
    closed["state"] = json!("closed");
    world.get("/pulls/7", closed);
    let text = refused(&world, UPDATE_TOOL, json!({ "number": 7, "title": "a" }));
    assert!(text.contains("is closed"), "{text}");
    assert!(world.changes().is_empty());
}

// PRT-FR-DSMJ: a comment goes to the conversation of the pull request.
#[test]
fn a_comment_goes_to_the_pull_request() {
    let world = world();
    let answer = done(&world, COMMENT_TOOL, json!({ "body": "Done." }));
    assert_eq!((&answer["id"], &answer["number"]), (&json!(900), &json!(7)));
    assert_eq!(world.changes(), ["POST /repos/acme/app/issues/7/comments"]);
}

// PRT-FR-JOPI: a run writes to the pull request of its own branch alone, also
// where a fork has a branch of that name. It can read the state of each one, with
// no title of other people (PRT-FR-JKWP).
#[test]
fn a_run_writes_to_its_own_pull_request_alone() {
    let world = world();
    let mut fork = pull(9, "feat/one");
    fork["head"]["repo"]["full_name"] = json!("eve/app");
    for (number, other) in [(8, pull(8, "feat/two")), (9, fork)] {
        world.get(&format!("/pulls/{number}"), other);
        world.get(&format!("/pulls/{number}/reviews"), json!([]));
        for (tool, arguments) in [
            (UPDATE_TOOL, json!({ "number": number, "title": "a" })),
            (COMMENT_TOOL, json!({ "number": number, "body": "a" })),
        ] {
            let text = refused(&world, tool, arguments);
            assert!(text.contains("not the one of your branch"), "{text}");
        }
        let state = done(&world, GET_TOOL, json!({ "number": number }));
        assert_eq!((&state["number"], state.get("title")), (&json!(number), None));
    }
    assert!(world.changes().is_empty());
}

// PRT-FR-IUOR, PRT-FR-TLUW: GitHub does not let each App end a draft. The agent
// learns what the author can do, and that its other change was made.
#[test]
fn an_app_that_cannot_mark_ready_says_so() {
    let world = world();
    let mut draft = pull(7, "feat/one");
    draft["draft"] = json!(true);
    world.get("/pulls/7", draft);
    let no = || Err(GithubWriteFailure::Invalid("Resource not accessible by integration".into()));
    *held(&world.writes) = vec![Ok(json!({})), no(), no()];
    let text = refused(&world, UPDATE_TOOL, json!({ "title": "New", "ready": true }));
    assert!(text.contains("write access to Contents") && text.contains("were changed"), "{text}");
    let text = refused(&world, UPDATE_TOOL, json!({ "ready": true }));
    assert!(!text.contains("were changed"), "{text}");
    *held(&world.writes) = vec![Err(GithubWriteFailure::Invalid("Head is locked".into()))];
    let text = refused(&world, UPDATE_TOOL, json!({ "ready": true }));
    assert!(text.contains("Head is locked") && !text.contains("Contents"), "{text}");
}
