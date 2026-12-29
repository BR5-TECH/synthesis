//! The two answers of a drift run (`../../../../specifications/ai/GRL-graduation-loop.md`
//! GRL-FR-ZWOV), read and checked by the application itself, so an agent whose
//! runtime validates nothing gives the same result (DRF-FR-VQTA).
//!
//! Each problem is one sentence for the agent that answers again. It can hold a
//! path or a title of the project, so it goes to the agent alone and to no log.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::model::{
    Answers, Difference, DifferenceState, HldEdit, Kind, Level, NotChecked, Part, Recommended,
    Side, MAX_DIFFERENCES, MAX_SIDES,
};
use super::sources::Sources;
use super::text::apply_edit;

/// DRF-FR-XQZZ.
pub const MAX_PARTS: usize = 200;
pub const MAX_PART_SPECIFICATIONS: usize = 8;

/// The files and the features that an answer can name.
pub struct Known<'a> {
    pub sources: &'a Sources,
    pub features: &'a BTreeSet<String>,
}

#[derive(Deserialize)]
struct ScopeAnswer {
    parts: Vec<ScopePart>,
}

#[derive(Deserialize)]
struct ScopePart {
    title: String,
    #[serde(default)]
    feature_ids: Vec<String>,
    #[serde(default)]
    specifications: Vec<String>,
    #[serde(default)]
    code_paths: Vec<String>,
}

/// One difference as the agent writes it, and as a confirm turn gets it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentDifference {
    /// DRF-FR-YGBV: the tested difference, in the task and the answer of a
    /// confirm turn alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub same_as: Option<String>,
    pub question: String,
    pub statement: String,
    #[serde(default)]
    pub feature_ids: Vec<String>,
    pub kind: Kind,
    pub sides: Vec<Side>,
    pub answers: Answers,
    #[serde(default)]
    pub recommended: Option<Recommended>,
    #[serde(default)]
    pub decision_commit: Option<String>,
}

/// GRL-FR-ZWOV: the `DriftFindings` of a compare turn or a confirm turn.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Findings {
    pub differences: Vec<AgentDifference>,
    #[serde(default)]
    pub read_paths: Vec<String>,
    #[serde(default)]
    pub not_checked: Vec<NotChecked>,
    #[serde(default)]
    pub more: bool,
}

/// What a check of the findings leaves: the differences that hold, and one
/// sentence for each problem of the others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub good: Vec<AgentDifference>,
    /// DRF-FR-WIDF: how many answers named an earlier difference.
    pub same: usize,
    /// DRF-FR-ZHQV: how many differences are wrong.
    pub wrong: usize,
    pub problems: Vec<String>,
}

const SHAPE: &str = "`result` does not have the shape that the task asks for";

fn cut(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(80) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    }
}

/// The names of `ids` that are no feature of the HLD.
fn unknown_features<'a>(known: &Known<'_>, ids: &'a [String]) -> impl Iterator<Item = &'a String> {
    let features = known.features.clone();
    ids.iter().filter(move |id| !features.contains(id.trim()))
}

