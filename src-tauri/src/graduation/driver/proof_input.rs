//! What the proof turn is told (`POD-proof-of-delivery.md` POD-FR-AGCE).

use super::*;
use crate::graduation::proof::task_base::TaskChange;

/// POD-FR-OEND: the folder of the built-in skill the proof turn follows.
pub const PROOF_SKILL: &str = "proof-of-delivery";

/// POD-FR-AGCE: the run summary a proof turn reads, where one is recorded.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ProofSummary {
    pub title: String,
    pub description: String,
}

/// POD-FR-AGCE: one review verdict of the last pass.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ProofReview {
    pub verdict: String,
    pub rationale: String,
    #[serde(default)]
    pub findings: Vec<crate::graduation::ReviewFinding>,
}

/// POD-FR-AGCE: the part of the input that the proof turn alone carries. The
/// captured prompt, the change set and the decision ledger travel in the
/// fields every turn carries.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ProofTaskContext {
    /// POD-FR-NJGC: relative to the root of the working copy.
    pub output_path: String,
    /// POD-FR-TZAV: the commit before the first work on the task. The change
    /// set is measured from it.
    pub task_base_commit: String,
    /// The branch head that holds the committed work.
    pub work_commit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_summary: Option<ProofSummary>,
    /// The verdicts of the last pass, in order.
    #[serde(default)]
    pub review: Vec<ProofReview>,
    /// POD-FR-AGCE / POD-FR-OEND: the text of the built-in skill.
    pub skill: String,
}

/// POD-FR-OEND: the text of the built-in skill `proof-of-delivery`.
pub fn proof_skill_text() -> String {
    crate::skills::builtin_skill_file(PROOF_SKILL, crate::skills::SKILL_FILE)
        .unwrap_or_default()
        .to_string()
}

/// POD-FR-AGCE: the verdicts of the last pass that has one.
fn last_review(run: &GraduationRun) -> Vec<ProofReview> {
    run.observability
        .passes
        .iter()
        .rev()
        .find(|pass| pass.verdict.is_some())
        .map(|pass| {
            vec![ProofReview {
                verdict: match pass.verdict {
                    Some(ReviewOutcome::Revise) => "revise".to_string(),
                    _ => "ready".to_string(),
                },
                rationale: pass.rationale.clone().unwrap_or_default(),
                findings: standing_findings(run, pass),
            }]
        })
        .unwrap_or_default()
}

/// POD-FR-AGCE: what stands after the last review: the advisory remarks of the
/// run, also one that an earlier review raised. A run recorded with no findings
/// ledger has those of its last pass (GXD-FR-HAAE).
fn standing_findings(
    run: &GraduationRun,
    pass: &crate::graduation::observability::PassRecord,
) -> Vec<crate::graduation::ReviewFinding> {
    let ledger = &run.checkpoint.findings;
    if ledger.is_empty() {
        return pass.findings.clone();
    }
    ledger
        .iter()
        .filter(|record| record.status != crate::graduation::FindingStatus::Resolved)
        .map(|record| record.finding.clone())
        .collect()
}

/// POD-FR-AGCE: the whole input of a proof turn of `run`, about the `change` of
/// its task, whose work stands at `work_commit`.
pub fn compose_proof_input(
    run: &GraduationRun,
    change: TaskChange,
    work_commit: &str,
) -> GraduationTaskInput {
    let mut input = task_input::compose_input(run, phases::PART_PROOF, PURPOSE_GENERATE);
    // The proof turn reads the change set; no loop instruction and no
    // escalation of the work reach it.
    input.loop_instruction = None;
    input.escalation_context = None;
    input.escalation_answers = Vec::new();
    input.changed_paths = change.changed_paths;
    input.proof = Some(ProofTaskContext {
        output_path: crate::graduation::proof_path(&run.id),
        task_base_commit: change.base_commit,
        work_commit: work_commit.to_string(),
        run_summary: run.run_summary.as_ref().map(|summary| ProofSummary {
            title: summary.title.clone(),
            description: summary.description.clone(),
        }),
        review: last_review(run),
        skill: proof_skill_text(),
    });
    input
}

#[cfg(test)]
mod tests {
    use super::*;

