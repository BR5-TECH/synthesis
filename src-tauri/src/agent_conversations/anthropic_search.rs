//! The web search that Anthropic runs inside a model call
//! (`WST-web-search-tool.md` WST-FR-IZIW, WST-FR-DXCI; `CVL-conversation-loop.md`
//! CVL-FR-XQOY, CVL-FR-KMMA).
//!
//! The framework gives each search and its results as provider items, which it does
//! not read. This file reads them.

use std::collections::HashSet;

use rig::completion::message::{AssistantContent, SourceLocation, UserContent};
use rig::completion::{Message, ProviderToolDefinition};
use serde_json::Value;

use super::*;

const CALL: &str = "server_tool_use";
const RESULT: &str = "web_search_tool_result";

/// The longest title of a page in the line of WST-FR-NXTU.
const MAX_TITLE_CHARS: usize = 80;

/// WST-FR-IZIW: the native entries of a request, as the framework carries them.
pub(super) fn provider_tools(request: &AgentRequest) -> Vec<ProviderToolDefinition> {
    let named = |tool: &crate::tools::ProviderNativeTool| {
        let entry = ProviderToolDefinition::new(tool.tool_type.clone());
        match &tool.name {
            Some(name) => entry.with_config("name", Value::String(name.clone())),
            None => entry,
        }
    };
    request.native_tools.iter().map(named).collect()
}

/// The provider item of a part, where it is one of `kind`.
fn item<'a>(part: &'a AssistantContent, kind: &str) -> Option<&'a Value> {
    match part {
        AssistantContent::Opaque(opaque) if opaque.kind() == Some(kind) => Some(&opaque.item),
        _ => None,
    }
}

fn text<'a>(item: &'a Value, key: &str) -> &'a str {
    item.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The ids of the searches that have a result in these parts.
fn answered(parts: &[AssistantContent]) -> HashSet<&str> {
    parts.iter().filter_map(|part| item(part, RESULT)).map(|r| text(r, "tool_use_id")).collect()
}

/// The searches that these parts ask for.
fn calls(parts: &[AssistantContent]) -> impl Iterator<Item = &Value> {
    parts.iter().filter_map(|part| item(part, CALL))
}

/// CVL-FR-XQOY, CVL-FR-KMMA: read the searches of `reply`, which answers `exchange`. A
/// result can belong to a search of an earlier reply. An error of the provider is no
/// result.
pub(super) fn read_searches(mut reply: ModelReply, exchange: &[Message]) -> ModelReply {
    let Some(turn) = &reply.turn else { return reply };
    let earlier = exchange.iter().filter_map(|message| match message {
        Message::Assistant(earlier) => Some(&earlier.content),
        _ => None,
    });
    let asked: Vec<&Value> = earlier.chain([&turn.content]).flat_map(|c| calls(c)).collect();
    let read = |result: &Value| {
        let id = text(result, "tool_use_id");
        let call = asked.iter().rev().find(|call| text(call, "id") == id);
        let found = result.get("content").filter(|content| content.is_array());
        NativeToolCall {
            id: id.to_string(),
            name: crate::tools::web_search::ANTHROPIC_NAME.to_string(),
            arguments: call.and_then(|c| c.get("input")).map(Value::to_string).unwrap_or_default(),
            result: found.map(Value::to_string).unwrap_or_default(),
        }
    };
    let native_calls = turn.content.iter().filter_map(|part| item(part, RESULT)).map(read);
    let native_calls: Vec<NativeToolCall> = native_calls.collect();
    // CVL-FR-RLOV: a reply that its limit cut does not go on.
    let paused = is_paused(&turn.content) && !ended_at_output_limit(&reply);
    reply.native_calls = native_calls;
    reply.paused = paused;
    reply
}

/// Whether the address `url` stands in `text`, and not only as the start of a longer one.
fn names(text: &str, url: &str) -> bool {
    text.match_indices(url).any(|(at, _)| {
        let mut after = text[at + url.len()..].chars();
        match after.next() {
            Some('.') => after.next().is_none_or(|next| !next.is_alphanumeric()),
            Some(next) => !(next.is_alphanumeric() || "/-_?=&#%~+:@".contains(next)),
            None => true,
        }
    })
}

