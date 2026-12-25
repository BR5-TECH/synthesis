//! The tests of Reconcile (`RCN-reconcile.md`) on an open project with a Flow
//! plan, with the fake seam of the orchestrator. The test roster has no
//! agent, so each reconcile turn is refused with `slot_agent_unavailable`; a
//! test that needs a running pass sets it in the state.

use std::collections::BTreeMap;

use super::model::{sort_findings, Evidence, RunningPass};
use super::*;
use crate::agent_conversations::AgentTurnState;
use crate::comments::{DiscussionTarget, FactorySelection, FactorySurface};
use crate::delivery::github::tests::fake::{listen, Harness};
use crate::factory::orchestrator::store::{self as fstore, Approval};
use crate::factory::orchestrator::tests_fake::{flow_harness, FakeEffects, FLOW};
use crate::logging::{LogFilter, LogLevel, BUFFER};

const HLD: &str = "# HLD\n\n### Sign in\n\n#### A-1 Login.\n\nThe user signs in with a token.\n";

/// The plan of the tests, with `t1` citing `A-1` and the defect `d1` citing
/// nothing. `t2` cites `A-1` through its feature (FDL-FR-LKBF).
fn harness() -> Harness {
    let h = flow_harness();
    let mut plan = crate::factory::orchestrator::tests_fake::plan_body();
    plan["items"][2]["hld"] = serde_json::json!(["A-1"]);
    h.write(FLOW, &plan.to_string());
    h.write("docs/HLD.md", HLD);
    h
}

fn state(h: &Harness) -> model::ReconcileFile {
    load(&home(&h.handle()).unwrap()).unwrap()
}

fn kinds(found: &[Finding]) -> Vec<FindingKind> {
    found.iter().map(|f| f.kind).collect()
}

/// Approve `item` with an HLD hash that no longer matches the HLD.
fn approve_with_old_hash(h: &Harness, item: &str) {
    let home = fstore::home(&h.handle()).unwrap();
    fstore::update(&home, |s| {
        s.approvals.push(Approval {
            item_id: item.into(),
            fingerprint: "fp".into(),
            hld_hashes: BTreeMap::from([("A-1".to_string(), "old".to_string())]),
            at: "2026-01-01T00:00:00Z".into(),
        });
        Ok(())
    })
    .unwrap();
}

// RCN-FR-EBQW, RCN-FR-FUYK: a completed merge is a pending merge, kept in the
// Factory folder of the machine and not in the project.
#[test]
fn a_merge_is_pending_in_the_factory_state() {
    let h = harness();
    add_pending_merge(&h.handle(), &BUFFER, "t1");
    add_pending_merge(&h.handle(), &BUFFER, "t1");
    let s = state(&h);
    assert_eq!(s.pending.iter().map(|p| p.item_id.as_str()).collect::<Vec<_>>(), ["t1"]);
    assert!(home(&h.handle()).unwrap().dir.path().join("reconcile.json").is_file());
    assert!(!h.dir.path().join("reconcile.json").exists());
}

// RCN-FR-EEIF, RCN-FR-NERN, RCN-FR-UJVB, RCN-FR-MUTP, RCN-FR-SSRC: a pass
// makes the deterministic findings, posts the request in the reconcile
// discussion, and, where the turn is refused, ends with them alone and keeps
// the merges pending. A second pass adds no second finding.
#[test]
fn a_pass_makes_deterministic_findings_and_keeps_merges_on_refusal() {
    let h = harness();
    let fx = FakeEffects::default();
    approve_with_old_hash(&h, "t1");
    assert!(!start_impl(&h.handle(), &BUFFER, &fx).unwrap().started);
    add_pending_merge(&h.handle(), &BUFFER, "t1");
    add_pending_merge(&h.handle(), &BUFFER, "d1");
    assert!(start_impl(&h.handle(), &BUFFER, &fx).unwrap().started);
    let found = list_impl(&h.handle(), &BUFFER).unwrap().findings;
    assert_eq!(kinds(&found), [FindingKind::OffHld, FindingKind::ChangedSincePlanned]);
    assert_eq!(found[0].item_ids, ["d1"]);
    assert_eq!(found[1].feature_id.as_deref(), Some("A-1"));
    assert_eq!(found[1].item_ids, ["t1"]);
    let s = state(&h);
    assert!(s.pass.is_none());
    assert_eq!(s.pending.len(), 2);
    let thread = crate::comments::find_open_factory_discussion(
        &h.machine_store(),
        FactorySurface::Reconcile,
        None,
    )
    .expect("the reconcile discussion");
    assert!(thread
        .comments
        .iter()
        .any(|c| c.body.contains("t1 (T1)") && c.body.contains("d1 (D1)")));
    assert!(start_impl(&h.handle(), &BUFFER, &fx).unwrap().started);
    assert_eq!(list_impl(&h.handle(), &BUFFER).unwrap().findings.len(), 2);
}

