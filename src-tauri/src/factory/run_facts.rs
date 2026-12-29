//! FTL-FR-AUQL, FTL-FR-LIFX, FDS-FR-QYRM: the facts of one run, as a Factory
//! agent reads them. The facts hold no text of a source file, no diff, no log
//! line of agent output, and no text of a proof page. A changed path is named
//! with its line counts alone (FDS-FR-QVZL).

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use crate::graduation::{GraduationRun, ReviewFinding, ReviewOutcome};

/// One finding of the findings ledger. A run recorded before findings had an
/// ID gives those of its pass records, with no ID and no status.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FindingFact {
    pub id: Option<String>,
    pub pass: u32,
    /// `open`, `resolved`, or `advisory`.
    pub status: Option<String>,
    /// What the latest review that found it unresolved said.
    pub note: Option<String>,
    pub severity: String,
    pub description: String,
    pub affected_files: Vec<String>,
    pub correction: String,
}

/// One pass of the run, with the verdict of its review.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PassFact {
    pub pass: u32,
    pub status: String,
    pub verdict: Option<String>,
    pub rationale: Option<String>,
}

/// One question and its answer of the decision ledger.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnswerFact {
    pub question: String,
    pub answer: String,
    pub pass: u32,
}

/// One changed path with its line counts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedPath {
    pub path: String,
    pub added: usize,
    pub removed: usize,
}

/// FTL-FR-AUQL: the facts of one run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunFacts {
    pub run_id: String,
    pub state: String,
    pub is_merge: bool,
    pub summary: Option<String>,
    pub passes: Vec<PassFact>,
    pub findings: Vec<FindingFact>,
    pub answers: Vec<AnswerFact>,
    pub failure: Option<String>,
    pub rest: Option<String>,
    pub commits: Vec<String>,
    pub changed_paths: Vec<ChangedPath>,
    pub proof: String,
    pub follow_ups: Vec<FollowUpFact>,
}

/// One follow-up of the run, for the author's agent to talk about and to change
/// (FTL-FR-NQVI).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FollowUpFact {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub text: String,
    pub reason: String,
    /// `proposed`, `accepted`, or `dismissed`.
    pub state: String,
}

fn verdict_word(verdict: ReviewOutcome) -> String {
    match verdict {
        ReviewOutcome::Ready => "ready".to_string(),
        ReviewOutcome::Revise => "revise".to_string(),
    }
}

fn word<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// FTL-FR-AUQL, FTL-FR-LIFX: the facts of `run`, with `changed` as its changed
/// paths. Pure. The run summary is its title alone, and the failure is its
/// code, so no agent output reaches the facts.
pub fn facts_of(run: &GraduationRun, changed: Vec<ChangedPath>) -> RunFacts {
    let passes = run
        .observability
        .passes
        .iter()
        .map(|p| PassFact {
            pass: p.pass,
            status: word(&p.status),
            verdict: p.verdict.map(verdict_word),
            rationale: p.rationale.clone(),
        })
        .collect();
    RunFacts {
        run_id: run.id.clone(),
        state: word(&run.state),
        is_merge: run.is_merge(),
        summary: run.run_summary.as_ref().map(|s| s.title.clone()),
        passes,
        findings: findings_of(run),
        answers: answers_of(run),
        failure: run.failure.as_ref().map(|f| f.code.clone()),
        rest: run.rest.as_ref().map(|r| r.reason.clone()),
        commits: run.commits.clone(),
        changed_paths: changed,
        proof: word(&run.proof.state),
        follow_ups: run
            .follow_ups
            .iter()
            .map(|f| FollowUpFact {
                id: f.id.clone(),
                kind: word(&f.kind),
                title: f.title.clone(),
                text: f.description.clone(),
                reason: f.reason.clone(),
                state: word(&f.state),
            })
            .collect(),
    }
}

/// FTL-FR-AUQL: the findings ledger of the run.
fn findings_of(run: &GraduationRun) -> Vec<FindingFact> {
    let fact = |pass: u32, f: &ReviewFinding| FindingFact {
        id: f.id.clone(),
        pass,
        status: None,
        note: None,
        severity: word(&f.severity),
        description: f.description.clone(),
        affected_files: f.affected_files.clone(),
        correction: f.correction.clone(),
    };
    let ledger = &run.checkpoint.findings;
    if ledger.is_empty() {
        let passes = &run.observability.passes;
        return passes.iter().flat_map(|p| p.findings.iter().map(|f| fact(p.pass, f))).collect();
    }
    ledger
        .iter()
        .map(|r| FindingFact {
            status: Some(word(&r.status)),
            note: r.note.clone(),
            ..fact(r.pass, &r.finding)
        })
        .collect()
}

