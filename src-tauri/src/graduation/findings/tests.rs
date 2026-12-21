//! The findings ledger and the re-check of the open findings.

use super::*;

fn finding(severity: ReviewSeverity, description: &str) -> ReviewFinding {
    ReviewFinding {
        id: None,
        severity,
        description: description.to_string(),
        affected_files: vec!["src/panel.ts".to_string()],
        correction: "Fix it.".to_string(),
        kind: None,
    }
}

fn check(id: &str, status: PriorStatus, note: Option<&str>) -> PriorCheck {
    PriorCheck { id: id.to_string(), status, note: note.map(str::to_string) }
}

fn resolved(id: &str) -> PriorCheck {
    check(id, PriorStatus::Resolved, None)
}

fn unresolved(id: &str) -> PriorCheck {
    check(id, PriorStatus::Unresolved, Some("Still wrong."))
}

fn verdict(
    outcome: ReviewOutcome,
    prior_findings: Vec<PriorCheck>,
    findings: Vec<ReviewFinding>,
) -> ReviewVerdict {
    ReviewVerdict { verdict: outcome, rationale: "Why.".into(), findings, prior_findings }
}

/// A checkpoint whose review of each listed pass raised that many findings.
fn raised(passes: &[(u32, usize)]) -> GraduationCheckpoint {
    let mut checkpoint = GraduationCheckpoint::default();
    for (pass, count) in passes {
        let new = (0..*count).map(|n| finding(ReviewSeverity::Major, &format!("F{n}"))).collect();
        let mut v = verdict(ReviewOutcome::Revise, vec![], new);
        checkpoint.record_findings(*pass, &mut v, false);
    }
    checkpoint
}

fn open_ids(checkpoint: &GraduationCheckpoint) -> Vec<String> {
    checkpoint.open_findings().iter().map(|r| r.id().to_string()).collect()
}

fn mismatch(checkpoint: &GraduationCheckpoint, prior: Vec<PriorCheck>) -> PriorFindingsRefusal {
    match checkpoint.check_prior_findings(&verdict(ReviewOutcome::Revise, prior, vec![])) {
        Err(PriorRefusal::Mismatch(refusal)) => refusal,
        other => panic!("not a mismatch: {other:?}"),
    }
}

// GRL-FR-FZAB, GRL-FR-ADGD: new findings get their IDs in verdict order, open,
// and the verdict that is recorded holds the same IDs.
#[test]
fn new_findings_get_ids_in_verdict_order() {
    let mut checkpoint = GraduationCheckpoint::default();
    let new = vec![finding(ReviewSeverity::Major, "a"), finding(ReviewSeverity::Minor, "b")];
    let mut v = verdict(ReviewOutcome::Revise, vec![], new);
    checkpoint.record_findings(2, &mut v, false);
    assert_eq!(open_ids(&checkpoint), ["R2.1", "R2.2"]);
    assert_eq!(v.findings[1].id.as_deref(), Some("R2.2"));
    assert_eq!(checkpoint.findings[1].finding, v.findings[1]);
}

// GRL-FR-FZAB: a second review of one pass goes on with the numbers of that
// pass, also where the first findings are resolved.
#[test]
fn a_second_review_of_a_pass_repeats_no_id() {
    let mut checkpoint = raised(&[(1, 2)]);
    let mut v = verdict(
        ReviewOutcome::Revise,
        vec![resolved("R1.1"), resolved("R1.2")],
        vec![finding(ReviewSeverity::Major, "c")],
    );
    checkpoint.record_findings(1, &mut v, false);
    assert_eq!(open_ids(&checkpoint), ["R1.3"]);
    assert_eq!(checkpoint.findings.len(), 3, "no entry is removed (GXD-FR-MCKO)");
}