/// DRF-FR-XQZZ, DRF-FR-EUAP: the parts of a scope answer, or each problem.
pub fn read_scope(result: &Value, known: &Known<'_>) -> Result<Vec<Part>, Vec<String>> {
    let Ok(answer) = serde_json::from_value::<ScopeAnswer>(result.clone()) else {
        return Err(vec![SHAPE.to_string()]);
    };
    let mut problems = Vec::new();
    if answer.parts.is_empty() || answer.parts.len() > MAX_PARTS {
        problems.push(format!("`parts` holds {}, and 1 to 200 are allowed", answer.parts.len()));
    }
    let mut parts = Vec::new();
    for (at, part) in answer.parts.into_iter().enumerate() {
        let name = format!("part {} “{}”", at + 1, cut(&part.title));
        if part.title.trim().is_empty() {
            problems.push(format!("part {} has a blank title", at + 1));
        }
        if part.specifications.len() > MAX_PART_SPECIFICATIONS {
            problems.push(format!(
                "{name} names {} specifications, and 8 are allowed: divide it",
                part.specifications.len()
            ));
        }
        for id in unknown_features(known, &part.feature_ids) {
            problems.push(format!("{name}: the HLD has no feature `{id}`"));
        }
        let mut paths = |given: &[String], file: bool| -> Vec<String> {
            let mut out = Vec::new();
            for path in given {
                let found = known.sources.project_path(path).filter(|p| match file {
                    true => known.sources.text(p).is_some(),
                    false => known.sources.exists(p),
                });
                match found {
                    Some(path) if !out.contains(&path) => out.push(path),
                    Some(_) => {}
                    None => problems.push(format!("{name}: there is no path `{path}`")),
                }
            }
            out
        };
        let specifications = paths(&part.specifications, true);
        let code_paths = paths(&part.code_paths, false);
        let feature_ids: Vec<String> =
            part.feature_ids.iter().map(|id| id.trim().to_string()).collect();
        if part.feature_ids.is_empty()
            && part.specifications.is_empty()
            && part.code_paths.is_empty()
        {
            problems.push(format!("{name} names no feature, no specification, and no code"));
        }
        parts.push(Part {
            title: part.title.trim().to_string(),
            feature_ids,
            specifications,
            code_paths,
            ..Part::default()
        });
    }
    if problems.is_empty() {
        Ok(parts)
    } else {
        Err(problems)
    }
}

/// GRL-FR-ZWOV: the shape of the findings, or the one problem.
pub fn read_findings(result: &Value) -> Result<Findings, Vec<String>> {
    let read = serde_json::from_value::<Findings>(result.clone());
    read.map_err(|_| vec![SHAPE.to_string()]).and_then(|found| {
        if found.differences.len() > MAX_DIFFERENCES {
            return Err(vec!["`differences` holds more than 100 entries".to_string()]);
        }
        Ok(found)
    })
}

/// The problems of one side. A path becomes the project path, and the line is
/// the one where the quote stands (DRF-FR-OOVH, DRF-FR-ZHQV).
fn check_side(side: &mut Side, known: &Known<'_>, problems: &mut Vec<String>) {
    let blank = |text: &Option<String>| text.as_deref().is_none_or(|t| t.trim().is_empty());
    side.reference = side.reference.take().filter(|r| !r.trim().is_empty());
    match (blank(&side.path), blank(&side.quote)) {
        (true, true) => {
            (side.path, side.quote, side.line) = (None, None, None);
            return;
        }
        (true, false) => return problems.push("a side has a quote and no path".to_string()),
        (false, true) => {
            return problems
                .push(format!("the side at `{}` has no quote", side.path.as_deref().unwrap_or("")))
        }
        (false, false) => {}
    }
    let given = side.path.clone().unwrap_or_default();
    let Some(path) = known.sources.project_path(&given).filter(|p| known.sources.text(p).is_some())
    else {
        return problems.push(format!("there is no file `{given}`"));
    };
    if (side.level == Level::Hld) != known.sources.is_hld(&path) {
        return problems.push(match side.level {
            Level::Hld => format!("`{given}` is no HLD file"),
            _ => format!("`{given}` is an HLD file, so its level is `hld`"),
        });
    }
    side.line = known.sources.line_of(&path, side.quote.as_deref().unwrap_or_default());
    if side.line.is_none() {
        problems.push(format!("`{given}` does not hold the quote"));
    }
    side.path = Some(path);
}

/// DRF-FR-YBXV: the problem of an edit. Its path becomes the project path.
fn check_edit(edit: &mut HldEdit, known: &Known<'_>) -> Option<String> {
    let path = known.sources.project_path(&edit.path).filter(|p| known.sources.is_hld(p));
    let Some(path) = path else {
        return Some(format!("an edit names `{}`, which is no HLD file", cut(&edit.path)));
    };
    let text = known.sources.text(&path).unwrap_or_default();
    edit.path = path;
    let refusal = apply_edit(&text, edit).err()?;
    Some(format!("an edit of `{}` does not match: {}", edit.path, refusal.sentence()))
}

