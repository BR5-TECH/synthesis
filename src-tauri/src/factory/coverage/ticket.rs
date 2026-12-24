//! TCV-FR-YCRF to TCV-FR-CTIX: the requirements of a ticket. Pure: the same
//! text always gives the same list. The form of the stories and the scenarios is
//! the one of `RMP-roadmap-proposal.md` RMP-FR-KILY, which
//! `src/components/Roadmap/featureBody.ts` reads for the surface. Both read the
//! cases of `featureBody.cases.json`.

use serde::{Deserialize, Serialize};

/// TCV-FR-CTIX: below the bound of `read_plan_issue` (PIR-FR-GYHA), because the
/// issue holds lines that are not in the ticket, for example its HLD line.
pub const TICKET_MAX_CHARS: usize = crate::tools::plan_issue_read::BODY_MAX_CHARS - 1_000;
/// The longest title of a requirement that the surface shows.
const TITLE_MAX_CHARS: usize = 160;
/// TCV-FR-NLBS: the story id of a scenario outside each story.
const NO_STORY: &str = "S0";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequirementKind {
    Scenario,
    Criterion,
    Quality,
    /// TCV-FR-GLXE: a story with no scenario.
    Story,
    /// TCV-FR-AAAI: a part in another form.
    Part,
}

/// TCV contract surface `Requirement`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Requirement {
    pub id: String,
    pub kind: RequirementKind,
    pub title: String,
    pub text: String,
}

/// The requirements of a ticket.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ticket {
    pub requirements: Vec<Requirement>,
    /// TCV-FR-CTIX.
    pub cut: bool,
}

/// An open fence: its marker, its length, whether it holds Gherkin, and its text.
struct Fence {
    marker: char,
    len: usize,
    gherkin: bool,
    text: String,
}

/// The marker, the length, and the rest of a fence line, or `None`.
fn fence_of(line: &str) -> Option<(char, usize, &str)> {
    let t = line.trim();
    let marker = t.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let len = t.chars().take_while(|c| *c == marker).count();
    let rest = t[len..].trim();
    // A line such as ```` ```code``` ```` is inline code, not a fence.
    (len >= 3 && !(marker == '`' && rest.contains('`'))).then_some((marker, len, rest))
}

/// The level and the text of a heading, or `None`.
fn heading_of(line: &str) -> Option<(usize, &str)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let line = if indent <= 3 { &line[indent..] } else { line };
    let level = line.chars().take_while(|c| *c == '#').count();
    let rest = &line[level..];
    ((1..=6).contains(&level) && rest.starts_with([' ', '\t']))
        .then(|| (level, rest.trim().trim_end_matches('#').trim_end()))
}

/// RMP-FR-KILY: the id of a story from its heading `S<n> <title>`.
fn story_of(level: usize, text: &str) -> Option<(&str, &str)> {
    let (id, title) = text.split_once(char::is_whitespace)?;
    let digits = id.strip_prefix('S')?;
    let numbered = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    (level == 3 && numbered && !title.trim().is_empty()).then(|| (id, title.trim()))
}

/// TCV-FR-QWYF: the kind of the list under a heading, or `None`.
fn section_of(text: &str) -> Option<RequirementKind> {
    let name = text.trim_end_matches(['.', ':']).trim_end().to_lowercase();
    if name.contains("acceptance criteria") {
        Some(RequirementKind::Criterion)
    } else {
        (name == "qualities").then_some(RequirementKind::Quality)
    }
}

/// RMP-FR-KILY: a section of a feature body that ends the story before it.
fn ends_story(level: usize, text: &str) -> bool {
    level <= 3 || ends_section(text)
}

fn ends_section(text: &str) -> bool {
    let name = text.trim_end_matches(['.', ':']).to_lowercase();
    ["qualities", "out of scope", "open questions"].contains(&name.as_str())
}