/// RCN-FR-UJVB, FTL-FR-AUQL: the questions and answers of the decision ledger.
pub fn answers_of(run: &GraduationRun) -> Vec<AnswerFact> {
    run.checkpoint
        .decisions
        .iter()
        .map(|d| AnswerFact {
            question: d.question.clone(),
            answer: d.answer.clone(),
            pass: d.pass,
        })
        .collect()
}

/// The line counts of each path that the commits of the run change, from its
/// base commit to its last commit. A run with no commit, or a repository that
/// cannot be read, has the paths of its checkpoint with no counts.
pub fn changed_paths<R: Runtime>(app: &AppHandle<R>, run: &GraduationRun) -> Vec<ChangedPath> {
    let counted = crate::factory::settings::project_root(app)
        .ok()
        .and_then(|root| line_counts(root.path(), run.base_commit.as_deref(), run.commits.last()));
    counted.unwrap_or_else(|| {
        run.checkpoint
            .changed_paths
            .iter()
            .map(|p| ChangedPath { path: p.clone(), added: 0, removed: 0 })
            .collect()
    })
}

fn line_counts(
    repo_path: &std::path::Path,
    base: Option<&str>,
    tip: Option<&String>,
) -> Option<Vec<ChangedPath>> {
    let repo = git2::Repository::open(repo_path).ok()?;
    let tip = repo.find_commit(git2::Oid::from_str(tip?).ok()?).ok()?;
    let old = match base {
        Some(b) => Some(repo.find_commit(git2::Oid::from_str(b).ok()?).ok()?.tree().ok()?),
        None => tip.parent(0).ok().and_then(|p| p.tree().ok()),
    };
    let new = tip.tree().ok()?;
    let diff = repo.diff_tree_to_tree(old.as_ref(), Some(&new), None).ok()?;
    let mut out = Vec::new();
    for index in 0..diff.deltas().len() {
        let Ok(Some(patch)) = git2::Patch::from_diff(&diff, index) else { continue };
        let delta = patch.delta();
        let path = delta.new_file().path().or_else(|| delta.old_file().path());
        let Some(path) = path.and_then(|p| p.to_str()) else { continue };
        let (_, added, removed) = patch.line_stats().unwrap_or((0, 0, 0));
        out.push(ChangedPath { path: path.to_string(), added, removed });
    }
    Some(out)
}

/// FTL-FR-AUQL: the facts of the run `run_id`, or `None` where the run store
/// holds no such run.
pub fn read_run_facts<R: Runtime>(app: &AppHandle<R>, run_id: &str) -> Option<RunFacts> {
    let run = crate::graduation::load_run(app, run_id).ok()?;
    let changed = changed_paths(app, &run);
    Some(facts_of(&run, changed))
}

/// FDS-FR-QYRM, FTL-FR-AUQL: the facts as text for a turn input.
pub fn facts_text(facts: &RunFacts) -> String {
    let mut out = format!(
        "Run {}: state {}{}.\n",
        facts.run_id,
        facts.state,
        if facts.is_merge { ", a merge run" } else { "" }
    );
    if let Some(summary) = &facts.summary {
        out.push_str(&format!("Summary: {summary}\n"));
    }
    for p in &facts.passes {
        out.push_str(&format!(
            "Pass {} ({}): verdict {}.\n",
            p.pass,
            p.status,
            p.verdict.as_deref().unwrap_or("none")
        ));
        if let Some(r) = &p.rationale {
            out.push_str(&format!("  Review: {r}\n"));
        }
    }
    for f in &facts.findings {
        let name = match (&f.id, &f.status) {
            (Some(id), Some(status)) => format!("{id} ({status})"),
            _ => format!("of pass {}", f.pass),
        };
        out.push_str(&format!(
            "Finding {name} [{}] {} Correction: {}\n",
            f.severity, f.description, f.correction
        ));
        // The note of a resolved finding is no longer true.
        let stands = f.status.as_deref() != Some("resolved");
        if let Some(note) = f.note.as_ref().filter(|_| stands) {
            out.push_str(&format!("  Still wrong after a later review: {note}\n"));
        }
    }
    for a in &facts.answers {
        out.push_str(&format!(
            "Question (pass {}): {}\nAnswer: {}\n",
            a.pass, a.question, a.answer
        ));
    }
    if let Some(f) = &facts.failure {
        out.push_str(&format!("Failure: {f}\n"));
    }
    if let Some(r) = &facts.rest {
        out.push_str(&format!("Rest: {r}\n"));
    }
    out.push_str(&paths_text(&facts.changed_paths));
    out.push_str(&format!("Proof of delivery: {}\n", facts.proof));
    out
}

/// FDS-FR-QVZL: the changed paths with their line counts alone.
pub fn paths_text(paths: &[ChangedPath]) -> String {
    let mut out = format!("Changed paths ({}):\n", paths.len());
    for p in paths {
        out.push_str(&format!("  {} +{} -{}\n", p.path, p.added, p.removed));
    }
    out
}
