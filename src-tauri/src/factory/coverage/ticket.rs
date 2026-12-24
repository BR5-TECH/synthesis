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

/// TCV-FR-QWYF: the text of a line that stands for the heading of a section: it
/// is all bold, or it ends with a colon.
fn label_line(line: &str) -> Option<&str> {
    let t = line.trim();
    let bare = t.trim_end_matches(':');
    let bold = bare.strip_prefix("**").and_then(|b| b.strip_suffix("**"));
    let label = bold.or_else(|| t.ends_with(':').then_some(bare))?;
    let label = label.trim_matches(['*', '_', ':', ' ']);
    (list_item(line).is_none() && section_of(label).is_some()).then_some(label)
}

/// TCV-FR-AAAI: a line that starts a scenario in some form, in any place.
/// `Example:` is one only inside a Gherkin fence.
fn is_case_line(line: &str, gherkin: bool) -> bool {
    let t = line.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let starts = |name: &str| {
        t.strip_prefix(name).is_some_and(|r| r.trim_start_matches(['*', '_', ' ']).starts_with(':'))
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
    /// The section that is read now: its heading, whether it has text, and
    /// whether it has an item.
    section: Option<(String, bool, bool)>,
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

    /// TCV-FR-AAAI: a section with text and no list item is not read.
    fn end_section(&mut self) {
        if let Some((name, true, false)) = self.section.take() {
            self.out.unread.push(format!("{} has no list", title(&name)));
        }
    }

    /// TCV-FR-AAAI: a scenario that is not in the form is named, and not lost.
    fn unread_case(&mut self, line: &str) {
        self.open = false;
        self.out.unread.push(title(line.trim()));
    }

    fn start_section(&mut self, name: &str) {
        self.section = Some((name.to_string(), false, false));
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
            fence = Some(Fence { marker, len, gherkin });
            continue;
        }
        // A label names a section and ends no story.
        if let Some((level, name)) = heading_of(line).or(label_line(line).map(|name| (6, name))) {
            r.open = false;
            base = None;
            r.end_section();
            // TCV-FR-QWYF: a deeper heading divides the section and does not end it.
            let divides = level > section_level
                && section_of(name).is_none()
                && story_of(level, name).is_none()
                && !ends_section(name);
            if !divides {
                section = section_of(name);
                section_level = level;
            }
            if section.is_some() {
                r.start_section(name);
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
        if is_case_line(line, false) {
            r.unread_case(line);
            continue;
        }
        let Some(kind) = section else { continue };
        if let Some((_, text, _)) = r.section.as_mut() {
            *text |= !line.trim().is_empty();
        }
        match list_item(line) {
            Some((indent, item)) if indent <= *base.get_or_insert(indent) && !item.is_empty() => {
                if let Some((_, _, items)) = r.section.as_mut() {
                    *items = true;
                }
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
    r.end_section();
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

    // TCV-FR-AAAI, TCV-FR-QWYF: no part that can hold a requirement goes without a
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