/// TCV-FR-OCUS: a line that stands for the heading of a section, with the text
/// that follows on the same line: a bold label, a line that ends with a colon,
/// or a line with no indent that is the name alone, such as `High-Level
/// Acceptance Criteria`.
fn label_line(line: &str) -> Option<(&str, &str)> {
    let t = line.trim();
    if list_item(line).is_some() {
        return None;
    }
    // The mark of a Jira heading: `h3. Out of Scope`.
    let jira = |rest: &str| rest.starts_with(['1', '2', '3', '4', '5', '6']);
    let t = t
        .strip_prefix('h')
        .filter(|r| jira(r))
        .and_then(|r| r[1..].strip_prefix(". "))
        .unwrap_or(t);
    let bold = t.strip_prefix("**").and_then(|rest| rest.split_once("**"));
    let lower = t.to_lowercase();
    let alone = ends_section(t)
        || (lower.ends_with("acceptance criteria") && t.split_whitespace().count() <= 3);
    let alone = alone && !line.starts_with([' ', '\t']);
    let (label, rest) = match bold {
        Some(parts) => parts,
        None if alone || t.ends_with(':') => (t, ""),
        None => return None,
    };
    let label = label.trim_matches(['*', '_', ':', ' ']);
    (section_of(label).is_some() || ends_section(label))
        .then(|| (label, rest.trim_start_matches([':', ' '])))
}

/// TCV-FR-OCUS: whether a text says only that there is none.
fn says_none(text: &str) -> bool {
    let t = text.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    ["none", "n/a", "nothing", "not applicable"].contains(&t.as_str())
}

/// TCV-FR-OCUS: whether a line is the full sentence that the scenarios are the
/// acceptance criteria. A line that only names both is a requirement.
fn says_scenarios(line: &str) -> bool {
    let t = line.to_lowercase();
    let words = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    let kept: Vec<&str> =
        words.filter(|w| !["the", "above", "below", "also"].contains(w)).collect();
    list_item(line).is_none()
        && (kept == ["scenarios", "are", "acceptance", "criteria"]
            || kept == ["acceptance", "criteria", "are", "scenarios"])
}

/// TCV-FR-AAAI: a line that starts a scenario in some form, in any place.
/// `Example:` is one only inside a Gherkin fence.
fn is_case_line(line: &str, gherkin: bool) -> bool {
    let bare = |text: &str| text.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    // The mark of a list item stands before the word: `1. Scenario:`.
    let t = bare(list_item(line).map_or(line, |(_, item)| item));
    // A number or a mark can stand before the colon: `Scenario 2:`.
    let mark = |c: char| c.is_ascii_digit() || "*_ .#-".contains(c);
    let starts = |name: &str| {
        t.strip_prefix(name).is_some_and(|r| r.trim_start_matches(mark).starts_with(':'))
    };
    ["scenario", "scenario outline", "scenario template"].into_iter().any(starts)
        || (gherkin && starts("example"))
}

/// The indent and the text of a list item, or `None`.
fn list_item(line: &str) -> Option<(usize, &str)> {
    let t = line.trim_start();
    let indent = line.len() - t.len();
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let rest = match digits {
        0 => t.strip_prefix(['-', '*', '+'])?,
        _ => t[digits..].strip_prefix(['.', ')'])?,
    };
    rest.starts_with([' ', '\t']).then(|| (indent, rest.trim()))
}

fn title(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    if line.chars().count() <= TITLE_MAX_CHARS {
        return line.to_string();
    }
    let kept: String = line.chars().take(TITLE_MAX_CHARS - 1).collect();
    format!("{}…", kept.trim_end())
}

/// TCV-FR-AAAI: what is known of the section that is read now.
struct Section {
    name: String,
    /// It has a list item, or it says that there is none.
    settled: bool,
    /// Its text, which is one requirement where it has no list.
    text: String,
}

/// One story, with the place in the list that it takes where it has no scenario.
struct Story {
    id: String,
    title: String,
    text: String,
    scenarios: usize,
    /// It holds a scenario, or a part that stands for one.
    settled: bool,
    at: usize,
}

