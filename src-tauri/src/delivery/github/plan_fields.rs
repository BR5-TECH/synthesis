//! The plan fields that a GitHub plan keeps in text and in labels
//! (`GDP-github-delivery-plan.md` GDP-FR-YFYS, GDP-FR-PHUU, GDP-FR-AWXU,
//! GDP-FR-XLST, GDP-FR-LXYJ): the HLD line of an issue body, the release line
//! of a milestone description, the `release:` label of a defect, and the
//! priority of an issue.
//!
//! Every function here is pure, so the read of a plan and the edits that write
//! these fields use the same rules.

use super::tickets::TicketReference;
use crate::flow_validation::field_rules::hld_entry_ok;
use crate::flow_validation::model::Priority;

/// GDP-FR-YFYS: the prefix of an HLD line.
const HLD_PREFIX: &str = "HLD:";
/// GDP-FR-PHUU: the prefix of a release line.
const RELEASE_PREFIX: &str = "Release:";
/// GDP-FR-PHUU, GDP-FR-LXYJ: the prefix of a release label.
pub const RELEASE_LABEL: &str = "release:";
/// MPR-FR-VIAQ: the prefix of a ticket line.
const TICKET_PREFIX: &str = "Ticket:";
/// GDP-FR-AWXU, GDP-FR-JSPL: the prefix of a priority label.
pub const PRIORITY_LABEL: &str = "priority:";

/// The index of the line of `text` that starts with `prefix`: the last one
/// where `last` is true, else the first one.
fn line_index(text: &str, prefix: &str, last: bool) -> Option<usize> {
    let mut found = text.split('\n').enumerate().filter(|(_, l)| l.starts_with(prefix));
    if last {
        found.last().map(|(i, _)| i)
    } else {
        found.next().map(|(i, _)| i)
    }
}

/// `text` less the line at `index`. The space at the end of what is left is
/// removed, so the line leaves no empty lines behind.
fn without_line(text: &str, index: usize) -> String {
    let kept: Vec<&str> =
        text.split('\n').enumerate().filter(|(i, _)| *i != index).map(|(_, l)| l).collect();
    kept.join("\n").trim_end().to_string()
}

/// `text` with the line at `index` set to `line`, or with `line` added as its
/// last line where `index` is `None`, or less that line where `line` is `None`.
fn with_line(text: &str, index: Option<usize>, line: Option<String>) -> String {
    match (index, line) {
        (Some(i), Some(line)) => text
            .split('\n')
            .enumerate()
            .map(|(at, l)| if at == i { line.as_str() } else { l })
            .collect::<Vec<_>>()
            .join("\n"),
        (Some(i), None) => without_line(text, i),
        (None, Some(line)) if text.trim().is_empty() => line,
        (None, Some(line)) => format!("{}\n\n{line}", text.trim_end()),
        (None, None) => text.to_string(),
    }
}

/// The text after `prefix` of the line at `index`.
fn line_value<'a>(text: &'a str, index: usize, prefix: &str) -> &'a str {
    text.split('\n').nth(index).map(|l| l[prefix.len()..].trim()).unwrap_or_default()
}

/// GDP-FR-YFYS, GDP-FR-NFWA: an issue body split into its description, which
/// is the body less the HLD line, and its `hld`. The IDs are the text after
/// `HLD:`, split at commas and trimmed. An entry that FGV-FR-PHDV refuses
/// (empty, with a space, or a repeat) is left out, so the plan stays a valid
/// Flow document. A body with no HLD line, or with no ID on it, has no `hld`.
pub fn split_hld(body: &str) -> (String, Option<Vec<String>>) {
    let Some(index) = line_index(body, HLD_PREFIX, true) else {
        return (body.to_string(), None);
    };
    let mut ids: Vec<String> = Vec::new();
    for entry in line_value(body, index, HLD_PREFIX).split(',').map(str::trim) {
        if hld_entry_ok(entry) && !ids.iter().any(|i| i == entry) {
            ids.push(entry.to_string());
        }
    }
    (without_line(body, index), (!ids.is_empty()).then_some(ids))
}