/// Put a running pass over the pending merges, with the turn `turn`.
fn running(h: &Harness, turn: &str) {
    update(&home(&h.handle()).unwrap(), |s| {
        s.pass = Some(RunningPass {
            item_ids: s.pending.iter().map(|p| p.item_id.clone()).collect(),
            turn_id: Some(turn.into()),
            started_at: crate::notes::now_rfc3339_millis(),
        });
        Ok(())
    })
    .unwrap();
}

// RCN-FR-OKWL, RCN-FR-SSRC, RCN-FR-EEIF: a delivered turn counts each item with
// no `off_hld` finding as in sync, makes no finding of it, and clears its
// merges; a merge added during the pass stays for the next pass. A finding of
// an older state file that says `in_sync` is not listed.
#[test]
fn a_delivered_turn_ends_the_pass_and_counts_what_is_in_sync() {
    let h = harness();
    add_pending_merge(&h.handle(), &BUFFER, "t1");
    add_pending_merge(&h.handle(), &BUFFER, "t2");
    running(&h, "turn-1");
    // A merge after the start of the pass.
    update(&home(&h.handle()).unwrap(), |s| {
        s.pending.push(model::PendingMerge {
            item_id: "d1".into(),
            merged_at: "2999-01-01T00:00:00.000Z".into(),
        });
        Ok(())
    })
    .unwrap();
    update(&home(&h.handle()).unwrap(), |s| {
        s.findings.extend(model::deterministic_findings(&[model::MergedItem {
            item_id: "t2".into(),
            merged_at: "2026-01-01T00:00:00Z".into(),
            ..Default::default()
        }]));
        Ok(())
    })
    .unwrap();
    on_turn_ended(&h.handle(), "another-turn", AgentTurnState::Delivered, true);
    assert!(state(&h).pass.is_some());
    on_turn_ended(&h.handle(), "turn-1", AgentTurnState::Delivered, true);
    let s = state(&h);
    assert!(s.pass.is_none());
    assert_eq!(s.pending.iter().map(|p| p.item_id.as_str()).collect::<Vec<_>>(), ["d1"]);
    let found = list_impl(&h.handle(), &BUFFER).unwrap();
    assert_eq!((kinds(&found.findings), found.in_sync), (vec![FindingKind::OffHld], 1));
    update(&home(&h.handle()).unwrap(), |s| {
        let old = model::StoredFinding { kind: FindingKind::InSync, ..s.findings[0].clone() };
        s.findings.push(old);
        Ok(())
    })
    .unwrap();
    assert_eq!(list_impl(&h.handle(), &BUFFER).unwrap(), found);
}

// RCN-FR-SSRC: a failed or cancelled turn keeps the merges and counts nothing.
#[test]
fn a_failed_turn_keeps_the_merges() {
    let h = harness();
    add_pending_merge(&h.handle(), &BUFFER, "t1");
    running(&h, "turn-2");
    on_turn_ended(&h.handle(), "turn-2", AgentTurnState::Failed, true);
    let s = state(&h);
    assert!(s.pass.is_none());
    assert_eq!(s.pending.len(), 1);
    let found = list_impl(&h.handle(), &BUFFER).unwrap();
    assert!(found.findings.is_empty() && found.in_sync == 0);
}