#[derive(Default)]
struct Reader {
    out: Ticket,
    stories: Vec<Story>,
    outside: usize,
    criteria: usize,
    qualities: usize,
    parts: usize,
    /// The requirement that takes the next lines.
    open: bool,
    /// The section that is read now.
    section: Option<Section>,
}

impl Reader {
    fn push(&mut self, id: String, kind: RequirementKind, title: String, text: &str) {
        self.out.requirements.push(Requirement { id, kind, title, text: text.to_string() });
        self.open = true;
    }

    fn story(&mut self, id: Option<&str>) -> Option<&mut Story> {
        id.and_then(|id| self.stories.iter_mut().find(|s| s.id == id))
    }

    fn scenario(&mut self, story: Option<&str>, name: &str, line: &str) {
        let count = match self.story(story) {
            Some(s) => {
                s.settled = true;
                s.scenarios += 1;
                s.scenarios
            }
            None => {
                self.outside += 1;
                self.outside
            }
        };
        let id = format!("{}.{count}", story.unwrap_or(NO_STORY));
        self.push(id, RequirementKind::Scenario, title(name), line.trim());
    }

    fn item(&mut self, kind: RequirementKind, text: &str) {
        let id = if kind == RequirementKind::Quality {
            self.qualities += 1;
            format!("Q{}", self.qualities)
        } else {
            self.criteria += 1;
            format!("AC{}", self.criteria)
        };
        self.push(id, kind, title(text), text);
    }

    /// TCV-FR-AAAI: a part in another form is one requirement as it stands.
    fn part(&mut self, name: &str, text: &str) {
        self.parts += 1;
        self.push(format!("P{}", self.parts), RequirementKind::Part, title(name), text.trim());
    }

    /// TCV-FR-AAAI: a scenario in another form, which takes the lines after it.
    fn case(&mut self, story: Option<&str>, line: &str) {
        if let Some(story) = self.story(story) {
            story.settled = true;
        }
        let item = list_item(line).map_or(line, |(_, item)| item);
        let name = item.trim_start_matches(|c: char| !c.is_alphanumeric()).to_string();
        self.part(&name, line);
    }

    /// TCV-FR-AAAI: the text of a section with no list is one requirement.
    fn end_section(&mut self) {
        let Some(section) = self.section.take().filter(|s| !s.settled) else { return };
        // A line that only opens a list, such as `These must hold:`, asks nothing.
        let mut lines = section.text.lines().filter(|l| l.chars().any(char::is_alphanumeric));
        let first = lines.next();
        let opens = first.is_some_and(|l| l.trim_end().ends_with(':')) && lines.next().is_none();
        if first.is_some() && !opens {
            self.part(&section.name, &section.text);
        }
        self.open = false;
    }

    fn settle(&mut self) {
        if let Some(section) = self.section.as_mut() {
            section.settled = true;
        }
    }

    fn section_text(&mut self, line: &str) {
        if let Some(section) = self.section.as_mut() {
            section.text.push_str(line);
            section.text.push('\n');
        }
    }

    /// One more line of the open requirement.
    fn more(&mut self, line: &str) {
        if let Some(last) = self.out.requirements.last_mut().filter(|_| self.open) {
            last.text.push('\n');
            last.text.push_str(line.trim_end());
        }
    }
}

