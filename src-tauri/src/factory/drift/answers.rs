//! The two answers of a drift run (`../../../../specifications/ai/GRL-graduation-loop.md`
//! GRL-FR-ZWOV), read and checked by the application itself, so an agent whose
//! runtime validates nothing gives the same result (DRF-FR-VQTA).
//!
//! Each problem is one sentence for the agent that answers again. It can hold a
//! path or a title of the project, so it goes to the agent alone and to no log.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::hld_edits::that_do_not_fit;
use super::model::{
    Answer, Answers, Area, Behavior, Difference, DifferenceState, HldEdit, Kind, Level, NotChecked,
    Part, Recommended, Side, MAX_BEHAVIORS, MAX_DIFFERENCES, MAX_SIDES,
};
use super::plan_items::PlanItems;
use super::sources::Sources;

/// DRF-FR-XQZZ.
pub const MAX_PARTS: usize = 200;
pub const MAX_PART_SPECIFICATIONS: usize = 8;

/// The files and the features that an answer can name.
pub struct Known<'a> {
    /// DRF-FR-HOOL: what the check compares.
    pub area: Area,
    pub sources: &'a Sources,
    pub features: &'a BTreeSet<String>,
    /// The project paths of the specifications. Empty where the project has none that the
    /// application knows, and then each file can be one.
    pub specifications: &'a BTreeSet<String>,
    /// DRF-FR-JSID: the items of the plan. `None` where the plan cannot be read, and in
    /// the area `built`, whose agent has no plan.
    pub plan: Option<&'a PlanItems>,
}

/// The longest texts of a difference, in characters (DRF-FR-NZVF).
const MAX_QUESTION: usize = 300;
const MAX_STATEMENT: usize = 600;
const MAX_LABEL: usize = 80;
const MAX_CONSEQUENCE: usize = 600;
const MAX_REASON: usize = 400;
const MAX_WORK: usize = 4000;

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
    /// DRF-FR-TESQ: a wrong choice costs nobody anything.
    #[serde(default, deserialize_with = "or_default")]
    pub minor: bool,
    /// DRF-FR-OBXQ: for a missing test alone.
    #[serde(default, deserialize_with = "or_default", skip_serializing_if = "Vec::is_empty")]
    pub behaviors: Vec<Behavior>,
}

/// A CLI with a strict schema writes `null` for a field that says nothing.
fn or_default<'de, D, T>(from: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(from)?.unwrap_or_default())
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
    /// DRF-FR-VTMV: how many promises open work of the plan holds.
    #[serde(default, deserialize_with = "or_default")]
    pub planned: usize,
}

/// What a check of the findings leaves: the differences that hold, and one
/// sentence for each problem of the others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub good: Vec<AgentDifference>,
    /// DRF-FR-WIDF, DRF-FR-BVEA: the earlier differences that the agent found again.
    pub same: BTreeSet<String>,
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

impl Known<'_> {
    fn is_specification(&self, path: &str) -> bool {
        self.specifications.is_empty() || self.specifications.contains(path)
    }
}

fn blank(text: &Option<String>) -> bool {
    text.as_deref().is_none_or(|t| t.trim().is_empty())
}

/// DRF-FR-JSID: the problem of a side of the level `feature`. Its `reference` becomes the
/// id of the item.
fn check_feature_side(side: &mut Side, known: &Known<'_>) -> Option<String> {
    (side.path, side.line) = (None, None);
    if blank(&side.quote) {
        side.quote = None;
        return None;
    }
    if known.area == Area::Built {
        return Some("this check has no level `feature`".to_string());
    }
    let Some(plan) = known.plan else {
        return Some("plan_unavailable: the plan cannot be read, so no quote of it holds".into());
    };
    let given = side.reference.clone().unwrap_or_default();
    let Some((id, item)) = plan.find(&given) else {
        return Some(format!("the plan has no item `{given}`: give its id or number in `ref`"));
    };
    let holds = item.holds(side.quote.as_deref().unwrap_or_default());
    side.reference = Some(id.to_string());
    (!holds).then(|| format!("the plan item `{id}` does not hold the quote"))
}

