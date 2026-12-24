//! TCV-FR-GRJP to TCV-FR-DOPS, TCV-FR-UNQH, TCV-FR-TNLP: the check of a report
//! against the ticket and the change requests, and the status. Pure.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::model::{
    Answer, AnswerBody, AnswerState, ChangeRequestName, Checked, CoverageReport, CoverageStatus,
    NotJudged, OtherAnswer,
};
use super::ticket::{RequirementKind, Ticket};

/// RTC-FR-QZJV.
const TEXT_MAX_CHARS: usize = 300;
const OTHER_TEXT_MAX_CHARS: usize = 500;
const OTHER_MAX: usize = 50;

/// What a report is checked against.
pub struct Sources<'a> {
    pub change_requests: &'a [ChangeRequestName],
    pub not_judged: &'a [NotJudged],
    pub specifications: &'a HashSet<String>,
    /// TCV-FR-OKRW: the text of a source, by its id.
    pub text: &'a dyn Fn(&str) -> String,
}

/// The answers of a report that holds each rule.
#[derive(Debug)]
pub struct Accepted {
    pub requirements: Vec<Answer>,
    pub other: Vec<OtherAnswer>,
    pub unused: Vec<String>,
    pub status: CoverageStatus,
}

impl Sources<'_> {
    /// TCV-FR-KGXZ: the id of a source, or what is wrong with it.
    fn resolve(&self, named: &str) -> Result<String, String> {
        let name = named.trim();
        if let Some(cr) =
            self.change_requests.iter().find(|c| c.id == name || c.item_id.as_deref() == Some(name))
        {
            return Ok(cr.id.clone());
        }
        if self.specifications.contains(name) {
            return Ok(name.to_string());
        }
        let shown = crate::tools::bounded_argument(name, 80);
        Err(if self.not_judged.iter().any(|n| n.item_id == name) {
            format!("the item {shown} has no change request, so it covers nothing")
        } else {
            format!("{shown} is no change request of this feature and no specification")
        })
    }
}