/// TCV-FR-YCRF, TCV-FR-NLBS, TCV-FR-QWYF, TCV-FR-GLXE, TCV-FR-CTIX.
pub fn read_ticket(text: &str) -> Ticket {
    let mut r = Reader::default();
    let mut story: Option<String> = None;
    let mut section: Option<RequirementKind> = None;
    let mut section_name = String::new();
    let mut section_level = 0;
    let mut heading_level = 0;
    let mut base: Option<usize> = None;
    let mut fence: Option<Fence> = None;
    let mut blank = false;
    // The indent of a list item that is a scenario, while its lines are read.
    let mut case_item: Option<usize> = None;
    // The section stands under a heading, and not under a label.
    let mut headed = false;
    // The lines are out of scope, until the next heading or section.
    let mut aside = false;
    for line in text.lines() {
        // TCV-FR-GLXE: the heading that ends a story is no part of its text.
        let ends = fence.is_none() && heading_of(line).is_some_and(|(l, name)| ends_story(l, name));
        if let Some(s) = r.story(story.as_deref()).filter(|_| !ends) {
            s.text.push_str(line);
            s.text.push('\n');
        }
        if let Some(open) = fence.as_mut() {
            open.text.push_str(line);
            open.text.push('\n');
            let ends = fence_of(line).is_some_and(|(m, len, rest)| {
                m == open.marker && len >= open.len && rest.is_empty()
            });
            if ends {
                r.open = r.open && (!open.gherkin || case_item.is_some());
                fence = None;
            } else if let Some(name) =
                line.trim_start().strip_prefix("Scenario:").filter(|_| open.gherkin)
            {
                r.scenario(story.as_deref(), name.trim(), line);
            } else if open.gherkin && line.trim_start().starts_with('#') {
                // A comment of Gherkin holds no case.
                r.more(line);
            } else if is_case_line(line, open.gherkin) {
                r.case(story.as_deref(), line);
            } else {
                r.section_text(line);
                r.more(line);
            }
            continue;
        }
        // TCV-FR-KIJZ: the lines under a scenario in a list are its steps.
        let indent = line.len() - line.trim_start().len();
        case_item = case_item.filter(|item| line.trim().is_empty() || indent > *item);
        if let Some((marker, len, info)) = fence_of(line) {
            // The first word of the info string is the language.
            let end = info.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'));
            let language = info[..end.unwrap_or(info.len())].to_lowercase();
            let gherkin = matches!(language.as_str(), "gherkin" | "feature");
            r.open = r.open && (!gherkin || case_item.is_some());
            fence = Some(Fence { marker, len, gherkin, text: String::new() });
            continue;
        }
        if case_item.is_some() {
            r.more(line);
            continue;
        }
        if is_case_line(line, false) {
            case_item = list_item(line).map(|_| indent);
            r.end_section();
            // A scenario in a heading takes the lines under it, a list too.
            if heading_of(line).is_some() {
                section = None;
            }
            r.case(story.as_deref(), line);
            continue;
        }
        let heading = heading_of(line);
        // A label inside an item that names what is out of scope ends nothing.
        let label = label_line(line)
            .filter(|_| heading.is_none())
            .filter(|(name, _)| indent == 0 || section_of(name).is_some());
        // A label stands under its heading, and it ends no story.
        let label_level = if heading_level == 0 { 6 } else { heading_level };
        let named = heading.or(label.map(|(name, _)| (label_level, name)));
        if let Some((level, name)) = named {
            heading_level = if label.is_some() { heading_level } else { level };
            r.open = false;
            base = None;
            // TCV-FR-XMPY: a part that is out of scope inside a section. The next
            // sub-heading is in the section again.
            let inside = headed && section.is_some() && (label.is_some() || level > section_level);
            aside = false;
            if inside && ends_section(name) && section_of(name).is_none() {
                r.end_section();
                // A label with its text on the same line names nothing after it.
                aside = label.is_none_or(|(_, rest)| rest.is_empty());
                if label.is_none() {
                    story = None;
                }
                continue;
            }
            // TCV-FR-QWYF: a deeper heading divides the section and does not end it.
            let divides = level > section_level
                && section_of(name).is_none()
                && story_of(level, name).is_none()
                && !ends_section(name);
            r.end_section();
            if !divides {
                section = section_of(name);
                section_level = level;
                headed = label.is_none();
            }
            if section.is_some() {
                if !divides {
                    section_name = name.to_string();
                }
                r.section =
                    Some(Section { name: name.to_string(), settled: false, text: String::new() });
            }
            if let Some((_, rest)) = label {
                if says_none(rest) {
                    r.settle();
                } else {
                    // The text on the line of a label stands before its list.
                    r.section_text(rest);
                }
                continue;
            }
            if let Some((id, title)) = story_of(level, name) {
                if !r.stories.iter().any(|s| s.id == id) {
                    r.stories.push(Story {
                        id: id.to_string(),
                        title: title.to_string(),
                        text: String::new(),
                        scenarios: 0,
                        settled: false,
                        at: r.out.requirements.len(),
                    });
                }
                story = Some(id.to_string());
            } else if ends_story(level, name) {
                story = None;
            }
            continue;
        }
        let Some(kind) = section.filter(|_| !aside) else {
            // TCV-FR-AAAI: a scenario in another form takes the lines after it.
            let last = r.out.requirements.last().map(|q| q.kind);
            if last == Some(RequirementKind::Part) {
                r.more(line);
            }
            continue;
        };
        if says_none(line) || says_scenarios(line) {
            r.open = false;
            continue;
        }
        match list_item(line) {
            Some((indent, item)) if indent <= *base.get_or_insert(indent) && !item.is_empty() => {
                // TCV-FR-AAAI: text before the list is a requirement of its own.
                r.end_section();
                r.item(kind, item)
            }
            _ => {
                // A paragraph after the list is no part of its last item. It is
                // the text of a new section with the same name.
                let outside = line.len() - line.trim_start().len() <= base.unwrap_or(0);
                if blank && outside && !line.trim().is_empty() && r.section.is_none() {
                    r.open = false;
                    r.section = Some(Section {
                        name: section_name.clone(),
                        settled: false,
                        text: String::new(),
                    });
                }
                r.section_text(line);
                if r.section.is_none() {
                    r.more(line)
                }
            }
        }
        blank = line.trim().is_empty();
    }
    r.end_section();
    if let Some(open) = fence {
        r.part("A code block that is not closed", &open.text);
    }
    // TCV-FR-GLXE: a story with no scenario is one requirement, in its place.
    for s in std::mem::take(&mut r.stories).into_iter().rev().filter(|s| !s.settled) {
        let (kind, text) = (RequirementKind::Story, s.text.trim().to_string());
        let requirement = Requirement { id: s.id, kind, title: title(&s.title), text };
        r.out.requirements.insert(s.at, requirement);
    }
    for requirement in &mut r.out.requirements {
        requirement.text.truncate(requirement.text.trim_end().len());
    }
    r.out.cut = text.chars().count() > TICKET_MAX_CHARS;
    r.out
}