// RCN-FR-OMRR, RCN-FR-BAEO, RCN-FR-YMXX: a dismiss closes the finding and
// emits the event; a dismissed `changed_since_planned` finding records an HLD
// review of its items; an unknown id is `finding_not_found`.
#[test]
fn dismiss_closes_findings_and_records_the_review() {
    let h = harness();
    let fx = FakeEffects::default();
    approve_with_old_hash(&h, "t1");
    add_pending_merge(&h.handle(), &BUFFER, "t1");
    add_pending_merge(&h.handle(), &BUFFER, "d1");
    start_impl(&h.handle(), &BUFFER, &fx).unwrap();
    let seen = listen(&h.handle(), RECONCILE_FINDINGS_CHANGED);
    let found = list_impl(&h.handle(), &BUFFER).unwrap().findings;
    let left = dismiss_impl(&h.handle(), &BUFFER, &fx, &found[1].id).unwrap();
    assert_eq!(kinds(&left), [FindingKind::OffHld]);
    let store = fstore::load(&fstore::home(&h.handle()).unwrap()).unwrap();
    assert!(store.reviews.iter().any(|r| r.item_id == "t1"));
    assert_eq!(store.approval("t1").unwrap().fingerprint, "fp");
    let left = dismiss_impl(&h.handle(), &BUFFER, &fx, &found[0].id).unwrap();
    assert!(left.is_empty());
    assert_eq!(
        dismiss_impl(&h.handle(), &BUFFER, &fx, &found[0].id).unwrap_err().code,
        ERR_FINDING_NOT_FOUND
    );
    let payloads = seen.lock().unwrap().clone();
    assert_eq!(
        payloads.last().unwrap(),
        &serde_json::json!({ "open": 0, "running": false }).to_string()
    );
}

// RCN-FR-RXQO, RCN-FR-MYZI, RCN-FR-OMRR, PPC-FR-FVNI: a proposal of the
// reconcile turn on the HLD file is an `hld_hunk` finding that names its
// feature. It is open while the proposal waits, and it is not dismissable.
#[test]
fn an_hld_proposal_is_an_open_hld_hunk_finding() {
    let h = harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    add_pending_merge(&app, &BUFFER, "t1");
    running(&h, "turn-3");
    // PPC-FR-06: the HLD file is a project document.
    h.write(
        ".synthesis/library.toml",
        "[assignments.\"docs/HLD.md\"]\ntype = \"doc\"\nscope = \"file\"\n",
    );
    let target = DiscussionTarget::Factory { surface: FactorySurface::Reconcile, subject: None };
    let thread = crate::factory::discussions::open_impl(&app, &BUFFER, &target).unwrap();
    let agent = crate::comments::Participant::Agent {
        agent_id: "a1".into(),
        handle: "arch".into(),
        model: None,
        title: None,
    };
    let recorded = crate::prompt_proposals::record_prompt_proposal(
        &app,
        &h.root(),
        &h.machine_store(),
        crate::prompt_proposals::NewPromptProposal {
            artifact_id: "docs/HLD.md",
            change: crate::prompt_proposals::ProposedChange::Content(
                &HLD.replace("a token", "a passkey"),
            ),
            rationale: "The run built passkeys. <spoken>The HLD says tokens.</spoken>",
            agent: &agent,
            thread_id: &thread.id,
        },
    )
    .unwrap_or_else(|e| panic!("not recorded: {e:?}"));
    note_hld_proposal(&app, &recorded.id, "docs/HLD.md");
    note_hld_proposal(&app, &recorded.id, "docs/HLD.md");
    let found = list_impl(&app, &BUFFER).unwrap().findings;
    assert_eq!(kinds(&found), [FindingKind::HldHunk]);
    assert_eq!(found[0].feature_id.as_deref(), Some("A-1"));
    assert_eq!(found[0].item_ids, ["t1"]);
    assert_eq!(found[0].proposal_ref.as_ref().unwrap().path, "docs/HLD.md");
    assert_eq!(
        dismiss_impl(&app, &BUFFER, &fx, &found[0].id).unwrap_err().code,
        ERR_NOT_DISMISSABLE
    );
    let after = crate::comments::list_discussions_in(&h.machine_store(), &target).remove(0);
    assert!(after.comments.iter().any(|c| c.body.contains("The run built passkeys")));
}

