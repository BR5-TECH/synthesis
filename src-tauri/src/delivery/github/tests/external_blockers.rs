//! GDP-FR-KIMT, GDP-FR-QGYY: a plan issue that waits for an issue outside the
//! plan, against the fake tracker.

use super::super::edits::{apply_edit_impl, GithubDeliveryEdit as E};
use super::super::*;
use super::fake::*;

const OTHER: &str = "https://github.com/acme/api/issues/9";

fn outside(repo: &str, number: u64, state: &str) -> adapter::IssueLink {
    adapter::IssueLink {
        repo: repo.into(),
        url: format!("https://github.com/acme/{repo}/issues/{number}"),
        title: "Token endpoint".into(),
        ..link(number, state)
    }
}

fn stamp(plan: &GithubDeliveryPlan, id: &str) -> String {
    plan.tracker.iter().find(|t| t.item_id == id).unwrap().updated_at.clone()
}

fn blockers(plan: &GithubDeliveryPlan, id: &str) -> Vec<String> {
    let facts = plan.tracker.iter().find(|t| t.item_id == id).unwrap();
    facts.external_blockers.iter().map(|b| b.url.clone()).collect()
}

/// GDP-FR-KIMT: the relation goes to the tracker, shows as an external blocker
/// after the edit, and goes away with the remove.
#[test]
fn an_issue_of_another_repository_blocks_a_plan_issue() {
    let h = Harness::github_plan();
    h.fake.lock().outside.push(outside("api", 9, "open"));
    let plan = load_plan_impl(&h.handle(), true).unwrap();
    let add = |url: &str, at: String| E::AddExternalBlocker {
        item_id: "issue-3".into(),
        url: url.into(),
        updated_at: at,
    };
    let plan = apply_edit_impl(&h.handle(), add(OTHER, stamp(&plan, "issue-3"))).unwrap();
    assert_eq!(blockers(&plan, "issue-3"), [OTHER]);
    let remove = E::RemoveExternalBlocker {
        item_id: "issue-3".into(),
        url: OTHER.into(),
        updated_at: stamp(&plan, "issue-3"),
    };
    let plan = apply_edit_impl(&h.handle(), remove).unwrap();
    assert!(blockers(&plan, "issue-3").is_empty());
}

/// GDP-FR-KIMT, GDP-FR-QGYY: each refusal has its code, and writes nothing.
#[test]
fn a_blocker_that_cannot_be_is_refused() {
    let h = Harness::github_plan();
    h.fake.lock().outside.push(outside("api", 10, "closed"));
    let plan = load_plan_impl(&h.handle(), true).unwrap();
    for (item, url, code) in [
        ("issue-3", "https://example.com/acme/api/issues/9", ERR_TRACKER_URL_REFUSED),
        ("issue-3", "https://github.com/acme/widgets/issues/2", ERR_ALREADY_IN_PLAN),
        ("issue-3", OTHER, ERR_TRACKER_ITEM_NOT_FOUND),
        ("issue-3", "https://github.com/acme/api/issues/10", ERR_DEPENDENCY_REFUSED),
        ("milestone-1", OTHER, ERR_MILESTONE_EDGE_UNSUPPORTED),
    ] {
        let edit = E::AddExternalBlocker {
            item_id: item.into(),
            url: url.into(),
            updated_at: stamp(&plan, item),
        };
        assert_eq!(apply_edit_impl(&h.handle(), edit).unwrap_err().code, code, "{url}");
    }
    assert!(h.fake.writes().is_empty());
}
