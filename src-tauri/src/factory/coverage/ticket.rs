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
}

/// TCV contract surface `Requirement`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Requirement {
    pub id: String,
    pub kind: RequirementKind,
    pub title: String,
    pub text: String,
}

/// The requirements of a ticket, and what it lacks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ticket {
    pub requirements: Vec<Requirement>,
    /// TCV-FR-GLXE.
    pub missing: Vec<String>,
    /// TCV-FR-AAAI.
    pub unread: Vec<String>,
    /// TCV-FR-CTIX.
    pub cut: bool,
}

/// An open fence: its marker, its length, and whether it holds Gherkin.
struct Fence {
    marker: char,
    len: usize,
    gherkin: bool,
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
fn story_of(level: usize, text: &str) -> Option<&str> {
    let (id, title) = text.split_once(char::is_whitespace)?;
    let digits = id.strip_prefix('S')?;
    let numbered = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    (level == 3 && numbered && !title.trim().is_empty()).then_some(id)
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
    let bold = t.strip_prefix("**").and_then(|rest| rest.split_once("**"));
    let lower = t.to_lowercase();
    let alone = lower == "qualities"
        || (lower.ends_with("acceptance criteria") && t.split_whitespace().count() <= 3);
    let alone = alone && !line.starts_with([' ', '\t']);
    let (label, rest) = match bold {
        Some(parts) => parts,
        None if alone || t.ends_with(':') => (t, ""),
        None => return None,
    };
    let label = label.trim_matches(['*', '_', ':', ' ']);
    section_of(label).is_some().then(|| (label, rest.trim_start_matches([':', ' '])))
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
    let t = line.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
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
    /// It came from a label, so a list must follow it.
    label: bool,
    /// It has text that is no list item.
    text: bool,
    /// It has a list item.
    items: bool,
    /// It says that there is none, or what it lost is named already.
    none: bool,
}

#[derive(Default)]
struct Reader {
    out: Ticket,
    /// The story ids in the order of the text, each with its scenarios.
    stories: Vec<(String, usize)>,
    outside: usize,
    criteria: usize,
    qualities: usize,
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