    // POD-FR-AGCE, POD-FR-TZAV, POD-FR-OEND, POD-FR-NJGC: the proof input holds the prompt,
    // the change set, the summary, the last verdict, the ledger, the output
    // path, and the text of the built-in skill.
    #[test]
    fn the_proof_input_holds_what_the_page_is_made_from() {
        let mut run = GraduationRun::new_for_test("g7", "d1", "2026-12-01T09:00:00Z");
        run.input.prompt = "Add the empty state.".into();
        run.base_commit = Some("a".repeat(40));
        run.checkpoint.changed_paths = vec!["src/panel.rs".into()];
        run.checkpoint.loop_instruction = Some("Fix the finding.".into());
        run.run_summary = Some(crate::graduation::RunSummary {
            title: "Empty state".into(),
            description: "Adds it.".into(),
        });
        run.observability.passes.push(crate::graduation::observability::PassRecord {
            prior_findings: Vec::new(),
            advisory: false,
            pass: 1,
            status: crate::graduation::observability::PassStatus::Passed,
            task: "Add the empty state.".into(),
            verdict: Some(ReviewOutcome::Ready),
            rationale: Some("It works.".into()),
            findings: Vec::new(),
            next_instruction: None,
            started_at: "2026-12-01T09:00:00Z".into(),
            ended_at: None,
        });

        // POD-FR-TZAV: the change of the task, and not the one of the last run.
        let change = TaskChange {
            base_commit: "c".repeat(40),
            changed_paths: vec!["src/first.rs".into(), "src/panel.rs".into()],
        };
        let input = compose_proof_input(&run, change, &"b".repeat(40));

        assert_eq!(input.part, phases::PART_PROOF);
        assert_eq!(input.prompt, "Add the empty state.");
        assert_eq!(input.changed_paths, vec!["src/first.rs", "src/panel.rs"]);
        assert_eq!(input.loop_instruction, None);
        let proof = input.proof.as_ref().expect("a proof context");
        assert_eq!(proof.output_path, ".synthesis/proofs/g7.html");
        assert_eq!(proof.task_base_commit, "c".repeat(40));
        assert_eq!(proof.work_commit, "b".repeat(40));
        assert_eq!(proof.run_summary.as_ref().map(|s| s.title.as_str()), Some("Empty state"));
        assert_eq!(proof.review.len(), 1);
        assert_eq!(proof.review[0].verdict, "ready");
        assert_eq!(proof.review[0].rationale, "It works.");
        assert!(proof.skill.contains("name: proof-of-delivery"));
        // The instruction and the skill name fields that this turn is given.
        let given = serde_json::to_value(proof).unwrap();
        let named: Vec<&str> = prompts::PROOF_PROMPT
            .split("input.proof.")
            .skip(1)
            .filter_map(|rest| rest.split(|c: char| !c.is_ascii_lowercase() && c != '_').next())
            .collect();
        assert!(named.contains(&"task_base_commit"));
        for field in named {
            assert!(given.get(field).is_some(), "proof.md names `input.proof.{field}`");
        }
        assert!(proof.skill.contains("git archive <task_base_commit>"));
        assert!(proof.skill.contains("<!DOCTYPE html>"));
        assert!(input.validate(run.checkpoint.pass_limit).is_ok());
        assert_eq!(
            task_input::turn_kind_for_run(&run, phases::PART_PROOF),
            crate::implementation_agents::TurnKind::Proof
        );
    }

    // POD-FR-AGCE, GRL-FR-ADGD: the proof turn reads the remarks that stand after
    // the last review, an earlier one that is still not settled included, and no
    // resolved finding.
    #[test]
    fn the_proof_input_holds_the_findings_that_stand() {
        use crate::graduation::{FindingRecord, FindingStatus, ReviewFinding};
        let mut run = GraduationRun::new_for_test("g9", "d1", "2026-12-01T09:00:00Z");
        run.observability.open_pass(2, "Fix it.".into(), "2026-12-01T09:00:00Z".into());
        run.observability.passes[0].verdict = Some(ReviewOutcome::Revise);
        let record = |id: &str, status| FindingRecord {
            pass: 1,
            finding: ReviewFinding {
                id: Some(id.into()),
                severity: ReviewSeverity::Minor,
                description: "The label is long.".into(),
                affected_files: Vec::new(),
                correction: "Cut it.".into(),
                kind: None,
            },
            status,
            unresolved_count: 0,
            note: None,
        };
        run.checkpoint.findings =
            vec![record("R1.1", FindingStatus::Resolved), record("R1.2", FindingStatus::Advisory)];
        let input = compose_proof_input(&run, TaskChange::default(), "c");
        assert!(input.open_findings.is_empty(), "GRL-FR-AXSN: a work or review turn alone");
        let findings = &input.proof.unwrap().review[0].findings;
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].id.as_deref(), Some("R1.2"));
    }

    // POD-FR-AGCE: the proof context travels with the proof part alone.
    #[test]
    fn a_proof_context_on_another_part_is_refused() {
        let run = GraduationRun::new_for_test("g8", "d1", "2026-12-01T09:00:00Z");
        let mut input = compose_proof_input(&run, TaskChange::default(), "c");
        input.part = phases::PART_WORK.to_string();
        assert!(input.validate(0).is_err());
        let mut bare = task_input::compose_input(&run, phases::PART_PROOF, PURPOSE_GENERATE);
        bare.proof = None;
        assert!(bare.validate(0).is_err());
    }
}
