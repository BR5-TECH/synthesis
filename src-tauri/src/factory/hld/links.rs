//! The names that connect a ticket to the HLD (`HLI-hld-index.md`
//! HLI-FR-MCVE, HLI-FR-DNWK, HLI-FR-BTMZ, HLI-FR-HVRC). Pure.

/// HLI-FR-BTMZ: the prefix of a link line of a ticket.
pub const LINK_PREFIX: &str = "From the HLD:";
/// HLI-FR-HVRC: the prefix of an old link line.
pub const OLD_LINK_PREFIX: &str = "HLD:";

/// HLI-FR-MCVE: the first parts of names of common standards, which are no
/// requirement IDs.
const STANDARDS: [&str; 14] = [
    "AES", "CVE", "ECMA", "GPT", "HTTP", "IEEE", "ISO", "MD", "RFC", "RSA", "SHA", "TLS", "UTC",
    "UTF",
];

/// HLI-FR-MCVE: whether `token` is a requirement ID.
pub fn is_requirement_id(token: &str) -> bool {
    let parts: Vec<&str> = token.split(['-', '.']).collect();
    let alnum = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric());
    let capitals = |p: &str, n: usize| p.len() == n && p.chars().all(|c| c.is_ascii_uppercase());
    if !token.starts_with(|c: char| c.is_ascii_uppercase())
        || !token.contains('-')
        || !parts.iter().all(|p| alnum(p))
        || STANDARDS.contains(&parts[0])
    {
        return false;
    }
    let letters = token.split('-').collect::<Vec<_>>();
    if letters.len() == 3
        && capitals(letters[0], 3)
        && letters[1] == "FR"
        && capitals(letters[2], 4)
    {
        return true;
    }
    // A number at the end, with one letter at most after it, as in `FR-12a`.
    let last = parts.last().copied().unwrap_or_default();
    let digits = last.strip_suffix(|c: char| c.is_ascii_lowercase()).unwrap_or(last);
    digits.chars().next_back().is_some_and(|c| c.is_ascii_digit())
}

/// One part that a link entry names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PartRef {
    Id(String),
    Name(String),
}

impl PartRef {
    pub fn text(&self) -> &str {
        match self {
            PartRef::Id(text) | PartRef::Name(text) => text,
        }
    }
}

/// The IDs of `list`, where each entry of it between `,` is one.
fn id_list(list: &str) -> Option<Vec<PartRef>> {
    let ids: Vec<&str> = list
        .trim()
        .trim_end_matches('.')
        .split(',')
        .map(|id| id.trim().trim_matches('`'))
        .collect();
    ids.iter()
        .all(|id| is_requirement_id(id))
        .then(|| ids.into_iter().map(|id| PartRef::Id(id.to_string())).collect())
}

/// HLI-FR-BTMZ: the parts that one link entry names: a name, a list of IDs, or
/// a name, `:`, and a list of IDs.
pub fn refs_of(entry: &str) -> Vec<PartRef> {
    let entry = entry.trim();
    if entry.is_empty() {
        return Vec::new();
    }
    if let Some(ids) = id_list(entry) {
        return ids;
    }
    if let Some((name, list)) = entry.rsplit_once(':') {
        if let (false, Some(ids)) = (name.trim().is_empty(), id_list(list)) {
            let mut refs = vec![PartRef::Name(name.trim().to_string())];
            refs.extend(ids);
            return refs;
        }
    }
    vec![PartRef::Name(entry.to_string())]
}

/// HLI-FR-DNWK: a name as two names are compared.
pub fn normalized(name: &str) -> String {
    let plain: String = name.chars().filter(|c| !matches!(c, '*' | '_' | '`')).collect();
    let words: Vec<&str> = plain.split_whitespace().collect();
    words.join(" ").trim_end_matches('.').trim_end().to_lowercase()
}

/// HLI-FR-BTMZ, HLI-FR-HVRC: the entry or the entries that one line of a
/// ticket holds, or `None` where it is no link line.
pub fn entries_of_line(line: &str) -> Option<Vec<String>> {
    if let Some(value) = line.strip_prefix(LINK_PREFIX) {
        return Some(vec![value.trim().to_string()]);
    }
    let value = line.strip_prefix(OLD_LINK_PREFIX)?;
    Some(value.split(',').map(|id| id.trim().to_string()).collect())
}