/// The problems of one side. A path becomes the project path, and the line is
/// the one where the quote stands (DRF-FR-OOVH, DRF-FR-ZHQV).
fn check_side(side: &mut Side, known: &Known<'_>, problems: &mut Vec<String>) {
    side.reference = side.reference.take().filter(|r| !r.trim().is_empty());
    if side.level == Level::Feature {
        problems.extend(check_feature_side(side, known));
        return;
    }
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
    // The default agent reads no code, so what it quotes as a specification is one.
    if known.area == Area::Design
        && side.level == Level::Specification
        && !known.is_specification(&path)
    {
        return problems.push(format!("`{given}` is no specification"));
    }
    side.line = known.sources.line_of(&path, side.quote.as_deref().unwrap_or_default());
    if side.line.is_none() {
        problems.push(format!("`{given}` does not hold the quote"));
    }
    side.path = Some(path);
}

/// DRF-FR-YBXV, DRF-FR-MHQC: the problems of the edits of the answer `key`. Each path
/// becomes the project path.
fn check_edits(key: &str, edits: &mut [HldEdit], known: &Known<'_>) -> Vec<String> {
    let hld = |path: &str| {
        let path = known.sources.project_path(path).filter(|p| known.sources.is_hld(p))?;
        let text = known.sources.text(&path)?;
        Some((path, text))
    };
    let wrong = that_do_not_fit(edits, hld).into_iter();
    wrong.map(|(at, reason)| format!("edit {} of the answer `{key}`: {reason}", at + 1)).collect()
}

/// DRF-FR-ELTI: the problems of the behaviors of a missing test. A behavior is a text of
/// the design, so its quote stands in the HLD or in a specification.
fn check_behaviors(found: &mut AgentDifference, known: &Known<'_>, problems: &mut Vec<String>) {
    if known.area != Area::Built {
        problems.push("this check compares no tests, so `missing_test` is no kind here".into());
    }
    if !(1..=MAX_BEHAVIORS).contains(&found.behaviors.len()) {
        let count = found.behaviors.len();
        problems.push(format!("`behaviors` holds {count}, and 1 to 20 are allowed"));
    }
    for (at, behavior) in found.behaviors.iter_mut().enumerate() {
        let name = format!("behavior {}", at + 1);
        if behavior.text.trim().is_empty() {
            problems.push(format!("{name} has a blank text"));
        }
        let given = behavior.path.clone().unwrap_or_default();
        let quote = behavior.quote.clone().unwrap_or_default();
        let path = known.sources.project_path(&given);
        let of_design = |path: &String| {
            (known.sources.is_hld(path) || known.is_specification(path))
                && known.sources.line_of(path, &quote).is_some()
        };
        match path.filter(of_design) {
            Some(path) => behavior.path = Some(path),
            None => problems.push(format!(
                "{name}: `{given}` is no specification and no HLD file that holds the quote"
            )),
        }
    }
    // The answer that no test is needed has no effect (DRF-FR-OBXQ).
    let (design, built) = (&mut found.answers.design, &mut found.answers.built);
    if blank(&design.work) || !design.edits.is_empty() {
        problems.push("the answer `design` of a missing test is `work` alone".to_string());
    }
    (built.work, built.edits) = (None, Vec::new());
}

/// DRF-FR-HOOL, DRF-FR-OOVH: the problems of the sides of a difference.
fn check_sides(found: &mut AgentDifference, known: &Known<'_>, problems: &mut Vec<String>) {
    if !(2..=MAX_SIDES).contains(&found.sides.len()) {
        problems.push(format!("it has {} sides, and 2 to 6 are allowed", found.sides.len()));
    }
    for side in &mut found.sides {
        check_side(side, known, problems);
    }
    if !found.sides.iter().any(Side::speaks) {
        problems.push("no side has a quote".to_string());
    }
    let has = |levels: &[Level]| found.sides.iter().any(|side| levels.contains(&side.level));
    match known.area {
        Area::Built if !has(&[Level::Code, Level::Test]) => {
            problems.push("it needs a side of the level `code` or `test`".to_string());
        }
        Area::Design if !has(&[Level::Hld, Level::Feature]) || !has(&[Level::Specification]) => {
            let needs = "it needs a side of the level `hld` or `feature`, and one of the level `specification`";
            problems.push(needs.to_string());
        }
        _ => {}
    }
}