/// GDP-FR-XLST: `body` with its HLD line set to `ids`. It replaces an HLD line
/// that exists, adds one as the last line otherwise, and removes it for an
/// empty list.
pub fn with_hld(body: &str, ids: &[String]) -> String {
    let line = (!ids.is_empty()).then(|| format!("{HLD_PREFIX} {}", ids.join(", ")));
    with_line(body, line_index(body, HLD_PREFIX, true), line)
}

/// The address on a ticket line, or `None` for each other line. A line that names
/// something else than an issue page, for example `Ticket: PAY-12`, is plain text.
fn ticket_of_line(line: &str) -> Option<&str> {
    let url = line.strip_prefix(TICKET_PREFIX)?.trim();
    matches!(TicketReference::parse(url), Some(TicketReference::Page { .. })).then_some(url)
}

/// MPR-FR-VIAQ, MPR-FR-WQHB: `description` with the ticket line of the issue at `url`
/// as its only one, or with none. The text comes from an agent, which can copy such a
/// line from a text that anybody wrote, and the line closes an issue.
pub fn with_ticket(description: &str, url: Option<&str>) -> String {
    let own = |l: &&str| ticket_of_line(l).is_none();
    let text = match description.split('\n').all(|l| own(&l)) {
        true => description.to_string(),
        false => {
            let kept: Vec<&str> = description.split('\n').filter(own).collect();
            kept.join("\n").trim_end().to_string()
        }
    };
    with_line(&text, None, url.map(|url| format!("{TICKET_PREFIX} {url}")))
}

/// MPR-FR-VIAQ: the address on the ticket line of a Flow item, or `None`.
pub fn ticket_url(description: &str) -> Option<&str> {
    description.split('\n').filter_map(ticket_of_line).next_back()
}

/// GDP-FR-XLST: the new body of a `set_description` edit. It keeps the HLD
/// line of the current body.
pub fn description_keeping_hld(current_body: &str, description: &str) -> String {
    match line_index(current_body, HLD_PREFIX, true) {
        Some(i) => {
            let line = current_body.split('\n').nth(i).unwrap_or_default().to_string();
            with_line(description, None, Some(line))
        }
        None => description.to_string(),
    }
}

/// GDP-FR-PHUU, GDP-FR-MYLM: a milestone description split into its
/// description, which is the text less the release line, and its `release`.
/// A release line with no name gives no release.
pub fn split_release(description: &str) -> (String, Option<String>) {
    let Some(index) = line_index(description, RELEASE_PREFIX, false) else {
        return (description.to_string(), None);
    };
    let name = line_value(description, index, RELEASE_PREFIX);
    let release = (!name.is_empty()).then(|| name.to_string());
    (without_line(description, index), release)
}

/// GDP-FR-LXYJ: `description` with its release line set to `release`, on the
/// rules of GDP-FR-XLST. The rest of the description is kept.
pub fn with_release(description: &str, release: Option<&str>) -> String {
    let line = release.map(|r| format!("{RELEASE_PREFIX} {}", r.trim()));
    with_line(description, line_index(description, RELEASE_PREFIX, false), line)
}

/// The milestone description that a `set_description` edit writes: it keeps
/// the release line of the current description, so a release is not lost
/// when the author edits the text that the plan shows.
pub fn description_keeping_release(current: &str, description: &str) -> String {
    match line_index(current, RELEASE_PREFIX, false) {
        Some(i) => {
            let line = current.split('\n').nth(i).unwrap_or_default().to_string();
            with_line(description, None, Some(line))
        }
        None => description.to_string(),
    }
}

/// Whether `label` starts with `prefix`, without case.
pub fn has_prefix(label: &str, prefix: &str) -> bool {
    label.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}