/// HLI-FR-HVRC: the body of a ticket without its link lines, and its entries in
/// body order with no repeat and no empty one. An entry of an old line that
/// holds a space names nothing and is left out. Such a line also stays in the
/// body, so that its text is not lost.
pub fn split_links(body: &str) -> (String, Vec<String>) {
    let mut kept = Vec::new();
    let mut entries: Vec<String> = Vec::new();
    let mut found = false;
    for line in body.split('\n') {
        let line_end = line.trim_end_matches('\r');
        let Some(values) = entries_of_line(line_end) else {
            kept.push(line);
            continue;
        };
        found = true;
        let old = line_end.starts_with(OLD_LINK_PREFIX);
        let spaced = |value: &String| old && value.chars().any(char::is_whitespace);
        if values.iter().any(spaced) {
            kept.push(line);
        }
        for value in values {
            let bad = value.is_empty() || spaced(&value);
            if !bad && !entries.contains(&value) {
                entries.push(value);
            }
        }
    }
    if !found {
        return (body.to_string(), entries);
    }
    (kept.join("\n").trim_end().to_string(), entries)
}

/// `body` with its link lines set to `entries`: the lines of the body that are
/// no link line, then one line for each entry.
pub fn with_links(body: &str, entries: &[String]) -> String {
    let (description, _) = split_links(body);
    let lines: Vec<String> = entries.iter().map(|e| format!("{LINK_PREFIX} {e}")).collect();
    match (description.trim().is_empty(), lines.is_empty()) {
        (_, true) => description,
        (true, false) => lines.join("\n"),
        (false, false) => format!("{}\n\n{}", description.trim_end(), lines.join("\n")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // HLI-FR-MCVE
    #[test]
    fn a_requirement_id_is_recognized_in_the_forms_that_authors_use() {
        for id in ["TF-6.2", "REQ-001", "FA-1", "FR-12a", "PPK-FR-01", "HLI-FR-UXHN", "RQ-7"] {
            assert!(is_requirement_id(id), "{id}");
        }
        for other in [
            "UTF-8",
            "SHA-256",
            "ISO-8601",
            "v1.0",
            "re-use",
            "Step-by-step",
            "A-Z",
            "TF6",
            "-1",
            "TF-",
            "e.g.",
        ] {
            assert!(!is_requirement_id(other), "{other}");
        }
    }

    // HLI-FR-BTMZ, HLI-FR-DNWK
    #[test]
    fn an_entry_names_a_part_requirement_ids_or_both() {
        let id = |s: &str| PartRef::Id(s.into());
        let name = |s: &str| PartRef::Name(s.into());
        let cases = [
            (
                "Causal debugging above waveforms: TF-6.2, TF-6.10, TF-6.12",
                vec![
                    name("Causal debugging above waveforms"),
                    id("TF-6.2"),
                    id("TF-6.10"),
                    id("TF-6.12"),
                ],
            ),
            ("TF-6.2, TF-6.3", vec![id("TF-6.2"), id("TF-6.3")]),
            ("Export", vec![name("Export")]),
            ("Debugging: waveforms, and traces", vec![name("Debugging: waveforms, and traces")]),
            ("", vec![]),
        ];
        for (entry, refs) in cases {
            assert_eq!(refs_of(entry), refs, "{entry}");
        }
        assert_eq!(normalized("  Self-service   **Refunds**. "), "self-service refunds");
    }

    // HLI-FR-BTMZ, HLI-FR-HVRC, GDP-FR-YFYS, GDP-FR-XLST
    #[test]
    fn link_lines_are_read_written_and_removed() {
        let body = "Text.\r\nHLD: FA-1, FA-2, bad id\nMore.\nFrom the HLD: Export: TF-1\n";
        let (description, entries) = split_links(body);
        assert_eq!(description, "Text.\r\nHLD: FA-1, FA-2, bad id\nMore.");
        assert_eq!(entries, ["FA-1", "FA-2", "Export: TF-1"]);
        assert_eq!(split_links("No line.\n"), ("No line.\n".to_string(), vec![]));
        let written = with_links(body, &["Refunds".to_string()]);
        assert_eq!(written, "Text.\r\nHLD: FA-1, FA-2, bad id\nMore.\n\nFrom the HLD: Refunds");
        assert_eq!(with_links("", &["A-1".to_string()]), "From the HLD: A-1");
        assert_eq!(with_links("Text\n\nFrom the HLD: A-1", &[]), "Text");
    }
}

#[cfg(test)]
mod shared_cases {
    use super::{refs_of, PartRef};

    // HLI-FR-BTMZ: the frontend reads the entries with the same rule.
    #[test]
    fn the_entries_of_the_shared_cases_read_the_same() {
        let text = include_str!("../../../../src/state/hldLinks.cases.json");
        let cases: serde_json::Value = serde_json::from_str(text).unwrap();
        for case in cases["entries"].as_array().unwrap() {
            let entry = case["entry"].as_str().unwrap();
            let mut ids = Vec::new();
            let mut name = None;
            for named in refs_of(entry) {
                match named {
                    PartRef::Id(id) => ids.push(id),
                    PartRef::Name(text) => name = Some(text),
                }
            }
            assert_eq!(serde_json::json!(ids), case["ids"], "{entry}");
            assert_eq!(serde_json::json!(name), case["name"], "{entry}");
        }
    }
}