    fn scenario(&mut self, story: Option<&str>, name: &str, line: &str) {
        let count = match story.and_then(|s| self.stories.iter_mut().find(|(id, _)| id == s)) {
            Some((_, count)) => count,
            None => &mut self.outside,
        };
        *count += 1;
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

    /// TCV-FR-AAAI: a section with text and no list item is not read, and a label
    /// with nothing after it lost its list. `divided` is true where a deeper
    /// heading follows, which can hold the list of the label.
    fn end_section(&mut self, divided: bool) {
        let Some(section) = self.section.take().filter(|s| !s.items) else { return };
        if section.text || (section.label && !divided && !section.none) {
            self.out.unread.push(format!("{} has no list", title(&section.name)));
        }
    }

    /// TCV-FR-AAAI: a scenario that is not in the form is named, and not lost.
    fn unread_case(&mut self, line: &str) {
        self.open = false;
        self.out.unread.push(title(line.trim()));
    }

    fn mark(&mut self, change: impl FnOnce(&mut Section)) {
        if let Some(section) = self.section.as_mut() {
            change(section);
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
    let mut section_level = 0;
    let mut heading_level = 0;
    let mut base: Option<usize> = None;
    let mut fence: Option<Fence> = None;
    let mut blank = false;
    for line in text.lines() {
        if let Some(open) = &fence {
            let ends = fence_of(line).is_some_and(|(m, len, rest)| {
                m == open.marker && len >= open.len && rest.is_empty()
            });
            if ends {
                r.open = r.open && !open.gherkin;
                fence = None;
            } else if let Some(name) =
                line.trim_start().strip_prefix("Scenario:").filter(|_| open.gherkin)
            {
                r.scenario(story.as_deref(), name.trim(), line);
            } else if open.gherkin && line.trim_start().starts_with('#') {
                // A comment of Gherkin holds no case.
                r.more(line);
            } else if is_case_line(line, open.gherkin) {
                r.unread_case(line);
            } else {
                r.more(line);
            }
            continue;
        }
        if let Some((marker, len, info)) = fence_of(line) {
            // The first word of the info string is the language.
            let end = info.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'));
            let language = info[..end.unwrap_or(info.len())].to_lowercase();
            let gherkin = matches!(language.as_str(), "gherkin" | "feature");
            r.open = r.open && !gherkin;
            if !gherkin {
                r.mark(|s| s.text = true);
            }
            fence = Some(Fence { marker, len, gherkin });
            continue;
        }
        if is_case_line(line, false) {
            r.unread_case(line);
            continue;
        }
        let heading = heading_of(line);
        let label = label_line(line).filter(|_| heading.is_none());
        // A label stands under its heading, and it ends no story.
        let label_level = if heading_level == 0 { 6 } else { heading_level };
        let named = heading.or(label.map(|(name, _)| (label_level, name)));
        if let Some((level, name)) = named {
            heading_level = if label.is_some() { heading_level } else { level };
            r.open = false;
            base = None;
            // TCV-FR-QWYF: a deeper heading divides the section and does not end it.
            let divides = level > section_level
                && section_of(name).is_none()
                && story_of(level, name).is_none()
                && !ends_section(name);
            r.end_section(divides);
            if !divides {
                section = section_of(name);
                section_level = level;
            }
            if section.is_some() {
                r.section = Some(Section {
                    name: name.to_string(),
                    label: label.is_some(),
                    text: false,
                    items: false,
                    none: false,
                });
            }
            if let Some((_, rest)) = label {
                if !rest.is_empty() {
                    r.mark(|s| s.none = true);
                    if !says_none(rest) {
                        r.out.unread.push(title(line.trim()));
                    }
                }
                continue;
            }
            if let Some(id) = story_of(level, name) {
                if !r.stories.iter().any(|(known, _)| known == id) {
                    r.stories.push((id.to_string(), 0));
                }
                story = Some(id.to_string());
            } else if ends_story(level, name) {
                story = None;
            }
            continue;
        }
        let Some(kind) = section else { continue };
        if says_none(line) || says_scenarios(line) {
            r.mark(|s| s.none = true);
            r.open = false;
            continue;
        }
        // A line of marks alone, such as the rule of a table, is no text.
        if line.chars().any(char::is_alphanumeric) {
            r.mark(|s| s.text = true);
        }
        match list_item(line) {
            Some((indent, item)) if indent <= *base.get_or_insert(indent) && !item.is_empty() => {
                r.mark(|s| s.items = true);
                r.item(kind, item)
            }
            _ => {
                // A paragraph after the list is no part of its last item.
                let outside = line.len() - line.trim_start().len() <= base.unwrap_or(0);
                if blank && outside && !line.trim().is_empty() {
                    r.open = false;
                }
                r.more(line)
            }
        }
        blank = line.trim().is_empty();
    }
    r.end_section(false);
    if fence.is_some() {
        r.out.unread.push("a code block that is not closed".to_string());
    }
    for requirement in &mut r.out.requirements {
        requirement.text.truncate(requirement.text.trim_end().len());
    }
    r.out.missing = if r.stories.is_empty() {
        vec!["stories".to_string()]
    } else {
        r.stories.iter().filter(|(_, n)| *n == 0).map(|(id, _)| id.clone()).collect()
    };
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
            assert_eq!(serde_json::json!(ticket.missing), case["missing"], "{}", case["name"]);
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
                ("S1.1", "Scenario: a\n  Given b"),
                ("Q1", "Fast."),
            ]
        );
        assert!(!ticket.cut && ticket.missing.is_empty());
    }