/// WST-FR-NXTU: the text of a final reply, with the pages that it cites as its last line.
/// A reply that holds only words for the voice gets them as text too: a body with any
/// other text does not show them.
pub(super) fn text_with_sources(reply: &ModelReply) -> String {
    let Some(sources) = sources_line(reply) else { return reply.text.clone() };
    let text = reply.text.trim_end();
    let written = comments::without_spoken_tags(text);
    match comments::spoken_part(text).filter(|_| written.trim().is_empty()) {
        Some(spoken) => format!("{text}\n\n{}\n\n{sources}", spoken.trim()),
        None => format!("{text}\n\n{sources}"),
    }
}

/// A title of the web with no sign that Markdown reads.
fn plain(title: &str) -> String {
    title.chars().filter(|c| !r"[]\`<>*_|~".contains(*c)).collect()
}

/// An address that can not end its link early.
fn address(url: &str) -> String {
    let safe = |c: char| match c {
        '(' | ')' | '<' | '>' | '"' | '\\' | '`' | ' ' => format!("%{:02X}", c as u32),
        c => c.to_string(),
    };
    url.chars().map(safe).collect()
}

/// WST-FR-NXTU: the line that names the pages which the text of a reply cites and has
/// no link to. `None` where there is no such page.
fn sources_line(reply: &ModelReply) -> Option<String> {
    let mut pages: Vec<(String, &str)> = Vec::new();
    for part in &reply.turn.as_ref()?.content {
        let AssistantContent::Text(text) = part else { continue };
        for source in text.citations().iter().flat_map(|citation| &citation.sources) {
            let SourceLocation::Url { url } = &source.location else { continue };
            let known = pages.iter().any(|(_, page)| page == url) || names(&reply.text, url);
            if known || !(url.starts_with("https://") || url.starts_with("http://")) {
                continue;
            }
            let title = source.title.as_deref().map(str::trim).filter(|title| !title.is_empty());
            let title = comments::one_line(title.unwrap_or(url), MAX_TITLE_CHARS);
            pages.push((plain(&title), url));
        }
    }
    let link = |(title, url): &(String, &str)| format!("[{title}]({})", address(url));
    let links: Vec<String> = pages.iter().map(link).collect();
    (!links.is_empty()).then(|| format!("Sources: {}", links.join(", ")))
}

/// CVL-FR-KMMA: whether the provider stopped the reply while a search still runs, and
/// waits for nothing else.
fn is_paused(parts: &[AssistantContent]) -> bool {
    let answered = answered(parts);
    let asks = parts.iter().any(|part| matches!(part, AssistantContent::ToolCall(_)));
    !asks && calls(parts).any(|call| !answered.contains(text(call, "id")))
}

/// Whether only the results of tools stand between the message at `at` and the next
/// one of the agent.
fn goes_on(history: &[Message], at: usize) -> bool {
    let after = history[at + 1..].iter();
    after.take_while(|message| !matches!(message, Message::Assistant(_))).all(|message| {
        matches!(message, Message::User { content }
            if content.iter().all(|part| matches!(part, UserContent::ToolResult(_))))
    })
}

/// CVL-FR-AZQE: `history` as the provider accepts it. A search with no result goes where
/// something else than the results of tools comes after it. A result goes where its
/// search is not there any more.
pub(super) fn accepted(mut history: Vec<Message>) -> Vec<Message> {
    let keeps_open: Vec<bool> = (0..history.len()).map(|at| goes_on(&history, at)).collect();
    let mut asked: HashSet<String> = HashSet::new();
    let mut at = 0;
    history.retain_mut(|message| {
        at += 1;
        let Message::Assistant(reply) = message else { return true };
        let own: HashSet<String> =
            answered(&reply.content).into_iter().map(str::to_string).collect();
        reply.content.retain(|part| {
            if let Some(call) = item(part, CALL) {
                let id = text(call, "id").to_string();
                let stays = keeps_open[at - 1] || own.contains(&id);
                if stays {
                    asked.insert(id);
                }
                return stays;
            }
            item(part, RESULT).is_none_or(|result| asked.contains(text(result, "tool_use_id")))
        });
        !reply.content.is_empty()
    });
    history
}

