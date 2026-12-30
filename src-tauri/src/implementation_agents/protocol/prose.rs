//! The envelope in the text of an agent whose runtime enforces no schema: a CLI
//! with none (EAC-FR-PWXD, MVC-FR-UKQP) and a protocol agent (EAP-FR-FKAI, EAA-FR-FYWE).
//!
//! The response contract says that the application does not read the prose around
//! the document. Models write such prose and a code fence in many answers, so the
//! document is taken out of them here, and a turn is not asked again for them.

use super::strict::strip_optional_nulls;
use super::{decode_envelope, AgentResponseEnvelope, EnvelopeInvalid, ResultContract};

const FENCE: &str = "```";

/// The envelope of `answer`: the whole text, or the one document in it that stands
/// in a code fence or goes from the start of a line to the end of the text. Two
/// such envelopes are no answer.
pub fn read_answer(
    answer: &str,
    contract: Option<ResultContract>,
) -> Result<AgentResponseEnvelope, EnvelopeInvalid> {
    let decode = |text: &str| match contract {
        Some(contract) => decode_envelope(&strip_optional_nulls(text, contract)),
        None => decode_envelope(text),
    };
    let whole = decode(answer.trim());
    if whole.is_ok() {
        return whole;
    }
    let mut found = None;
    let mut refusal = None;
    let mut rest = answer;
    while !rest.is_empty() {
        let line_end = rest.find('\n').map_or(rest.len(), |at| at + 1);
        let (document, after) = match fenced(rest, line_end) {
            Some((body, after)) => (body, after),
            None if rest.starts_with('{') => (rest, line_end),
            None => {
                rest = &rest[line_end..];
                continue;
            }
        };
        match decode(document.trim()) {
            Ok(_) if found.is_some() => return Err(EnvelopeInvalid::MultipleDocuments),
            Ok(envelope) => {
                found = Some(envelope);
                // A document with no fence goes to the end of the text.
                if document.len() == rest.len() {
                    break;
                }
            }
            // An envelope stands there, and something after it.
            Err(EnvelopeInvalid::MultipleDocuments) => {
                return Err(EnvelopeInvalid::MultipleDocuments)
            }
            Err(reason) => refusal = Some(reason),
        }
        rest = &rest[after..];
    }
    found.map_or_else(|| refusal.map_or(whole, Err), Ok)
}

/// The body of the code fence that opens on the first line of `text`, and where the
/// text after it starts.
fn fenced(text: &str, line_end: usize) -> Option<(&str, usize)> {
    let language = text[..line_end].strip_prefix(FENCE)?.trim();
    if !language.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let body = &text[line_end..];
    // The last line can hold the end of the document and the fence.
    let close = body
        .match_indices(FENCE)
        .map(|(at, _)| at)
        .find(|at| body[at + FENCE.len()..].lines().next().is_none_or(|l| l.trim().is_empty()))?;
    Some((&body[..close], line_end + close + FENCE.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    // EAC-FR-PWXD, EAC-FR-19: the prose and the fence around a document are
    // no part of it. No document and two documents are no answer.
    #[test]
    fn the_envelope_is_taken_out_of_the_prose_around_it() {
        let good = |summary: &str| {
            format!("{{\n  \"protocol_version\": 1,\n  \"outcome\": \"success\",\n  \"summary\": \"{summary}\"\n}}")
        };
        let one = good("one");
        // A document can hold a fence as text.
        let quoted = good("It says ```json and ``` here");
        let wrong = "{ \"protocol_version\": 2, \"outcome\": \"success\", \"summary\": \"x\" }";
        let not_read = decode_envelope(wrong).expect_err("another version");
        for (name, answer, expected) in [
            ("alone", one.clone(), Ok("one")),
            ("in a fence", format!("```json\n{one}\n```"), Ok("one")),
            ("prose before it", format!("All is checked.\n\n{one}\n"), Ok("one")),
            ("prose after the fence", format!("```\n{one}\n```\n\nDone."), Ok("one")),
            ("after a fence with code", format!("```rust\nfn a() {{}}\n```\n{one}"), Ok("one")),
            ("a fence on its last line", format!("```json\n{one}```"), Ok("one")),
            (
                "a fence in the text of the document",
                format!("Checks.\n```json\n{quoted}\n```"),
                Ok("It says ```json and ``` here"),
            ),
            (
                "two documents",
                format!("```json\n{one}\n```\n```json\n{}\n```", good("two")),
                Err(EnvelopeInvalid::MultipleDocuments),
            ),
            (
                "two documents with no fence",
                format!("{one}\n{}", good("two")),
                Err(EnvelopeInvalid::MultipleDocuments),
            ),
            (
                "a second document after a line that is none",
                format!("```\n{one}\n```\n{{ no\n```\n{}\n```", good("two")),
                Err(EnvelopeInvalid::MultipleDocuments),
            ),
            (
                "prose after a document with no fence",
                format!("{one}\n\nDone."),
                Err(EnvelopeInvalid::MultipleDocuments),
            ),
            ("only prose", "I look at it.".into(), Err(EnvelopeInvalid::Malformed)),
            ("nothing", "  ".into(), Err(EnvelopeInvalid::NotFound)),
            (
                "the reason of a wrong document",
                format!("So:\n```json\n{wrong}\n```"),
                Err(not_read),
            ),
        ] {
            let read = read_answer(&answer, None).map(|envelope| envelope.summary);
            assert_eq!(read, expected.map(str::to_string), "{name}");
        }
    }
}