// GRL-FR-FZAB: an ID the agent wrote is dropped, also one that is taken.
#[test]
fn an_id_of_the_agent_is_dropped() {
    let mut checkpoint = raised(&[(1, 1)]);
    let mut new = finding(ReviewSeverity::Major, "b");
    new.id = Some("R1.1".to_string());
    let mut v = verdict(ReviewOutcome::Revise, vec![unresolved("R1.1")], vec![new]);
    checkpoint.record_findings(2, &mut v, false);
    assert_eq!(open_ids(&checkpoint), ["R1.1", "R2.1"]);
}

// GRL-FR-AXSN: the open finding set is in number order, not in text order.
#[test]
fn the_open_set_is_in_number_order() {
    let checkpoint = raised(&[(2, 10), (10, 1)]);
    let open = open_ids(&checkpoint);
    assert_eq!(open[8..], ["R2.9", "R2.10", "R10.1"]);
}

// GRL-FR-ADGD: a later review resolves a finding, or keeps it open with its
// note and one more unresolved answer.
#[test]
fn a_recheck_resolves_or_keeps_a_finding() {
    let mut checkpoint = raised(&[(1, 2)]);
    for pass in [2, 3] {
        let prior = checkpoint
            .open_findings()
            .iter()
            .map(|r| match r.id() {
                "R1.1" => resolved("R1.1"),
                id => check(id, PriorStatus::Unresolved, Some(&format!("Wrong in pass {pass}."))),
            })
            .collect();
        checkpoint.record_findings(pass, &mut verdict(ReviewOutcome::Revise, prior, vec![]), false);
    }
    assert_eq!(checkpoint.findings[0].status, FindingStatus::Resolved);
    assert_eq!(open_ids(&checkpoint), ["R1.2"]);
    assert_eq!(checkpoint.findings[1].unresolved_count, 2);
    assert_eq!(checkpoint.findings[1].note.as_deref(), Some("Wrong in pass 3."), "the latest");
}

// GRL-FR-ADGD, GRL-FR-UQNV: an advisory end makes the new and the unresolved
// findings advisory, and leaves a resolved one resolved.
#[test]
fn an_advisory_end_leaves_nothing_open() {
    let mut checkpoint = raised(&[(1, 2)]);
    let mut v = verdict(
        ReviewOutcome::Revise,
        vec![resolved("R1.1"), unresolved("R1.2")],
        vec![finding(ReviewSeverity::Minor, "new")],
    );
    checkpoint.record_findings(2, &mut v, true);
    let statuses: Vec<FindingStatus> = checkpoint.findings.iter().map(|r| r.status).collect();
    use FindingStatus::{Advisory, Resolved};
    assert_eq!(statuses, [Resolved, Advisory, Advisory]);
}

// GRL-FR-UQNV: what counts for the advisory rule is the unresolved findings and
// the new ones, each at its own severity. A resolved one does not count.
#[test]
fn the_standing_severities_leave_out_resolved_findings() {
    let checkpoint = raised(&[(1, 2)]);
    let v = verdict(
        ReviewOutcome::Revise,
        vec![resolved("R1.1"), unresolved("R1.2")],
        vec![finding(ReviewSeverity::Minor, "new")],
    );
    use ReviewSeverity::{Major, Minor};
    assert_eq!(checkpoint.standing_severities(&v), [Major, Minor]);
}

// GRL-FR-AXSN: a complete re-check in order is accepted, and so is an empty
// one where no finding is open.
#[test]
fn a_complete_recheck_is_accepted() {
    let checkpoint = raised(&[(1, 2)]);
    let v = verdict(ReviewOutcome::Revise, vec![resolved("R1.1"), unresolved("R1.2")], vec![]);
    assert_eq!(checkpoint.check_prior_findings(&v), Ok(()));
    let none = GraduationCheckpoint::default();
    assert_eq!(none.check_prior_findings(&verdict(ReviewOutcome::Ready, vec![], vec![])), Ok(()));
}

