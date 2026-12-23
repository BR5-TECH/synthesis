//! `create_pull_request`.

use super::*;

fn arguments() -> Value {
    json!({ "title": " Add one ", "body": "Why.\n" })
}

// PRT-FR-KDOU, PRT-FR-PKFY, PRT-FR-OSZO: the branch is pushed, then the pull
// request is created into the default base.
#[test]
fn the_branch_is_pushed_and_then_proposed() {
    let world = world();
    let created = done(&world, CREATE_TOOL, arguments());
    assert_eq!(world.changes(), ["PUSH feat/one", "POST /repos/acme/app/pulls"]);
    assert_eq!(
        held(&world.sent)[0],
        json!({
            "title": "Add one", "body": "Why.\n", "head": "feat/one", "base": "main", "draft": false,
        })
    );
    assert_eq!((&created["created"], &created["number"]), (&json!(true), &json!(7)));
    assert_eq!(created["checks"]["state"], "none");
}

// PRT-FR-OSZO: a given base and draft are used, and with no default base the
// default branch of the repository is.
#[test]
fn the_base_is_the_given_one_or_the_default_branch() {
    let world = world();
    world.get(&own_list("&base=next"), json!([]));
    done(&world, CREATE_TOOL, json!({ "title": "a", "body": "", "base": "next", "draft": true }));
    let sent = held(&world.sent)[0].clone();
    assert_eq!((&sent["base"], &sent["draft"]), (&json!("next"), &json!(true)));

    world.get("", json!({ "default_branch": "next" }));
    let tools = tools_with(&world, Binding { default_base: None, ..binding(Access::Full) });
    assert!(matches!(answer(&tools, CREATE_TOOL, arguments()), ToolAnswer::Data(_)));
    assert_eq!(held(&world.sent)[1]["base"], "next");
}

// PRT-FR-HUQI: an open pull request of the branch and the base is the answer.
// New commits are still pushed.
#[test]
fn an_existing_pull_request_is_the_answer() {
    let world = world();
    let fork = json!({ "ref": "feat/one", "repo": { "full_name": "eve/app" } });
    let mut other = pull(6, "feat/one");
    other["head"] = fork;
    world.get(&own_list("&base=main"), json!([other, pull(7, "feat/one")]));
    let found = done(&world, CREATE_TOOL, arguments());
    assert_eq!((&found["created"], &found["number"]), (&json!(false), &json!(7)));
    assert_eq!(world.changes(), ["PUSH feat/one"]);

    *held(&world.facts) =
        Some(BranchFacts { ahead_of_base: true, unpushed: false, is_default: false });
    done(&world, CREATE_TOOL, arguments());
    assert_eq!(world.changes(), ["PUSH feat/one"]);
}

// PRT-FR-HTKJ: nothing to propose pushes nothing and creates nothing.
#[test]
fn a_branch_with_nothing_new_is_refused() {
    let world = world();
    *held(&world.facts) =
        Some(BranchFacts { ahead_of_base: false, unpushed: true, is_default: false });
    let text = refused(&world, CREATE_TOOL, arguments());
    assert!(text.contains("not committed"), "{text}");
    *held(&world.facts) = None;
    held(&world.seen).clear();
    let text =
        refused(&world, CREATE_TOOL, json!({ "title": "a", "body": "", "base": "feat/one" }));
    assert!(text.contains("nothing to propose"), "{text}");
    assert!(held(&world.seen).is_empty());
}

// PRT-FR-FMHV: the default branch is never pushed or proposed, whatever the base.
#[test]
fn the_default_branch_is_not_proposed() {
    let world = world();
    *held(&world.facts) =
        Some(BranchFacts { ahead_of_base: true, unpushed: true, is_default: true });
    let text = refused(&world, CREATE_TOOL, json!({ "title": "a", "body": "", "base": "release" }));
    assert!(text.contains("default branch"), "{text}");
    assert!(held(&world.seen).is_empty());
}

// PRT-FR-HUQI: the open pull requests are read before the push, so a failed
// read pushes nothing.
#[test]
fn a_failed_read_of_the_open_ones_pushes_nothing() {
    let world = world();
    world.fail(&own_list("&base=main"), GithubFailure::Unreachable);
    refused(&world, CREATE_TOOL, arguments());
    assert!(world.changes().is_empty());
}

// PRT-FR-KDOU: a failed push creates no pull request.
#[test]
fn a_failed_push_creates_nothing() {
    let world = world();
    *held(&world.push) = Some("non_fast_forward: https://x".into());
    let text = refused(&world, CREATE_TOOL, arguments());
    assert!(text.contains("(non_fast_forward)") && !text.contains("https"), "{text}");
    assert_eq!(world.changes(), ["PUSH feat/one"]);
}

// PRT-FR-TLUW: the reason of GitHub reaches the agent, and a lost answer says
// that the change can exist.
#[test]
fn a_refused_create_gives_the_reason() {
    let world = world();
    *held(&world.writes) = vec![
        Err(GithubWriteFailure::Invalid("No commits between main and feat/one".into())),
        Err(GithubWriteFailure::Unreachable),
        Err(GithubWriteFailure::Rejected),
        // PRT-FR-MZPP
        Err(GithubWriteFailure::RateLimited(4_000_000_000)),
    ];
    for part in [
        "No commits between",
        "not known if the change was made",
        "GitHub App helper",
        "until 2096-10-02T07:06:40Z",
    ] {
        let text = refused(&world, CREATE_TOOL, arguments());
        assert!(text.contains(part), "{text}");
    }
}

// PRT-FR-PKFY: a created pull request whose state cannot be read is named, so
// the agent does not create it again.
#[test]
fn a_created_pull_request_is_named_when_its_state_is_lost() {
    let world = world();
    world.fail("/pulls/7", GithubFailure::Unreachable);
    let text = refused(&world, CREATE_TOOL, arguments());
    assert!(text.contains("Pull request 7 was created"), "{text}");
}