/// DRF-FR-OCRO to DRF-FR-YBXV: the problems of one difference.
fn check_difference(found: &mut AgentDifference, known: &Known<'_>) -> Vec<String> {
    let mut problems = Vec::new();
    if found.question.trim().is_empty() || found.statement.trim().is_empty() {
        problems.push("the question or the statement is blank".to_string());
    }
    if !(2..=MAX_SIDES).contains(&found.sides.len()) {
        problems.push(format!("it has {} sides, and 2 to 6 are allowed", found.sides.len()));
    }
    for id in unknown_features(known, &found.feature_ids) {
        problems.push(format!("the HLD has no feature `{id}`"));
    }
    for side in &mut found.sides {
        check_side(side, known, &mut problems);
    }
    if found.sides.iter().all(|side| side.quote.is_none()) {
        problems.push("no side has a quote".to_string());
    }
    for (key, answer) in
        [("design", &mut found.answers.design), ("built", &mut found.answers.built)]
    {
        answer.work = answer.work.take().filter(|work| !work.trim().is_empty());
        if answer.label.trim().is_empty() || answer.consequence.trim().is_empty() {
            problems.push(format!("the answer `{key}` has a blank label or consequence"));
        }
        if answer.edits.is_empty() && answer.work.is_none() {
            problems.push(format!("the answer `{key}` has no edit and no work"));
        }
        problems.extend(answer.edits.iter_mut().filter_map(|edit| check_edit(edit, known)));
    }
    problems
}

/// DRF-FR-ZHQV, DRF-FR-YBXV, DRF-FR-WIDF, DRF-FR-YGBV: check each difference.
/// `earlier` are the ids that `same_as` can name. `tested` are the ids of a
/// confirm turn: each difference names one of them, and each one counts once.
pub fn check_findings(
    findings: Vec<AgentDifference>,
    known: &Known<'_>,
    earlier: &BTreeSet<String>,
    tested: Option<&BTreeSet<String>>,
) -> Checked {
    let mut out = Checked::default();
    let mut answered: BTreeSet<String> = BTreeSet::new();
    for mut found in findings {
        let name = cut(&found.statement);
        let same_as = found.same_as.take().filter(|id| !id.trim().is_empty());
        if same_as.as_deref().is_some_and(|id| earlier.contains(id.trim())) {
            out.same += 1;
            continue;
        }
        let mut problems = match same_as {
            Some(id) => {
                vec![format!("`same_as` names `{}`, which is no earlier difference", cut(&id))]
            }
            None => check_difference(&mut found, known),
        };
        if let Some(tested) = tested {
            let id = found.id.as_deref().map(str::trim).unwrap_or_default().to_string();
            if !tested.contains(&id) || !answered.insert(id) {
                problems.push("its `id` is not the id of one tested difference".to_string());
            }
        }
        if problems.is_empty() {
            out.good.push(found);
        } else {
            out.wrong += 1;
            out.problems.push(format!("the difference “{name}”: {}", problems.join("; ")));
        }
    }
    out
}

impl AgentDifference {
    /// The difference as the check keeps it, with no id, no decision, and no
    /// basis yet.
    pub fn into_difference(self) -> Difference {
        Difference {
            id: String::new(),
            kind: self.kind,
            question: self.question.trim().to_string(),
            statement: self.statement.trim().to_string(),
            feature_ids: self.feature_ids,
            sides: self.sides,
            decision: None,
            answers: self.answers,
            recommended: self.recommended,
            state: DifferenceState::Open,
            answer: None,
            reason: None,
            decided_at: None,
            basis: String::new(),
            written: Vec::new(),
            act: None,
        }
    }
}