/// TCV-FR-OKRW: the words of a text, with no regard to case, space, and marks.
fn words(text: &str) -> String {
    let plain: String = text
        .chars()
        .map(|c| if c.is_alphanumeric() { c.to_lowercase().next().unwrap_or(c) } else { ' ' })
        .collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// TCV-FR-OKRW: the shortest quote, in words or in characters. A shorter one is
/// accepted where it is a full line of the source.
const QUOTE_MIN_WORDS: usize = 4;
const QUOTE_MIN_CHARS: usize = 20;

/// TCV-FR-OKRW: whether the quote stands in the text of a source.
pub fn quote_stands(evidence: &str, text: &str) -> bool {
    let quote = words(evidence);
    if quote.is_empty() {
        return false;
    }
    if text.lines().any(|line| words(line) == quote) {
        return true;
    }
    let long =
        quote.split(' ').count() >= QUOTE_MIN_WORDS || quote.chars().count() >= QUOTE_MIN_CHARS;
    long && format!(" {} ", words(text)).contains(&format!(" {quote} "))
}

/// TCV-FR-KGXZ, RTC-FR-QZJV: one answer, with each problem under `label`.
fn check(
    label: &str,
    // TCV-FR-PVYK: whether the answer can say that the part asks for nothing.
    can_ask_nothing: bool,
    body: AnswerBody,
    from: &Sources<'_>,
    problems: &mut Vec<String>,
) -> Checked {
    let text = |value: Option<String>| value.unwrap_or_default().trim().to_string();
    let (evidence, missing) = (text(body.evidence), text(body.missing));
    let mut say = |what: &str| problems.push(format!("{label}: {what}."));
    for (name, value) in [("evidence", &evidence), ("missing", &missing)] {
        if value.chars().count() > TEXT_MAX_CHARS {
            say(&format!("`{name}` has more than {TEXT_MAX_CHARS} characters"));
        }
    }
    let mut sources: Vec<String> = Vec::new();
    for named in body.sources.unwrap_or_default() {
        match from.resolve(&named) {
            Ok(id) if !sources.contains(&id) => sources.push(id),
            Ok(_) => {}
            Err(problem) => say(&problem),
        }
    }
    if body.state == AnswerState::AsksNothing && !can_ask_nothing {
        say("`asks_nothing` is only for a story and for a part, not for a scenario, a criterion, or a quality");
    }
    if matches!(body.state, AnswerState::NotCovered | AnswerState::AsksNothing) {
        if !sources.is_empty() {
            say("this state names no source. Use `partial` where a source covers a part");
        }
    } else {
        if sources.is_empty() {
            say("name the change request or the specification in `sources`");
        }
        if evidence.is_empty() {
            say("give `evidence`: a short quote of the source");
        } else if !sources.is_empty()
            && !sources.iter().any(|id| quote_stands(&evidence, &(from.text)(id)))
        {
            say("the words of `evidence` are not in the text of its source, or they are fewer than 4. Copy them from there");
        }
    }
    if body.state == AnswerState::Partial && missing.is_empty() {
        say("say in `missing` which part is not covered");
    }
    Checked { state: body.state, sources, evidence, missing }
}

/// TCV-FR-UNQH.
pub fn status_of(ticket: &Ticket, nothing_open: bool) -> CoverageStatus {
    if ticket.cut {
        CoverageStatus::Cut
    } else if nothing_open {
        CoverageStatus::Enough
    } else {
        CoverageStatus::Gaps
    }
}

/// TCV-FR-GRJP, TCV-FR-KGXZ, TCV-FR-DOPS: the answers in the order of the
/// ticket, or each problem of the report.
pub fn accept(
    ticket: &Ticket,
    report: CoverageReport,
    from: &Sources<'_>,
) -> Result<Accepted, Vec<String>> {
    let mut problems = Vec::new();
    let known: HashSet<&str> = ticket.requirements.iter().map(|r| r.id.as_str()).collect();
    let mut answers: HashMap<String, AnswerBody> = HashMap::new();
    for answer in report.requirements {
        let id = answer.id.trim().to_string();
        let shown = crate::tools::bounded_argument(&id, 80);
        if !known.contains(id.as_str()) {
            problems.push(format!("{shown}: the ticket has no requirement with this id."));
        } else if answers.insert(id, answer.body).is_some() {
            problems.push(format!("{shown}: answer it one time."));
        }
    }
    let mut requirements = Vec::new();
    for r in &ticket.requirements {
        let Some(body) = answers.remove(&r.id) else {
            problems.push(format!("{}: no answer.", r.id));
            continue;
        };
        let free = matches!(r.kind, RequirementKind::Story | RequirementKind::Part);
        let checked = check(&r.id, free, body, from, &mut problems);
        let (id, title) = (r.id.clone(), r.title.clone());
        requirements.push(Answer { id, kind: r.kind, title, checked });
    }
    let named = report.other.unwrap_or_default();
    if named.len() > OTHER_MAX {
        problems.push(format!("other: give at most {OTHER_MAX} requirements."));
    }
    let mut other = Vec::new();
    for (at, o) in named.into_iter().take(OTHER_MAX).enumerate() {
        let label = format!("other {}", at + 1);
        let text = o.text.trim().to_string();
        if text.is_empty() || text.chars().count() > OTHER_TEXT_MAX_CHARS {
            problems.push(format!("{label}: `text` has 1 to {OTHER_TEXT_MAX_CHARS} characters."));
        }
        other
            .push(OtherAnswer { text, checked: check(&label, false, o.body, from, &mut problems) });
    }
    // TCV-FR-RJPN: a ticket in free text has the requirements that the agent finds.
    let asks = |c: &Checked| c.state != AnswerState::AsksNothing;
    if !requirements.iter().map(|a| &a.checked).any(asks) && other.is_empty() && problems.is_empty()
    {
        problems.push("The report has no requirement. Report each thing that the text of the ticket asks for under `other`. Where it asks for nothing, send no report and tell the author.".to_string());
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let all = || requirements.iter().map(|a| &a.checked).chain(other.iter().map(|o| &o.checked));
    let used: BTreeSet<&str> = all().flat_map(|c| c.sources.iter().map(String::as_str)).collect();
    let unused = from
        .change_requests
        .iter()
        .filter(|c| !used.contains(c.id.as_str()))
        .map(|c| c.id.clone())
        .collect();
    let status = status_of(ticket, !all().any(|c| c.state.is_open()));
    Ok(Accepted { requirements, other, unused, status })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::factory::coverage::ticket::read_ticket;
    use serde_json::{json, Value};

    const TICKET: &str = "### S1 Ask\n\n```gherkin\nScenario: one\nScenario: two\n```\n";

    fn change(id: &str, item_id: Option<&str>) -> ChangeRequestName {
        ChangeRequestName {
            id: id.into(),
            kind: "draft",
            item_id: item_id.map(Into::into),
            name: id.into(),
        }
    }

    fn try_report(ticket: &str, report: Value) -> Result<Accepted, Vec<String>> {
        let changes = [change("d-1", Some("t1")), change("d-2", None)];
        let not_judged = [NotJudged { item_id: "t9".into(), name: "T9".into() }];
        let specifications = HashSet::from(["specs/a.md".to_string()]);
        let from = Sources {
            change_requests: &changes,
            not_judged: &not_judged,
            specifications: &specifications,
            text: &|id| format!("# {id}\n\nIt **says**\nso every time.\n\nShort.\n"),
        };
        accept(&read_ticket(ticket), serde_json::from_value(report).unwrap(), &from)
    }

    fn covered(id: &str, source: &str) -> Value {
        json!({ "id": id, "state": "covered", "sources": [source], "evidence": "It says so every time." })
    }

    // TCV-FR-GRJP, TCV-FR-KGXZ, TCV-FR-OKRW, TCV-FR-DOPS, RTC-FR-BVJB, RTC-FR-QZJV: each rule
    // of a report, with the problem that names the requirement.
    #[test]
    fn a_report_that_breaks_a_rule_names_each_problem() {
        let long = "x".repeat(301);
        let two = covered("S1.2", "d-1");
        for (name, first, problem) in [
            ("absent", json!(null), "S1.1: no answer."),
            ("unknown id", covered("S7.1", "d-1"), "S7.1: the ticket has no requirement"),
            ("twice", two.clone(), "S1.2: answer it one time."),
            (
                "no source",
                json!({ "id": "S1.1", "state": "covered", "evidence": "it says so every" }),
                "S1.1: name the",
            ),
            ("unknown source", covered("S1.1", "d-9"), "S1.1: d-9 is no change request"),
            ("not judged", covered("S1.1", "t9"), "S1.1: the item t9 has no change request"),
            (
                "no evidence",
                json!({ "id": "S1.1", "state": "covered", "sources": ["d-1"], "evidence": " " }),
                "S1.1: give `evidence`",
            ),
            (
                "an invented quote",
                json!({ "id": "S1.1", "state": "covered", "sources": ["d-1"], "evidence": "It says no." }),
                "S1.1: the words of `evidence` are not in",
            ),
            (
                "no missing part",
                json!({ "id": "S1.1", "state": "partial", "sources": ["d-1"], "evidence": "it says so every" }),
                "S1.1: say in `missing`",
            ),
            (
                "a source of nothing",
                json!({ "id": "S1.1", "state": "not_covered", "sources": ["d-1"] }),
                "S1.1: this state names no source",
            ),
            (
                "a scenario asks for something",
                json!({ "id": "S1.1", "state": "asks_nothing" }),
                "S1.1: `asks_nothing` is only for",
            ),
            (
                "long",
                json!({ "id": "S1.1", "state": "not_covered", "missing": long }),
                "S1.1: `missing` has more than 300",
            ),
        ] {
            let answers: Vec<Value> =
                [first, two.clone()].into_iter().filter(|v| !v.is_null()).collect();
            let problems =
                try_report(TICKET, json!({ "basis": "b", "requirements": answers })).unwrap_err();
            assert!(problems.iter().any(|p| p.starts_with(problem)), "{name}: {problems:?}");
        }
        let other = |text: &str| json!({ "text": text, "state": "not_covered" });
        for (named, problem) in [
            (json!([other(" ")]), "other 1: `text` has 1 to 500 characters."),
            (json!([other("a"), other(&"x".repeat(501))]), "other 2: `text` has 1 to 500"),
            (json!(vec![other("a"); 51]), "other: give at most 50 requirements."),
            (
                json!([{ "text": "a", "state": "asks_nothing" }]),
                "other 1: `asks_nothing` is only for",
            ),
        ] {
            let answers = [covered("S1.1", "d-1"), two.clone()];
            let report = json!({ "basis": "b", "requirements": answers, "other": named });
            let problems = try_report(TICKET, report).unwrap_err();
            assert!(problems.len() == 1 && problems[0].starts_with(problem), "{problems:?}");
        }
    }

    // TCV-FR-RJPN, TCV-FR-PVYK, TCV-FR-GLXE: a ticket in any form gets a result. The
    // agent finds the requirements of free text, and it can say that a part asks
    // for nothing. A report with no requirement at all is refused.
    #[test]
    fn a_ticket_in_free_text_gets_a_result() {
        let free = "A customer gets the money back at once.";
        let mixed = "### S1 Ask\n\nA customer asks.\n\n## Qualities\n\nSee the wiki.\n";
        let found = json!([{ "text": "The refund is instant.", "state": "covered", "sources": ["d-1"], "evidence": "it says so every" }]);
        let nothing = json!({ "id": "P1", "state": "asks_nothing" });
        for (name, ticket, requirements, other, status) in [
            ("free text", free, json!([]), found.clone(), "enough"),
            (
                "a story and a remark",
                mixed,
                json!([covered("S1", "d-1"), nothing]),
                json!([]),
                "enough",
            ),
        ] {
            let report = json!({ "basis": "b", "requirements": requirements, "other": other });
            assert_eq!(try_report(ticket, report).unwrap().status.as_str(), status, "{name}");
        }
        let waved = json!([{ "id": "S1", "state": "asks_nothing" }, nothing]);
        for (ticket, requirements) in [(free, json!([])), (mixed, waved)] {
            let report = json!({ "basis": "b", "requirements": requirements });
            let empty = try_report(ticket, report).unwrap_err();
            assert!(empty.len() == 1 && empty[0].starts_with("The report has no requirement."));
        }
    }

    // TCV-FR-OKRW: a quote has whole words, and enough of them to be one.
    #[test]
    fn a_quote_is_more_than_a_word_of_the_text() {
        let text = "# Refunds\n\n- The refund **completes** at once.\n\nNo limit.\n";
        for (quote, stands) in [
            ("the refund completes at once", true),
            ("The refund\ncompletes at", true),
            ("No limit", true),
            ("refund", false),
            ("the", false),
            ("he refund completes at once", false),
            ("completes at once ... no limit", true),
            ("the refund waits for support", false),
            ("**", false),
        ] {
            assert_eq!(quote_stands(quote, text), stands, "{quote:?}");
        }
    }

    // TCV-FR-UNQH, TCV-FR-TNLP, TCV-FR-KGXZ: the status comes from the ticket and
    // the answers. A task and its change request are one source, a specification
    // is one too, and a change request that no answer names is unused.
    #[test]
    fn the_status_is_computed_from_the_ticket_and_the_answers() {
        let long = format!("{TICKET}{}", "x".repeat(20_001));
        let spec = covered("S1.2", "specs/a.md");
        let none = json!({ "id": "S1.2", "state": "not_covered" });
        let part = json!({ "id": "S1.2", "state": "partial", "sources": ["d-2"], "evidence": "it says so every", "missing": "m" });
        let gap = json!([{ "text": "Fast.", "state": "not_covered" }]);
        for (name, ticket, second, other, status, unused) in [
            ("enough", TICKET, &spec, json!([]), "enough", vec!["d-2"]),
            ("a gap", TICKET, &none, json!([]), "gaps", vec!["d-2"]),
            ("a part", TICKET, &part, json!(null), "gaps", vec![]),
            ("another gap", TICKET, &spec, gap, "gaps", vec!["d-2"]),
            ("cut", long.as_str(), &spec, json!([]), "cut", vec!["d-2"]),
        ] {
            let report = json!({ "basis": "b", "requirements": [second, covered("S1.1", "t1")], "other": other });
            let done = try_report(ticket, report).unwrap();
            assert_eq!(
                (done.status.as_str(), done.unused),
                (status, unused.iter().map(|u| u.to_string()).collect()),
                "{name}"
            );
            // The answers are in the order of the ticket.
            assert_eq!(done.requirements[0].checked.sources, ["d-1"], "{name}");
        }
    }
}