#[cfg(test)]
mod tests {
    use super::*;

    // RMP-FR-KILY, TCV-FR-NLBS, TCV-FR-GLXE: the surface and this module read
    // the same stories and the same scenarios.
    #[test]
    fn the_stories_and_scenarios_are_those_of_the_shared_cases() {
        const CASES: &str =
            include_str!("../../../../src/components/Roadmap/featureBody.cases.json");
        let cases: Vec<serde_json::Value> = serde_json::from_str(CASES).unwrap();
        assert!(cases.len() >= 6);
        for case in cases {
            let ticket = read_ticket(case["body"].as_str().unwrap());
            let found: Vec<[&str; 2]> = ticket
                .requirements
                .iter()
                .filter(|r| r.kind == RequirementKind::Scenario)
                .map(|r| [r.id.as_str(), r.title.as_str()])
                .collect();
            assert_eq!(serde_json::json!(found), case["scenarios"], "{}", case["name"]);
            let stories: Vec<&str> = ticket
                .requirements
                .iter()
                .filter(|r| r.kind == RequirementKind::Story)
                .map(|r| r.id.as_str())
                .collect();
            assert_eq!(serde_json::json!(stories), case["noScenario"], "{}", case["name"]);
        }
    }

    // TCV-FR-YCRF, TCV-FR-QWYF: the criteria and the qualities, in the order of
    // the text, each with its nested items. A scenario keeps its steps.
    #[test]
    fn a_ticket_gives_its_requirements_in_order() {
        let text = "Summary.\n\n## High-Level Acceptance Criteria\n\n- One.\n  - nested\n1. Two.\n\nAfter.\n\n## Scope\n\n- not one\n\n### S1 Ask\n\n```gherkin\nScenario: a\n  Given b\n```\n\n## Qualities\n\n* Fast.\n\n## Out of scope\n\n- never";
        let ticket = read_ticket(text);
        let found: Vec<(&str, &str)> =
            ticket.requirements.iter().map(|r| (r.id.as_str(), r.text.as_str())).collect();
        assert_eq!(
            found,
            [
                ("AC1", "One.\n  - nested"),
                ("AC2", "Two."),
                ("P1", "After."),
                ("S1.1", "Scenario: a\n  Given b"),
                ("Q1", "Fast."),
            ]
        );
        assert!(!ticket.cut);
    }