/// GDP-FR-PHUU: the `release` of a defect: the text after `release:` of its
/// first label that starts with `release:`. An empty name gives no release.
pub fn label_release(labels: &[String]) -> Option<String> {
    let label = labels.iter().find(|l| has_prefix(l, RELEASE_LABEL))?;
    let name = label[RELEASE_LABEL.len()..].trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// GDP-FR-AWXU: the priority of an issue. Where the Project has a `Priority`
/// field (`field_exists`) and the item's option is `high`, `normal`, or `low`
/// without case, it is that option. Otherwise it is the first label
/// `priority:high`, `priority:normal`, or `priority:low`. Otherwise none.
pub fn issue_priority(
    field_exists: bool,
    option: Option<&str>,
    labels: &[String],
) -> Option<Priority> {
    let by_option = option
        .filter(|_| field_exists)
        .and_then(|o| Priority::parse(&o.trim().to_ascii_lowercase()));
    by_option.or_else(|| {
        labels.iter().find_map(|l| {
            has_prefix(l, PRIORITY_LABEL)
                .then(|| Priority::parse(&l[PRIORITY_LABEL.len()..].trim().to_ascii_lowercase()))
                .flatten()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// GDP-FR-YFYS, GDP-FR-NFWA: the last `HLD:` line is the citation, and the
    /// description is the body less that line.
    #[test]
    fn hld_line_is_the_last_one_and_leaves_the_description() {
        let body = "Text.\nHLD: X-1\nMore.\n\nHLD: PAY-3, PAY-4 ,PAY-3, , bad id";
        let (description, hld) = split_hld(body);
        assert_eq!(hld, Some(ids(&["PAY-3", "PAY-4"])));
        assert_eq!(description, "Text.\nHLD: X-1\nMore.");
        assert_eq!(split_hld("No line."), ("No line.".to_string(), None));
        assert_eq!(split_hld("Text\nHLD:  ").1, None, "an empty line cites nothing");
        assert_eq!(split_hld(" HLD: A-1").1, None, "the line starts with HLD:");
    }

    /// GDP-FR-XLST: replace, add, and remove the HLD line; set_description
    /// keeps it.
    #[test]
    fn hld_line_is_written_replaced_and_removed() {
        assert_eq!(with_hld("Text", &ids(&["A-1", "B-2"])), "Text\n\nHLD: A-1, B-2");
        assert_eq!(with_hld("", &ids(&["A-1"])), "HLD: A-1");
        assert_eq!(with_hld("Text\nHLD: A-1\nTail", &ids(&["C-3"])), "Text\nHLD: C-3\nTail");
        assert_eq!(with_hld("Text\n\nHLD: A-1", &[]), "Text");
        assert_eq!(with_hld("Text", &[]), "Text");
        assert_eq!(description_keeping_hld("Old\n\nHLD: A-1", "New"), "New\n\nHLD: A-1");
        assert_eq!(description_keeping_hld("Old", "New"), "New");
    }

    /// GDP-FR-PHUU, GDP-FR-LXYJ: the first `Release:` line of a milestone.
    #[test]
    fn release_line_reads_and_writes() {
        let (d, r) = split_release("Goal.\nRelease:  R1 \nRelease: R2");
        assert_eq!((d.as_str(), r.as_deref()), ("Goal.\nRelease: R2", Some("R1")));
        assert_eq!(split_release("Release:").1, None);
        assert_eq!(with_release("Goal.", Some("R1")), "Goal.\n\nRelease: R1");
        assert_eq!(with_release("Release: R1\nGoal.", Some("R2")), "Release: R2\nGoal.");
        assert_eq!(with_release("Goal.\n\nRelease: R1", None), "Goal.");
        assert_eq!(description_keeping_release("Old\nRelease: R1", "New"), "New\n\nRelease: R1");
    }

    /// GDP-FR-PHUU: the first `release:` label of a defect.
    #[test]
    fn defect_release_comes_from_the_first_release_label() {
        assert_eq!(label_release(&ids(&["bug", "Release: R1", "release:R2"])), Some("R1".into()));
        assert_eq!(label_release(&ids(&["release:"])), None);
        assert_eq!(label_release(&ids(&["bug"])), None);
    }

    /// GDP-FR-AWXU: the field option first, then the label, else none.
    #[test]
    fn priority_prefers_the_field_then_the_label() {
        let labels = ids(&["bug", "priority:low", "priority:high"]);
        assert_eq!(issue_priority(true, Some("HIGH"), &labels), Some(Priority::High));
        assert_eq!(issue_priority(true, Some("Urgent"), &labels), Some(Priority::Low));
        assert_eq!(issue_priority(true, None, &labels), Some(Priority::Low));
        assert_eq!(issue_priority(false, Some("high"), &[]), None, "no field, no label");
        assert_eq!(issue_priority(true, None, &ids(&["Priority:Normal"])), Some(Priority::Normal));
        assert_eq!(issue_priority(true, None, &ids(&["priority:urgent"])), None);
    }
}
