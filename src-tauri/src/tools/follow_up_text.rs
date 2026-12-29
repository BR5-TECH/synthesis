//! The text of a follow-up (`PFU-propose-follow-up-tool.md` PFU-FR-QWNE,
//! PFU-FR-TZKA): its parts, their limits, and the task text that the application
//! makes from them. The run agent gives the parts with `propose_follow_up`, and
//! the agent of the author with `revise_follow_up`.

use serde::Deserialize;
use serde_json::{json, Value};

/// PFU-FR-QWNE: the limits, in characters and in entries.
pub const DELIVERABLE_LIMIT: usize = 400;
pub const CONTEXT_LIMIT: usize = 1500;
pub const ENTRY_LIMIT: usize = 400;
pub const ENTRIES_LIMIT: usize = 10;

/// PFU-FR-QWNE: the parts of the task text as an agent gives them.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct FollowUpParts {
    pub deliverable: String,
    pub context: String,
    pub requirements: Vec<String>,
    pub acceptance_checks: Vec<String>,
    #[serde(default)]
    pub out_of_scope: Vec<String>,
    #[serde(default)]
    pub references: Vec<String>,
}

/// The names of the parts that a call must give.
pub const REQUIRED: [&str; 4] = ["deliverable", "context", "requirements", "acceptance_checks"];

/// PFU-FR-LYAB, NAT-FR-BXPS, PFU-FR-HCVO: a text trimmed, not blank, within
/// `limit` characters, and with no control character but a line break or a
/// tab where `lines` allows them. A CRLF line break reads as one line break.
/// `Err` names the field and the rule.
pub fn checked_text(field: &str, text: &str, limit: usize, lines: bool) -> Result<String, String> {
    let joined = if lines { text.replace("\r\n", "\n") } else { text.to_string() };
    let text = joined.trim();
    if text.is_empty() {
        return Err(format!("The field `{field}` is blank. Write what it must say."));
    }
    if text.chars().count() > limit {
        return Err(format!(
            "The field `{field}` is longer than {limit} characters, which is its limit. Say it more briefly."
        ));
    }
    if text.chars().any(|c| c.is_control() && !(lines && (c == '\n' || c == '\t'))) {
        let allowed = if lines { " other than a line break or a tab" } else { "" };
        return Err(format!("The field `{field}` holds a control character{allowed}. Remove it."));
    }
    Ok(text.to_string())
}

/// Whether the line starts a Markdown heading. An issue number such as `#12`
/// starts none.
fn is_heading(line: &str) -> bool {
    let line = line.trim_start();
    let rest = line.trim_start_matches('#');
    let marks = line.len() - rest.len();
    (1..=6).contains(&marks) && (rest.is_empty() || rest.starts_with([' ', '\t']))
}

fn part(field: &str, text: &str, limit: usize) -> Result<String, String> {
    let text = checked_text(field, text, limit, true)?;
    if text.lines().any(is_heading) {
        return Err(format!(
            "The field `{field}` holds a heading. The application writes the headings: give the text alone."
        ));
    }
    Ok(text)
}

/// One list as bullets. A line after the first one of an entry stays in its bullet.
fn list(field: &str, entries: &[String], required: bool) -> Result<String, String> {
    if entries.len() > ENTRIES_LIMIT || (required && entries.is_empty()) {
        let least = if required { "1 to" } else { "at most" };
        return Err(format!("Give {least} {ENTRIES_LIMIT} entries in the field `{field}`."));
    }
    let bullets = entries.iter().map(|entry| {
        let text = part(field, entry, ENTRY_LIMIT)?;
        let text = text.strip_prefix("- ").or_else(|| text.strip_prefix("* ")).unwrap_or(&text);
        Ok(format!("- {}", text.replace('\n', "\n  ")))
    });
    Ok(bullets.collect::<Result<Vec<_>, String>>()?.join("\n"))
}

impl FollowUpParts {
    /// PFU-FR-TZKA: the task text, or the part at fault.
    pub fn task_text(&self) -> Result<String, String> {
        let sections = [
            ("Deliverable", part("deliverable", &self.deliverable, DELIVERABLE_LIMIT)?),
            ("Context", part("context", &self.context, CONTEXT_LIMIT)?),
            ("What the system must do", list("requirements", &self.requirements, true)?),
            ("Acceptance checks", list("acceptance_checks", &self.acceptance_checks, true)?),
            ("Out of scope", list("out_of_scope", &self.out_of_scope, false)?),
            ("References", list("references", &self.references, false)?),
        ];
        let text: Vec<String> = sections
            .iter()
            .filter(|(_, text)| !text.is_empty())
            .map(|(heading, text)| format!("## {heading}\n\n{text}\n"))
            .collect();
        Ok(text.join("\n"))
    }
}