/// WST-FR-DXCI, ERP-FR-GARD: `rounds` as a later turn gets them, with no search and no
/// result of one. A reply with a search has its text in many parts, which become one.
pub(super) fn without_searches(mut rounds: Vec<Message>) -> Vec<Message> {
    rounds.retain_mut(|message| {
        let Message::Assistant(reply) = message else { return true };
        let mut kept: Vec<AssistantContent> = Vec::with_capacity(reply.content.len());
        let mut searched = false;
        for part in reply.content.drain(..) {
            if item(&part, CALL).is_some() || item(&part, RESULT).is_some() {
                searched = true;
                continue;
            }
            // A note before a search is no part of the sentence after it.
            let between = if std::mem::take(&mut searched) { "\n\n" } else { "" };
            match (kept.last_mut(), part) {
                (Some(AssistantContent::Text(before)), AssistantContent::Text(more)) => {
                    let joined = format!("{}{between}{}", before.text, more.text);
                    *kept.last_mut().expect("a part") = AssistantContent::text(joined);
                }
                (_, part) => kept.push(part),
            }
        }
        reply.content = kept;
        !reply.content.is_empty()
    });
    rounds
}

#[cfg(test)]
mod tests {
    use rig::completion::message::{AssistantMessage, Opaque};
    use serde_json::json;

    use super::*;

    fn opaque(item: Value) -> AssistantContent {
        AssistantContent::Opaque(Opaque { item, replay: true })
    }

    fn search(id: &str) -> AssistantContent {
        opaque(json!({ "type": CALL, "id": id, "name": "web_search", "input": { "query": "q" } }))
    }

    fn found(id: &str, content: Value) -> AssistantContent {
        opaque(json!({ "type": RESULT, "tool_use_id": id, "content": content }))
    }

    fn says(text: &str) -> AssistantContent {
        AssistantContent::text(text)
    }

    fn reply(parts: Vec<AssistantContent>) -> Message {
        Message::Assistant(AssistantMessage::new(parts))
    }

    fn asks_for_a_file() -> AssistantContent {
        let name = rig::completion::message::ToolName::new("read_file").unwrap();
        AssistantContent::tool_call("t1", name, json!({}))
    }