    // TCV-FR-AAAI, TCV-FR-QWYF, TCV-FR-OCUS, TCV-FR-GLXE: any form of a ticket is
    // read. A part in another form is one requirement as it stands, so nothing is
    // lost and the author has nothing to rewrite.
    #[test]
    fn a_part_in_another_form_is_a_requirement_too() {
        let story = "### S1 Ask\n\n```gherkin\nScenario: one\n```\n\n";
        for (name, text, expected) in [
            (
                "outline",
                "```gherkin\nScenario Outline: many\n  Given <a>\n```",
                vec!["P1 Scenario Outline: many"],
            ),
            (
                "table",
                "## Acceptance criteria\n\n| a | b |\n| --- | --- |\n| c | d |",
                vec!["P1 Acceptance criteria"],
            ),
            (
                "sub-headings",
                "## Acceptance criteria\n\n### Backend\n- a\n\n#### Security\n- b\n\n## Notes\n- c",
                vec!["AC1 a", "AC2 b"],
            ),
            (
                "a sub-heading with no list",
                "## Acceptance criteria\n- a\n\n### Backend\ntext",
                vec!["AC1 a", "P1 Backend"],
            ),
            ("a label", "Acceptance criteria:\n- a", vec!["AC1 a"]),
            ("a fence with no language", "```\nScenario: two\n```", vec!["P1 Scenario: two"]),
            ("lower case", "```gherkin\nscenario: two\n```", vec!["P1 scenario: two"]),
            (
                "no fence",
                "**Scenario:** two\n- Scenario Outline: three\n1. Scenario: four",
                vec!["P1 Scenario:** two", "P2 Scenario Outline: three", "P3 Scenario: four"],
            ),
            (
                "scenarios in the list",
                "## Acceptance criteria\n1. **Scenario: two**\n   - Given b\n\n   - Then c\n2. Scenario: three\n3. a",
                vec!["P1 Scenario: two**", "P2 Scenario: three", "AC1 a"],
            ),
            (
                "out of scope under a label",
                "Acceptance criteria:\n- a\n\nOut of scope:\n- b\n\n**Acceptance criteria**\n- c\n\n**Open questions**\n- d",
                vec!["AC1 a", "AC2 c"],
            ),
            (
                "a part that is out of scope",
                "## Acceptance criteria\n### A\n- a\n  Open questions:\n  - who\n- b\n\nOut of scope:\n- no\n\n### B\n- c\n\n**Out of scope:** more.\n- d\n### Out of scope\n- no\n### C\n- e\n## Out of scope\n- no\n### D\n- no",
                vec!["AC1 a", "AC2 b", "AC3 c", "AC4 d", "AC5 e"],
            ),
            (
                "steps in a fence of an item",
                "1. Scenario: two\n   ```gherkin\n   Given b\n   ```\n   - and c",
                vec!["P1 Scenario: two"],
            ),
            (
                "Jira headings",
                "h3. Acceptance Criteria\n- a\n\nh3. Out of Scope\n- b",
                vec!["AC1 a"],
            ),
            ("a scenario heading", "#### Scenario: two\n- a step", vec!["P1 Scenario: two"]),
            (
                "a number",
                "Scenario 2: two\n\n```gherkin\nScenario 3: three\n```",
                vec!["P1 Scenario 2: two", "P2 Scenario 3: three"],
            ),
            (
                "a label and a heading",
                "**Acceptance criteria**\n\n#### Backend\n- a",
                vec!["AC1 a"],
            ),
            (
                "a label with text",
                "**Acceptance criteria:** it is instant.",
                vec!["P1 Acceptance criteria"],
            ),
            ("a list in a fence", "## Qualities\n\n```\n- a\n```", vec!["P1 Qualities"]),
            ("an underlined heading", "Acceptance criteria\n===\n- a", vec!["AC1 a"]),
            ("nothing", "## Qualities\n\nNone.\n\n## Acceptance criteria\n- None\n", vec![]),
            ("nothing on the line", "**Acceptance criteria:** N/A", vec![]),
            (
                "the scenarios are it",
                "## Acceptance criteria\n\nThe scenarios are the acceptance criteria.",
                vec![],
            ),
            (
                "a paragraph and a rule",
                "## Acceptance criteria\n\nThe refund is instant.\n\n---\n",
                vec!["P1 Acceptance criteria"],
            ),
            (
                "an item that names both",
                "## Acceptance criteria\n- No scenarios and no acceptance criteria.\n- b",
                vec!["AC1 No scenarios and no acceptance criteria.", "AC2 b"],
            ),
            (
                "none and a sentence",
                "## Qualities\n\nNone.\n\nThe refund takes 2 seconds.",
                vec!["P1 Qualities"],
            ),
            (
                "a line that opens the list",
                "## Acceptance criteria\n\nThese must hold:\n\n- a",
                vec!["AC1 a"],
            ),
            (
                "a rule before the list",
                "## Acceptance criteria\n\nAll within 2 seconds.\n\n- a",
                vec!["P1 Acceptance criteria", "AC1 a"],
            ),
            (
                "a wrapped item",
                "## Scope\n- the check of the\n  acceptance criteria\n- not one",
                vec![],
            ),
            ("a comment", "```gherkin\n# Scenario: old\n```", vec![]),
            ("a sentence", "This scenario: is prose about a scenario.", vec![]),
            ("empty section", "## Acceptance criteria\n\n## Notes\n\ntext", vec![]),
            (
                "open fence",
                "```text\n## Acceptance criteria\n- a",
                vec!["P1 A code block that is not closed"],
            ),
            ("inline code", "```a``` text\n\n## Acceptance criteria\n- a", vec!["AC1 a"]),
            ("words after", "  ## Acceptance criteria (draft)\n- [ ] a", vec!["AC1 [ ] a"]),
            (
                "stories in their place",
                "### S2 Decide\n\nText.\n\n### S3 Pay\n\nText.\n\n## Qualities\n- a",
                vec!["S2 Decide", "S3 Pay", "Q1 a"],
            ),
        ] {
            let ticket = read_ticket(&format!("{story}{text}"));
            let found: Vec<String> = ticket
                .requirements
                .iter()
                .skip(1)
                .map(|r| format!("{} {}", r.id, r.title))
                .collect();
            assert_eq!(found, expected, "{name}");
        }
        // The text of each is whole, and holds nothing of the next part.
        let kept = read_ticket("### S2 Decide\n\nText.\n\n## Acceptance criteria\n\n| a | b |\n\n#### Scenario: two\n- a step\n");
        let texts: Vec<&str> = kept.requirements.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, ["Text.", "| a | b |", "#### Scenario: two\n- a step"]);
        assert_eq!(read_ticket("```text\nopen").requirements[0].text, "open");
        let steps = read_ticket("1. Scenario: two\n   ```gherkin\n   Given b\n   ```\n   - and c");
        assert_eq!(steps.requirements[0].text, "1. Scenario: two\n   Given b\n   - and c");
    }

    // TCV-FR-CTIX: one character over the bound of the plan tool is cut.
    #[test]
    fn a_ticket_over_the_bound_is_cut() {
        for (chars, cut) in [(TICKET_MAX_CHARS, false), (TICKET_MAX_CHARS + 1, true)] {
            assert_eq!(read_ticket(&"é".repeat(chars)).cut, cut, "{chars}");
        }
    }
}