/// PFU contract surface: the schema of each part.
pub fn part_properties() -> Value {
    let entries = |least: usize, description: &str| {
        json!({
            "type": "array",
            "minItems": least,
            "maxItems": ENTRIES_LIMIT,
            "items": { "type": "string", "maxLength": ENTRY_LIMIT },
            "description": description,
        })
    };
    json!({
        "deliverable": { "type": "string", "maxLength": DELIVERABLE_LIMIT, "description": "The one result that exists when the task is done, in one or two sentences. Name the file, the screen, or the behavior that changes." },
        "context": { "type": "string", "maxLength": CONTEXT_LIMIT, "description": "What was found, where, and why it matters, for a reader who did not see the run." },
        "requirements": entries(1, "What must be true when the task is done. One behavior in each entry."),
        "acceptance_checks": entries(1, "How a reviewer sees that the task is done. One result that can be observed in each entry."),
        "out_of_scope": entries(0, "What this task does not do."),
        "references": entries(0, "The paths, the specifications, and the issues that the task needs."),
    })
}

/// The schema of `own` with the parts, for a tool that takes both.
pub fn with_parts(own: Value) -> Value {
    let mut all = own;
    if let (Some(all), Value::Object(parts)) = (all.as_object_mut(), part_properties()) {
        all.extend(parts);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts() -> FollowUpParts {
        FollowUpParts {
            deliverable: "An updated Dockerfile of the Claude Code image.".into(),
            context: "The check fails on Node 22.\r\nSee #12.".into(),
            requirements: vec![
                "The image has Node 26.".into(),
                "- One place\nholds the version.".into(),
            ],
            acceptance_checks: vec!["`task docs` passes in the image.".into()],
            ..Default::default()
        }
    }

    // PFU-FR-TZKA: the headings in their order, bullets, and no heading for a part
    // that the call does not give.
    #[test]
    fn the_parts_make_the_text_of_a_task() {
        assert_eq!(
            parts().task_text().unwrap(),
            "## Deliverable\n\nAn updated Dockerfile of the Claude Code image.\n\n## Context\n\nThe check fails on Node 22.\nSee #12.\n\n## What the system must do\n\n- The image has Node 26.\n- One place\n  holds the version.\n\n## Acceptance checks\n\n- `task docs` passes in the image.\n"
        );
        let all = FollowUpParts {
            references: vec!["docs/HLD.md".into()],
            out_of_scope: vec!["Codex.".into()],
            ..parts()
        };
        assert!(all
            .task_text()
            .unwrap()
            .ends_with("## Out of scope\n\n- Codex.\n\n## References\n\n- docs/HLD.md\n"));
    }

    // PFU-FR-QWNE: each limit names the part at fault.
    #[test]
    fn a_part_outside_its_limits_is_refused_by_name() {
        let long = |n: usize| "x".repeat(n);
        let many = vec!["x".to_string(); 11];
        let cases = [
            (FollowUpParts { deliverable: " ".into(), ..parts() }, "`deliverable` is blank"),
            (
                FollowUpParts { deliverable: long(401), ..parts() },
                "`deliverable` is longer than 400",
            ),
            (FollowUpParts { context: long(1501), ..parts() }, "`context` is longer than 1500"),
            (FollowUpParts { context: "a\n## b".into(), ..parts() }, "`context` holds a heading"),
            (
                FollowUpParts { requirements: vec![], ..parts() },
                "1 to 10 entries in the field `requirements`",
            ),
            (FollowUpParts { requirements: many.clone(), ..parts() }, "`requirements`"),
            (
                FollowUpParts { acceptance_checks: vec![long(401)], ..parts() },
                "`acceptance_checks` is longer than 400",
            ),
            (
                FollowUpParts { references: many, ..parts() },
                "at most 10 entries in the field `references`",
            ),
        ];
        for (given, words) in cases {
            let refused = given.task_text().unwrap_err();
            assert!(refused.contains(words), "{words}: {refused}");
        }
    }
}