// RCN-FR-GKGH: the order is by kind, then by the time of the merge, newest
// first.
#[test]
fn findings_are_ordered_by_kind_then_newest_merge() {
    let finding = |id: &str, kind, at: &str| Finding {
        id: id.into(),
        kind,
        feature_id: None,
        item_ids: Vec::new(),
        evidence: Evidence {
            commits: Vec::new(),
            run_id: None,
            has_proof: false,
            answers: Vec::new(),
        },
        proposal_ref: None,
        merged_at: at.into(),
    };
    let mut list = vec![
        finding("b", FindingKind::OffHld, "2026-01-01T00:00:00Z"),
        finding("c", FindingKind::OffHld, "2026-01-02T00:00:00Z"),
        finding("d", FindingKind::ChangedSincePlanned, "2026-01-01T00:00:00Z"),
        finding("e", FindingKind::HldHunk, "2026-01-01T00:00:00Z"),
    ];
    sort_findings(&mut list);
    assert_eq!(list.iter().map(|f| f.id.as_str()).collect::<String>(), "ecbd");
}

// RCN-FR-TQFI, FDS-FR-SOHD: the reconcile surface sees the merged items of
// the running pass and the findings.
#[test]
fn the_reconcile_surface_sees_the_pass_and_the_findings() {
    let h = harness();
    let fx = FakeEffects::default();
    add_pending_merge(&h.handle(), &BUFFER, "d1");
    start_impl(&h.handle(), &BUFFER, &fx).unwrap();
    running(&h, "turn-4");
    let app = h.handle();
    let reader = crate::factory::discussions::sees::Reader::new(&app, &fx);
    let entries = crate::factory::discussions::sees::assemble(
        &reader,
        FactorySurface::Reconcile,
        None,
        &FactorySelection::default(),
    );
    let kinds: Vec<&str> = entries.iter().map(|a| a.entry.kind).collect();
    assert_eq!(kinds, ["item", "finding", "isolation"]);
}

// RCN-FR-VKUG, RCN-FR-SAWR: Reconcile writes no plan, and each operation logs
// the counts of the findings and no item name.
#[test]
fn reconcile_writes_no_plan_and_logs_counts() {
    static LOG: crate::logging::LogBuffer = crate::logging::LogBuffer::new();
    let h = Harness::with_buffer(&LOG);
    h.write(FLOW, &crate::factory::orchestrator::tests_fake::plan_body().to_string());
    h.save_delivery_settings(&crate::delivery::settings::DeliverySettings {
        source: crate::delivery::settings::DeliverySourceChoice::File { flow_id: FLOW.into() },
        ..Default::default()
    });
    let fx = FakeEffects::default();
    let plan = h.read(FLOW);
    add_pending_merge(&h.handle(), &LOG, "t1");
    start_impl(&h.handle(), &LOG, &fx).unwrap();
    list_impl(&h.handle(), &LOG).unwrap();
    assert_eq!(h.read(FLOW), plan);
    let page = LOG
        .query(&LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() }, None, 1000)
        .unwrap();
    let text = serde_json::to_string(&page.records).unwrap();
    assert!(!text.contains("Secret feature") && !text.contains("\"T1\""), "{text}");
    assert!(page.records.iter().any(|r| r.message == "factory operation done"
        && r.fields.get("operation").and_then(|v| v.as_str()) == Some("list_reconcile_findings")
        && r.fields.contains_key("off_hld")));
}

// RCN-FR-SSRC: a reconcile turn that ends before its id is stored still ends
// the pass; a turn of another surface does not.
#[test]
fn a_turn_that_ends_before_its_id_is_stored_ends_the_pass() {
    let h = harness();
    add_pending_merge(&h.handle(), &BUFFER, "t1");
    update(&home(&h.handle()).unwrap(), |s| {
        s.pass = Some(RunningPass {
            item_ids: vec!["t1".into()],
            turn_id: None,
            started_at: crate::notes::now_rfc3339_millis(),
        });
        Ok(())
    })
    .unwrap();
    on_turn_ended(&h.handle(), "floor-turn", AgentTurnState::Failed, false);
    assert!(state(&h).pass.is_some());
    on_turn_ended(&h.handle(), "early", AgentTurnState::Failed, true);
    assert!(state(&h).pass.is_none());
    assert_eq!(state(&h).pending.len(), 1);
}