/// DRF-FR-NZVF: the problem of a text that is too long.
fn too_long(name: &str, text: &str, most: usize) -> Option<String> {
    let length = text.chars().count();
    (length > most).then(|| format!("the `{name}` has {length} characters, and {most} are allowed"))
}

/// DRF-FR-NZVF: the texts of a difference that are too long. An absent one is no problem.
pub(super) fn texts_too_long(
    (question, statement): (&str, &str),
    answers: &[&Answer],
    reason: &str,
) -> Vec<String> {
    let mut out = Vec::new();
    out.extend(too_long("question", question, MAX_QUESTION));
    out.extend(too_long("statement", statement, MAX_STATEMENT));
    for answer in answers {
        out.extend(too_long("label", &answer.label, MAX_LABEL));
        out.extend(too_long("consequence", &answer.consequence, MAX_CONSEQUENCE));
        out.extend(too_long("work", answer.work.as_deref().unwrap_or_default(), MAX_WORK));
    }
    out.extend(too_long("reason", reason, MAX_REASON));
    out
}

/// DRF-FR-OCRO to DRF-FR-YBXV: the problems of one difference.
pub(super) fn check_difference(found: &mut AgentDifference, known: &Known<'_>) -> Vec<String> {
    let mut problems = Vec::new();
    if found.question.trim().is_empty() || found.statement.trim().is_empty() {
        problems.push("the question or the statement is blank".to_string());
    }
    let reason = found.recommended.as_ref().map(|r| r.reason.as_str()).unwrap_or_default();
    let answers = [&found.answers.design, &found.answers.built];
    problems.extend(texts_too_long((&found.question, &found.statement), &answers, reason));
    for id in unknown_features(known, &found.feature_ids) {
        problems.push(format!("the HLD has no feature `{id}`"));
    }
    let is_test = found.kind == Kind::MissingTest;
    if is_test {
        check_behaviors(found, known, &mut problems);
    } else {
        found.behaviors.clear();
        check_sides(found, known, &mut problems);
    }
    for (key, answer) in
        [("design", &mut found.answers.design), ("built", &mut found.answers.built)]
    {
        answer.work = answer.work.take().filter(|work| !work.trim().is_empty());
        if answer.label.trim().is_empty() || answer.consequence.trim().is_empty() {
            problems.push(format!("the answer `{key}` has a blank label or consequence"));
        }
        if !is_test && answer.edits.is_empty() && answer.work.is_none() {
            problems.push(format!("the answer `{key}` has no edit and no work"));
        }
        problems.extend(check_edits(key, &mut answer.edits, known));
    }
    problems
}

/// DRF-FR-WIDF: the earlier difference that `found` says it is. A name that is no
/// earlier one is the problem.
pub(super) fn known_as(
    found: &mut AgentDifference,
    earlier: &BTreeSet<String>,
) -> Result<Option<String>, String> {
    match found.same_as.take().map(|id| id.trim().to_string()).filter(|id| !id.is_empty()) {
        None => Ok(None),
        Some(id) if earlier.contains(&id) => Ok(Some(id)),
        Some(id) => Err(format!("`same_as` names `{}`, which is no earlier difference", cut(&id))),
    }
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
        let mut problems = match known_as(&mut found, earlier) {
            Ok(Some(id)) => {
                out.same.insert(id);
                continue;
            }
            Ok(None) => check_difference(&mut found, known),
            Err(problem) => vec![problem],
        };
        // DRF-FR-OBXQ: one for each part, so that missing tests never fill the page.
        let is_test = |d: &AgentDifference| d.kind == Kind::MissingTest;
        if is_test(&found) && out.good.iter().any(is_test) {
            problems.push("a part has one `missing_test`: put its behaviors into one".to_string());
        }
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
            behaviors: self.behaviors,
            gap: None,
            decision: None,
            answers: self.answers,
            recommended: self.recommended,
            state: DifferenceState::Open,
            answer: None,
            reason: None,
            decided_at: None,
            basis: String::new(),
            rewriting: false,
            written: Vec::new(),
            act: None,
        }
    }
}