// GRL-FR-AKGT, GRL-FR-OFRC: each way a re-check does not cover the open
// findings is refused, and the refusal names what is wrong.
#[test]
fn a_recheck_that_does_not_cover_the_open_findings_is_refused() {
    let checkpoint = raised(&[(1, 2)]);
    let one = |id: &str| vec![id.to_string()];
    assert_eq!(mismatch(&checkpoint, vec![resolved("R1.1")]).missing, one("R1.2"));
    let all = [resolved("R1.1"), resolved("R1.2")];
    let twice = mismatch(&checkpoint, [&all[..], &[resolved("R1.2")]].concat());
    assert_eq!(twice, PriorFindingsRefusal { repeated: one("R1.2"), ..Default::default() });
    let unknown = mismatch(&checkpoint, [&all[..], &[resolved("the panel")]].concat());
    assert_eq!(unknown, PriorFindingsRefusal { unknown_count: 1, ..Default::default() });
    let order = mismatch(&checkpoint, vec![resolved("R1.2"), resolved("R1.1")]);
    assert_eq!(order, PriorFindingsRefusal { out_of_order: true, ..Default::default() });
    // A first review has nothing to answer for.
    assert_eq!(mismatch(&GraduationCheckpoint::default(), vec![resolved("R1.1")]).unknown_count, 1);
}

// GRL-FR-AKGT: an unresolved entry says what is still wrong, in at most 1000
// characters. A resolved entry needs no note.
#[test]
fn an_unresolved_entry_needs_a_note() {
    let checkpoint = raised(&[(1, 1)]);
    let long = "é".repeat(MAX_NOTE_CHARS + 1);
    for note in [None, Some(""), Some(" \n"), Some(long.as_str())] {
        let refusal = mismatch(&checkpoint, vec![check("R1.1", PriorStatus::Unresolved, note)]);
        assert_eq!(refusal.without_note, ["R1.1"], "{note:?}");
    }
    let bound = "é".repeat(MAX_NOTE_CHARS);
    let prior = vec![check("R1.1", PriorStatus::Unresolved, Some(&bound))];
    let v = verdict(ReviewOutcome::Revise, prior, vec![]);
    assert_eq!(checkpoint.check_prior_findings(&v), Ok(()));
}

// GRL-FR-VLZG: `ready` over an unresolved finding is refused. A mismatch is
// named first, because its correction says what is missing.
#[test]
fn ready_over_an_unresolved_finding_is_refused() {
    let checkpoint = raised(&[(1, 2)]);
    let complete = vec![resolved("R1.1"), unresolved("R1.2")];
    let v = verdict(ReviewOutcome::Ready, complete, vec![]);
    assert_eq!(checkpoint.check_prior_findings(&v), Err(PriorRefusal::UnresolvedReady));
    let partial = verdict(ReviewOutcome::Ready, vec![unresolved("R1.2")], vec![]);
    let refusal = checkpoint.check_prior_findings(&partial).unwrap_err();
    assert_eq!(refusal.as_str(), "prior_findings_mismatch");
}

// GRL-FR-AXSN, EAC-FR-ZVUW: the answer of an agent reads with the names of its
// contract, and a `null` list is an empty one.
#[test]
fn an_answer_reads_with_the_names_of_the_contract() {
    let read = |value: serde_json::Value| -> ReviewVerdict {
        serde_json::from_value(value).expect("a verdict")
    };
    let v = read(serde_json::json!({
        "verdict": "revise", "rationale": "r",
        "prior_findings": [
            { "id": "R1.1", "status": "resolved", "note": null },
            { "id": "R1.2", "status": "unresolved", "note": "Still wrong." }
        ],
        "findings": [{
            "severity": "major", "description": "d", "correction": "c",
            "affected_files": ["src/a.rs"]
        }]
    }));
    assert_eq!(v.prior_findings, [resolved("R1.1"), unresolved("R1.2")]);
    assert_eq!(v.findings[0].affected_files, ["src/a.rs"]);
    let v = read(serde_json::json!({
        "verdict": "revise", "rationale": "r", "prior_findings": null,
        "findings": [{
            "severity": "major", "description": "d", "correction": "c", "affected_files": null
        }]
    }));
    assert!(v.prior_findings.is_empty() && v.findings[0].affected_files.is_empty());
}