    // TCV-FR-AAAI, TCV-FR-QWYF, TCV-FR-OCUS: no part that can hold a requirement goes without a
    // word, and the forms of a heading that authors write are read.
    #[test]
    fn a_part_that_is_not_in_the_form_is_named() {
        let story = "### S1 Ask\n\n```gherkin\nScenario: one\n```\n\n";
        for (name, text, criteria, unread) in [
            (
                "outline",
                "```gherkin\nScenario Outline: many\n```",
                0,
                vec!["Scenario Outline: many"],
            ),
            (
                "table",
                "## Acceptance criteria\n\n| a | b |\n",
                0,
                vec!["Acceptance criteria has no list"],
            ),
            (
                "sub-headings",
                "## Acceptance criteria\n\n### Backend\n- a\n\n#### Security\n- b\n\n## Notes\n- c",
                2,
                vec![],
            ),
            (
                "a sub-heading with no list",
                "## Acceptance criteria\n- a\n\n### Backend\ntext",
                1,
                vec!["Backend has no list"],
            ),
            ("a label", "Acceptance criteria:\n- a", 1, vec![]),
            ("a fence with no language", "```\nScenario: two\n```", 0, vec!["Scenario: two"]),
            ("lower case", "```gherkin\nscenario: two\n```", 0, vec!["scenario: two"]),
            (
                "no fence",
                "**Scenario:** two\n- Scenario Outline: three",
                0,
                vec!["**Scenario:** two", "- Scenario Outline: three"],
            ),
            ("a scenario heading", "#### Scenario: two\n- a step", 0, vec!["#### Scenario: two"]),
            (
                "a number",
                "Scenario 2: two\n\n```gherkin\nScenario 3: three\n```",
                0,
                vec!["Scenario 2: two", "Scenario 3: three"],
            ),
            ("a label and a heading", "**Acceptance criteria**\n\n#### Backend\n- a", 1, vec![]),
            (
                "a label with text",
                "**Acceptance criteria:** it is instant.",
                0,
                vec!["**Acceptance criteria:** it is instant."],
            ),
            (
                "a list in a fence",
                "## Qualities\n\n```\n- a\n```",
                0,
                vec!["Qualities has no list"],
            ),
            ("an underlined heading", "Acceptance criteria\n===\n- a", 1, vec![]),
            ("nothing", "## Qualities\n\nNone.\n\n## Acceptance criteria\n- None\n", 0, vec![]),
            ("nothing on the line", "**Acceptance criteria:** N/A", 0, vec![]),
            (
                "the scenarios are it",
                "## Acceptance criteria\n\nThe scenarios are the acceptance criteria.",
                0,
                vec![],
            ),
            ("a table with its rule", "## Acceptance criteria\n\n| a | b |\n| --- | --- |\n| c | d |", 0, vec!["Acceptance criteria has no list"]),
            ("a paragraph and a rule", "## Acceptance criteria\n\nThe refund is instant.\n\n---\n", 0, vec!["Acceptance criteria has no list"]),
            ("an item that names both", "## Acceptance criteria\n- A feature with no scenarios and no acceptance criteria is incomplete.\n- b", 2, vec![]),
            ("none and a sentence", "## Qualities\n\nNone.\n\nThe refund takes 2 seconds.", 0, vec!["Qualities has no list"]),
            ("a wrapped item", "## Scope\n- the check of the\n  acceptance criteria\n- not one", 0, vec![]),
            ("a comment", "```gherkin\n# Scenario: old\n```", 0, vec![]),
            ("a sentence", "This scenario: is prose about a scenario.", 0, vec![]),
            ("empty section", "## Acceptance criteria\n\n## Notes\n\ntext", 0, vec![]),
            (
                "open fence",
                "```text\n## Acceptance criteria\n- a",
                0,
                vec!["a code block that is not closed"],
            ),
            ("inline code", "```a``` text\n\n## Acceptance criteria\n- a", 1, vec![]),
            ("bold line", "**Acceptance Criteria:**\n- a\n- b", 2, vec![]),
            ("words after", "  ## Acceptance criteria (draft)\n- [ ] a", 1, vec![]),
        ] {
            let ticket = read_ticket(&format!("{story}{text}"));
            assert_eq!(ticket.unread, unread, "{name}");
            assert_eq!(ticket.requirements.len(), 1 + criteria, "{name}");
        }
    }

    // TCV-FR-CTIX: one character over the bound of the plan tool is cut.
    #[test]
    fn a_ticket_over_the_bound_is_cut() {
        for (chars, cut) in [(TICKET_MAX_CHARS, false), (TICKET_MAX_CHARS + 1, true)] {
            assert_eq!(read_ticket(&"é".repeat(chars)).cut, cut, "{chars}");
        }
    }
}
