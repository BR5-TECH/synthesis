//! The `@nickname` tags of a comment (`AGT-agents.md` AGT-FR-24, AGT-FR-25). The
//! surface reads tags by the same rule, `tagCandidates` in
//! `src/components/agentTags.ts`, and `agentTags.cases.json` beside it holds the
//! cases that both must pass: an agent that one side finds and the other does
//! not is started two times, or not at all.

/// The characters at the end of a tag that end the sentence and not the name.
const TRAILING: &str = ".,;:!?)]}>\"'";
/// What an answer body escapes with a backslash (`escape_markdown`).
const ESCAPABLE: &str = "\\`*_[]";

/// A tag starts a word.
fn is_boundary(before: Option<char>) -> bool {
    before.is_none_or(|c| c.is_whitespace() || "([{<'\"-–—".contains(c))
}

fn is_escape(text: &[char], at: usize) -> bool {
    text[at] == '\\' && text.get(at + 1).is_some_and(|c| ESCAPABLE.contains(*c))
}

/// The name in each tag of `body`, as typed, in order. A tag in a code span is
/// a sample, and names nobody.
pub fn tag_handles(body: &str) -> Vec<String> {
    let text: Vec<char> = body.chars().collect();
    let (mut out, mut in_code, mut at) = (Vec::new(), false, 0);
    while at < text.len() {
        if is_escape(&text, at) {
            at += 2;
            continue;
        }
        if text[at] == '`' {
            in_code = !in_code;
        }
        let before = at.checked_sub(1).map(|i| text[i]);
        if in_code || text[at] != '@' || !is_boundary(before) {
            at += 1;
            continue;
        }
        let start = at + 1;
        let ends = |c: &char| c.is_whitespace() || *c == '@';
        let next = text[start..].iter().position(ends).map_or(text.len(), |n| start + n);
        let mut end = next;
        while end > start && TRAILING.contains(text[end - 1]) {
            end -= if end - 1 > start && is_escape(&text, end - 2) { 2 } else { 1 };
        }
        if end > start {
            out.push(unescaped(&text[start..end]));
        }
        at = end.max(start);
    }
    out
}

fn unescaped(text: &[char]) -> String {
    let (mut out, mut at) = (String::new(), 0);
    while at < text.len() {
        at += usize::from(is_escape(text, at));
        out.push(text[at]);
        at += 1;
    }
    out
}

/// AGR-FR-05: whether `body` names `nickname` itself, with no regard to case.
pub fn names(body: &str, nickname: &str) -> bool {
    tag_handles(body).iter().any(|handle| handle.to_lowercase() == nickname.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CASES: &str = include_str!("../../../../src/components/agentTags.cases.json");

    #[derive(serde::Deserialize)]
    struct Case {
        body: String,
        handles: Vec<String>,
    }

    // AGT-FR-24, AGT-FR-25, AGT-FR-28: the rule that the surface shares.
    #[test]
    fn the_shared_cases_hold() {
        let cases: Vec<Case> = serde_json::from_str(CASES).unwrap();
        assert!(cases.len() >= 17);
        for case in cases {
            assert_eq!(tag_handles(&case.body), case.handles, "{:?}", case.body);
        }
    }
}