    // CVL-FR-XQOY, CVL-FR-KMMA: which searches a reply tells, and whether it waits for one. A
    // search is told with its result, which can come in the next reply.
    #[test]
    fn a_reply_tells_the_searches_that_ended() {
        let pages = || json!([{ "url": "https://a" }]);
        let error = json!({ "type": "web_search_tool_result_error", "error_code": "unavailable" });
        let before = || vec![Message::user("Why?"), reply(vec![search("s0"), asks_for_a_file()])];
        for (name, parts, results, paused) in [
            ("no search", vec![says("x")], vec![], false),
            ("done", vec![search("s1"), found("s1", pages())], vec![true], false),
            ("an error", vec![search("s1"), found("s1", error)], vec![false], false),
            ("one runs", vec![search("s1"), found("s1", pages()), search("s2")], vec![true], true),
            ("beside a call", vec![search("s1"), asks_for_a_file()], vec![], false),
            ("of the reply before", vec![found("s0", pages())], vec![true], false),
        ] {
            let turn = Some(AssistantMessage::new(parts));
            let read = read_searches(ModelReply { turn, ..Default::default() }, &before());
            let has: Vec<bool> = read.native_calls.iter().map(|c| !c.result.is_empty()).collect();
            assert_eq!((has, read.paused), (results, paused), "{name}");
            for call in read.native_calls {
                assert_eq!((&*call.name, &*call.arguments), ("web_search", r#"{"query":"q"}"#));
            }
        }
    }

    // CVL-FR-AZQE: an open search stays where the provider goes on with it.
    #[test]
    fn the_provider_gets_no_search_and_no_result_that_stands_alone() {
        let ask = || Message::user("Why?");
        let paused = || reply(vec![says("I look."), search("s1")]);
        let on = || reply(vec![found("s1", json!([])), says("Done.")]);
        let beside = || reply(vec![search("s1"), asks_for_a_file()]);
        let file = || {
            let id = rig::completion::message::CallId::from_wire("t1");
            let name = rig::completion::message::ToolName::new("read_file").unwrap();
            let text = rig::completion::message::ToolResultContent::text("x");
            Message::User { content: vec![UserContent::tool_result(id, name, vec![text])] }
        };
        for (name, history, expected) in [
            ("last", vec![ask(), paused()], vec![ask(), paused()]),
            ("it went on", vec![ask(), paused(), on()], vec![ask(), paused(), on()]),
            ("a result of a tool", vec![ask(), beside(), file()], vec![ask(), beside(), file()]),
            (
                "it went on after one",
                vec![ask(), beside(), file(), on(), ask()],
                vec![ask(), beside(), file(), on(), ask()],
            ),
            (
                "a line beside the result",
                vec![ask(), beside(), file(), ask()],
                vec![ask(), reply(vec![asks_for_a_file()]), file(), ask()],
            ),
            (
                "a message after it",
                vec![ask(), paused(), ask()],
                vec![ask(), reply(vec![says("I look.")]), ask()],
            ),
            (
                "nothing else in it",
                vec![ask(), reply(vec![search("s1")]), ask()],
                vec![ask(), ask()],
            ),
            (
                "its search was compacted",
                vec![ask(), on()],
                vec![ask(), reply(vec![says("Done.")])],
            ),
        ] {
            assert_eq!(accepted(history), expected, "{name}");
        }
    }

    // WST-FR-NXTU: which pages the last line names, and that the answer stays visible.
    #[test]
    fn the_answer_ends_with_the_pages_that_it_cites() {
        use rig::completion::message::{Citation, Source, Text};
        let page = |url: &str, title: Option<&str>| {
            let source = Source::new(SourceLocation::Url { url: url.into() });
            title.map_or(source.clone(), |title| source.title(title))
        };
        let (a, b) = ("https://a.example/push", "https://b.example/x_(y)");
        let spoken = "<spoken>Four.</spoken>";
        for (name, text, pages, expected) in [
            ("no page", "Four.", vec![], "Four."),
            (
                "two pages, one twice",
                "Four.",
                vec![page(b, Some("B [new]")), page(a, None), page(b, None)],
                "Four.\n\nSources: [B new](https://b.example/x_%28y%29), [https://a.example/push](https://a.example/push)",
            ),
            ("it is there", "See https://a.example/push.", vec![page(a, None)], "See https://a.example/push."),
            (
                "a longer address is there",
                "See https://a.example/push-api",
                vec![page(a, Some("A"))],
                "See https://a.example/push-api\n\nSources: [A](https://a.example/push)",
            ),
            (
                "signs of Markdown",
                "Four.",
                vec![page("https://a.example/x y", Some(r"*A*\"))],
                "Four.\n\nSources: [A](https://a.example/x%20y)",
            ),
            ("no web address", "Four.", vec![page("javascript:x", Some("X"))], "Four."),
            (
                "only words for the voice",
                spoken,
                vec![page(a, Some("A"))],
                "<spoken>Four.</spoken>\n\nFour.\n\nSources: [A](https://a.example/push)",
            ),
        ] {
            let cited = Text::new(text).with_citations([Citation::new(pages)]);
            let turn = Some(AssistantMessage::new(vec![AssistantContent::Text(cited)]));
            let reply = ModelReply { text: text.into(), turn, ..Default::default() };
            assert_eq!(text_with_sources(&reply), expected, "{name}");
        }
    }

    // WST-FR-DXCI, ERP-FR-GARD
    #[test]
    fn a_later_turn_gets_the_text_and_no_search() {
        let rounds = vec![
            reply(vec![search("s1")]),
            reply(vec![found("s1", json!([])), says("The limit is "), says("4 KB"), says(".")]),
            reply(vec![says("I look."), search("s2"), found("s2", json!([])), says("Yes.")]),
        ];
        let expected =
            vec![reply(vec![says("The limit is 4 KB.")]), reply(vec![says("I look.\n\nYes.")])];
        assert_eq!(without_searches(rounds), expected);
    }
}
