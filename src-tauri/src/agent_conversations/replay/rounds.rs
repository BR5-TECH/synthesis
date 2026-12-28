//! What a replay does to the rounds of an entry (`ERP-exchange-replay.md`
//! ERP-FR-GARD, ERP-FR-QZNV, ERP-FR-RVYX, ERP-FR-GVHU, ERP-FR-UGII,
//! ERP-FR-LXFF, ERP-FR-XJGI), and the current names of the tools that its calls name
//! (`PVC-product-vocabulary.md` PVC-FR-LGYT). Every function here is pure.

use super::super::*;
use crate::tools::legacy_names::{self, CallTarget};
use rig::completion::message::{AssistantContent, ToolName, ToolResultContent, UserContent};
use rig::completion::Message;
use std::collections::{BTreeSet, HashMap};

/// ERP-FR-GVHU: the text of a result that a replay omits to save room.
pub(in crate::agent_conversations) const RESULT_OMITTED_LINE: &str =
    "[Result omitted to save room. Read it again if you need it.]";

/// ERP-FR-QZNV: the result of a call that a contribution left undispatched.
pub(in crate::agent_conversations) fn not_run_line(tool: &str) -> String {
    format!("Not run: the turn ended on {tool}.")
}

/// The calls of an assistant message, where it is one.
fn calls_of(message: &Message) -> Vec<&rig::completion::message::ToolCall> {
    match message {
        Message::Assistant(assistant) => assistant
            .content
            .iter()
            .filter_map(|c| match c {
                AssistantContent::ToolCall(call) => Some(call),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// ERP-FR-GARD, CVL-FR-BSMY: `messages` as they can stand after a conversation
/// that is not the one they were made in. An Anthropic model can bind its
/// thinking to each byte before it, so on that provider the thinking goes, and
/// a reply that held nothing else goes with it. No model is named here: a model
/// that is newer than the catalog of the framework binds its thinking too.
pub(in crate::agent_conversations) fn without_bound_thinking(
    provider: &str,
    mut messages: Vec<Message>,
) -> Vec<Message> {
    if provider != "anthropic" {
        return messages;
    }
    messages.retain_mut(|message| {
        let Message::Assistant(reply) = message else { return true };
        reply.content.retain(|part| !matches!(part, AssistantContent::Reasoning(_)));
        !reply.content.is_empty()
    });
    messages
}

/// ERP-FR-RVYX: replace the text of the result of the call `call_id` with
/// `text`. Returns whether a result was found.
pub(in crate::agent_conversations) fn replace_result(
    rounds: &mut [Message],
    call_id: &str,
    text: &str,
) -> bool {
    let mut found = false;
    for message in rounds.iter_mut() {
        let Message::User { content } = message else { continue };
        for part in content.iter_mut() {
            if let UserContent::ToolResult(result) = part {
                if result.call.wire() == call_id {
                    result.content = vec![ToolResultContent::text(text.to_string())];
                    found = true;
                }
            }
        }
    }
    found
}

/// ERP-FR-GVHU: replace every result of `rounds` with the omitted line.
/// Returns how many results changed.
pub(in crate::agent_conversations) fn omit_results(rounds: &mut [Message]) -> usize {
    let mut changed = 0;
    for message in rounds.iter_mut() {
        let Message::User { content } = message else { continue };
        for part in content.iter_mut() {
            let UserContent::ToolResult(result) = part else { continue };
            let already = matches!(result.content.as_slice(),
                [ToolResultContent::Text(t)] if t.text == RESULT_OMITTED_LINE);
            if !already {
                result.content = vec![ToolResultContent::text(RESULT_OMITTED_LINE.to_string())];
                changed += 1;
            }
        }
    }
    changed
}

/// PVC-FR-LGYT, PVC-FR-PXOE: the rounds with each call, and each result, of a
/// legacy name read as a call of the tool's current name, for a conversation
/// of `target`. A renamed call loses its provider item, which holds the old
/// name. Every other part is as stored.
fn with_current_names(rounds: &[Message], target: CallTarget) -> Vec<Message> {
    let current = |name: &ToolName| -> Option<ToolName> {
        let now = legacy_names::current_name(name.as_str(), target);
        (now != name.as_str()).then(|| ToolName::new(now).ok()).flatten()
    };
    let mut out = rounds.to_vec();
    for message in out.iter_mut() {
        match message {
            Message::Assistant(assistant) => {
                for block in assistant.content.iter_mut() {
                    if let AssistantContent::ToolCall(call) = block {
                        if let Some(now) = current(&call.function.name) {
                            call.function.name = now;
                            call.native = None;
                        }
                    }
                }
            }
            Message::User { content } => {
                for part in content.iter_mut() {
                    if let UserContent::ToolResult(result) = part {
                        if let Some(now) = current(&result.name) {
                            result.name = now;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// ERP-FR-UGII: the rounds with every round that calls a tool not in `offered`
/// replayed as text: its reply as one assistant message, and its results as
/// one user message.
fn with_text_rounds(rounds: &[Message], offered: &BTreeSet<String>) -> Vec<Message> {
    let mut out = Vec::with_capacity(rounds.len());
    let mut texted: BTreeSet<String> = BTreeSet::new();
    let mut pending: Vec<String> = Vec::new();
    let flush = |out: &mut Vec<Message>, pending: &mut Vec<String>| {
        if !pending.is_empty() {
            out.push(Message::user(pending.join("\n\n")));
            pending.clear();
        }
    };
    for message in rounds {
        let calls = calls_of(message);
        if !calls.is_empty() {
            flush(&mut out, &mut pending);
            if calls.iter().any(|call| !offered.contains(call.function.name.as_str())) {
                texted.extend(calls.iter().map(|call| call.id.wire().into_owned()));
                out.push(Message::assistant(compaction::message_text(message)));
                continue;
            }
        }
        let is_texted_result = matches!(message, Message::User { content }
            if !content.is_empty() && content.iter().all(|part| matches!(part,
                UserContent::ToolResult(r) if texted.contains(r.call.wire().as_ref()))));
        if is_texted_result {
            pending.push(compaction::message_text(message));
            continue;
        }
        flush(&mut out, &mut pending);
        out.push(message.clone());
    }
    flush(&mut out, &mut pending);
    out
}

/// ERP-FR-XJGI: the id of call `n` of entry `seq`: 9 base-36 characters, the
/// same on every turn.
pub(in crate::agent_conversations) fn derived_call_id(seq: u64, n: usize) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(format!("{seq}:{n}").as_bytes());
    let mut value = u64::from_le_bytes(digest[..8].try_into().unwrap_or_default());
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut id = String::with_capacity(9);
    for _ in 0..9 {
        id.push(DIGITS[(value % 36) as usize] as char);
        value /= 36;
    }
    id
}

/// ERP-FR-GAXX: the rounds with a derived id for each call and its result, and
/// the content as stored.
fn renamed_rounds(rounds: &[Message], seq: u64) -> Vec<Message> {
    let mut ids: HashMap<String, String> = HashMap::new();
    let mut next = 0usize;
    let mut out = rounds.to_vec();
    for message in out.iter_mut() {
        match message {
            Message::Assistant(assistant) => {
                for block in assistant.content.iter_mut() {
                    if let AssistantContent::ToolCall(call) = block {
                        let fresh = derived_call_id(seq, next);
                        next += 1;
                        ids.insert(call.id.wire().into_owned(), fresh.clone());
                        call.id = rig::completion::message::CallId::from_wire(fresh);
                    }
                }
            }
            Message::User { content } => {
                for part in content.iter_mut() {
                    if let UserContent::ToolResult(result) = part {
                        if let Some(fresh) = ids.get(result.call.wire().as_ref()) {
                            result.call =
                                rig::completion::message::CallId::from_wire(fresh.clone());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The wire ids of the calls of `rounds`.
pub(in crate::agent_conversations) fn call_ids(rounds: &[Message]) -> Vec<String> {
    rounds.iter().flat_map(calls_of).map(|call| call.id.wire().into_owned()).collect()
}

/// ERP-FR-XJGI: the rounds for another provider or model: no reasoning, no
/// provider-native item, and a derived id for each call and its result.
fn canonical_rounds(rounds: &[Message], seq: u64) -> Vec<Message> {
    let mut ids: HashMap<String, String> = HashMap::new();
    let mut next = 0usize;
    let mut out = Vec::with_capacity(rounds.len());
    for message in rounds {
        match message {
            Message::Assistant(assistant) => {
                let mut copy = assistant.clone();
                copy.origin = None;
                copy.content = assistant
                    .content
                    .iter()
                    .filter_map(|block| match block {
                        AssistantContent::Text(_) => Some(block.canonical()),
                        AssistantContent::ToolCall(call) => {
                            let fresh = derived_call_id(seq, next);
                            next += 1;
                            ids.insert(call.id.wire().into_owned(), fresh.clone());
                            let mut call = call.clone();
                            call.native = None;
                            call.id = rig::completion::message::CallId::from_wire(fresh);
                            Some(AssistantContent::ToolCall(call))
                        }
                        _ => None,
                    })
                    .collect();
                if !copy.content.is_empty() {
                    out.push(Message::Assistant(copy));
                }
            }
            Message::User { content } => {
                let content = content
                    .iter()
                    .map(|part| match part {
                        UserContent::ToolResult(result) => {
                            let mut result = result.clone();
                            if let Some(fresh) = ids.get(result.call.wire().as_ref()) {
                                result.call =
                                    rig::completion::message::CallId::from_wire(fresh.clone());
                            }
                            UserContent::ToolResult(result)
                        }
                        other => other.clone(),
                    })
                    .collect();
                out.push(Message::User { content });
            }
            other => out.push(other.clone()),
        }
    }
    out
}

/// How a replay treats the ids and the provider items of an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::agent_conversations) enum Identity {
    /// ERP-FR-LXFF: as stored.
    Stored,
    /// ERP-FR-GAXX: derived ids, the content as stored.
    Renamed,
    /// ERP-FR-XJGI: derived ids, and no reasoning or provider item.
    Canonical,
}

/// ERP-FR-UGII, ERP-FR-LXFF, ERP-FR-XJGI, ERP-FR-GAXX: the rounds of an entry
/// as the current turn replays them. A call of a legacy name is read as a call
/// of its current name first (PVC-FR-LGYT), so that it is compared with
/// `offered` by that name.
pub(in crate::agent_conversations) fn rounds_for_turn(
    rounds: &[Message],
    offered: &BTreeSet<String>,
    identity: Identity,
    seq: u64,
    target: CallTarget,
) -> Vec<Message> {
    let current = with_current_names(rounds, target);
    let texted = with_text_rounds(&current, offered);
    match identity {
        Identity::Stored => texted,
        Identity::Renamed => renamed_rounds(&texted, seq),
        Identity::Canonical => canonical_rounds(&texted, seq),
    }
}

/// ERP-FR-QZNV: the result messages of a reply that ended the turn on the
/// call at `ending`: its real result, and the not-run line for every other
/// call.
pub(in crate::agent_conversations) fn ending_results(
    calls: &[rig::completion::message::ToolCall],
    ending: usize,
    result: &str,
) -> Vec<Message> {
    let tool = calls.get(ending).map_or("", |call| call.function.name.as_str()).to_string();
    calls
        .iter()
        .enumerate()
        .map(|(index, call)| {
            let text = if index == ending { result.to_string() } else { not_run_line(&tool) };
            Message::tool_result(call.id.clone(), call.function.name.clone(), text)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rig::completion::message::{AssistantMessage, CallId, ToolCall, ToolFunction};

    fn call(id: &str, name: &str) -> ToolCall {
        ToolCall::from_wire(
            id,
            ToolFunction::new(
                rig::completion::message::ToolName::new(name).expect("a tool name"),
                serde_json::json!({ "path": "a" }),
            ),
        )
    }

    fn round(id: &str, name: &str, result: &str) -> Vec<Message> {
        let c = call(id, name);
        vec![
            Message::Assistant(AssistantMessage::new(vec![
                AssistantContent::text("Looking."),
                AssistantContent::ToolCall(c.clone()),
            ])),
            Message::tool_result(c.id.clone(), c.function.name.clone(), result),
        ]
    }

    fn result_texts(rounds: &[Message]) -> Vec<String> {
        rounds
            .iter()
            .flat_map(|m| match m {
                Message::User { content } => content
                    .iter()
                    .filter_map(|p| match p {
                        UserContent::ToolResult(r) => {
                            Some(compaction::message_text(&Message::User {
                                content: vec![UserContent::ToolResult(r.clone())],
                            }))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>(),
                _ => Vec::new(),
            })
            .collect()
    }

    fn offered(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    // ERP-FR-RVYX: one result is replaced by its call id; ERP-FR-GVHU: every
    // result is replaced by the omitted line, once.
    #[test]
    fn results_are_replaced_and_omitted() {
        let mut rounds = round("c1", "read_file", "TEXT");
        rounds.extend(round("c2", "read_file", "MORE"));
        assert!(replace_result(&mut rounds, "c1", "[Outdated: a]"));
        assert!(!replace_result(&mut rounds, "c9", "x"));
        let texts = result_texts(&rounds);
        assert!(texts[0].ends_with("[Outdated: a]") && texts[1].ends_with("MORE"), "{texts:?}");
        assert_eq!(omit_results(&mut rounds), 2);
        assert_eq!(omit_results(&mut rounds), 0, "already omitted");
        assert!(result_texts(&rounds).iter().all(|t| t.ends_with(RESULT_OMITTED_LINE)));
    }

    // ERP-FR-UGII: a round that calls a tool the turn is not offered becomes
    // one assistant text and one user text; other rounds stay native.
    #[test]
    fn a_round_of_a_tool_not_offered_becomes_text() {
        let mut rounds = round("c1", "list_plan_issues", "ISSUES");
        rounds.extend(round("c2", "read_file", "FILE"));
        let out = rounds_for_turn(
            &rounds,
            &offered(&["read_file"]),
            Identity::Stored,
            1,
            CallTarget::Other,
        );
        assert_eq!(out.len(), 4);
        assert!(calls_of(&out[0]).is_empty(), "the first round is text");
        let Message::Assistant(text) = &out[0] else { panic!("assistant") };
        assert!(
            matches!(&text.content[0], AssistantContent::Text(t) if t.text.contains("list_plan_issues"))
        );
        assert!(matches!(&out[1], Message::User { content }
            if matches!(&content[0], UserContent::Text(t) if t.text.contains("ISSUES"))));
        assert_eq!(calls_of(&out[2]).len(), 1, "the second round stays native");
        assert_eq!(out[3], rounds[3]);
    }

    // ERP-FR-GARD, CVL-FR-BSMY: on `anthropic` the thinking goes, a reply with
    // nothing else goes with it, and the text, the calls, and their ids stay.
    // Every other provider keeps its thinking.
    #[test]
    fn only_anthropic_rounds_lose_their_thinking() {
        let think =
            || AssistantContent::Reasoning(rig::completion::message::Reasoning::new("think"));
        let plain = round("toolu_1", "read_file", "FILE");
        let mut thought = plain.clone();
        let Message::Assistant(reply) = &mut thought[0] else { panic!("assistant") };
        reply.content.insert(0, think());
        reply.content.push(think());
        thought.push(Message::Assistant(AssistantMessage::new(vec![think()])));

        assert_eq!(without_bound_thinking("anthropic", thought.clone()), plain);
        for provider in ["openai", "openrouter", "custom"] {
            assert_eq!(without_bound_thinking(provider, thought.clone()), thought, "{provider}");
        }
    }

    // ERP-FR-LXFF: under the same provider and model, the rounds stay as
    // stored. ERP-FR-XJGI: under another, reasoning goes and ids are derived,
    // the same on every turn.
    #[test]
    fn another_model_gets_canonical_rounds_with_derived_ids() {
        let mut rounds = round("c1", "read_file", "FILE");
        if let Message::Assistant(a) = &mut rounds[0] {
            a.content.insert(
                0,
                AssistantContent::Reasoning(rig::completion::message::Reasoning::new("think")),
            );
        }
        let all = offered(&["read_file"]);
        assert_eq!(rounds_for_turn(&rounds, &all, Identity::Stored, 7, CallTarget::Other), rounds);
        let out = rounds_for_turn(&rounds, &all, Identity::Canonical, 7, CallTarget::Other);
        assert_eq!(
            out,
            rounds_for_turn(&rounds, &all, Identity::Canonical, 7, CallTarget::Other),
            "stable"
        );
        let Message::Assistant(a) = &out[0] else { panic!("assistant") };
        assert!(!a.content.iter().any(|c| matches!(c, AssistantContent::Reasoning(_))));
        let id = calls_of(&out[0])[0].id.wire().into_owned();
        assert_eq!(id, derived_call_id(7, 0));
        assert_eq!(id.len(), 9);
        assert!(id.chars().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase()));
        let Message::User { content } = &out[1] else { panic!("user") };
        let UserContent::ToolResult(r) = &content[0] else { panic!("result") };
        assert_eq!(r.call.wire(), id.as_str(), "the result follows its call");
        assert_ne!(derived_call_id(7, 0), derived_call_id(7, 1));
        assert_ne!(derived_call_id(7, 0), derived_call_id(8, 0));
    }

    // ERP-FR-GAXX: renamed rounds keep their reasoning and get derived ids
    // that their results follow.
    #[test]
    fn renamed_rounds_keep_their_content() {
        let mut rounds = round("call_0", "read_file", "FILE");
        if let Message::Assistant(a) = &mut rounds[0] {
            a.content.insert(
                0,
                AssistantContent::Reasoning(rig::completion::message::Reasoning::new("think")),
            );
        }
        let out = rounds_for_turn(
            &rounds,
            &offered(&["read_file"]),
            Identity::Renamed,
            3,
            CallTarget::Other,
        );
        let Message::Assistant(a) = &out[0] else { panic!("assistant") };
        assert!(a.content.iter().any(|c| matches!(c, AssistantContent::Reasoning(_))));
        assert_eq!(call_ids(&out), vec![derived_call_id(3, 0)]);
        let Message::User { content } = &out[1] else { panic!("user") };
        let UserContent::ToolResult(r) = &content[0] else { panic!("result") };
        assert_eq!(r.call.wire(), derived_call_id(3, 0).as_str());
        assert_eq!(call_ids(&rounds), vec!["call_0".to_string()]);
    }

    /// The names of the calls and of the results of `rounds`, in order.
    fn names(rounds: &[Message]) -> (Vec<String>, Vec<String>) {
        let calls = rounds.iter().flat_map(calls_of).map(|c| c.function.name.to_string()).collect();
        let results = rounds
            .iter()
            .flat_map(|m| match m {
                Message::User { content } => content
                    .iter()
                    .filter_map(|p| match p {
                        UserContent::ToolResult(r) => Some(r.name.to_string()),
                        _ => None,
                    })
                    .collect::<Vec<_>>(),
                _ => Vec::new(),
            })
            .collect();
        (calls, results)
    }

    // PVC-FR-LGYT, ERP-FR-UGII: a stored call of a legacy task-tool name is
    // replayed as a native call of its current name, which the turn offers,
    // and its result names that tool too.
    #[test]
    fn a_legacy_call_is_replayed_as_a_call_of_its_current_name() {
        let mut rounds = round("c1", "read_draft", "PROMPT");
        rounds.extend(round("c2", "search_changes", "HITS"));
        let all = offered(&["read_task", "search_tasks"]);
        for identity in [Identity::Stored, Identity::Renamed, Identity::Canonical] {
            let out = rounds_for_turn(&rounds, &all, identity, 4, CallTarget::Other);
            let (calls, results) = names(&out);
            assert_eq!(calls, vec!["read_task", "search_tasks"], "{identity:?}");
            assert_eq!(results, vec!["read_task", "search_tasks"], "{identity:?}");
            assert_eq!(calls_of(&out[0]).len(), 1, "the round stays native: {identity:?}");
        }
        assert_eq!(
            names(&rounds).0,
            vec!["read_draft", "search_changes"],
            "the entry is unchanged"
        );
    }

    // PVC-FR-PXOE: a name that an OpenSpec tool and a task tool had is read as
    // the OpenSpec tool on an OpenSpec change, and as the task tool on any other
    // target.
    #[test]
    fn a_shared_old_name_maps_by_its_target() {
        let rounds = round("c1", "propose_change_edits", "RECORDED");
        let all = offered(&["propose_openspec_change_edits", "propose_task_edits"]);
        let on_change =
            rounds_for_turn(&rounds, &all, Identity::Stored, 1, CallTarget::OpenSpecChange);
        assert_eq!(names(&on_change).0, vec!["propose_openspec_change_edits"]);
        assert_eq!(names(&on_change).1, vec!["propose_openspec_change_edits"]);
        let on_task = rounds_for_turn(&rounds, &all, Identity::Stored, 1, CallTarget::Other);
        assert_eq!(names(&on_task).0, vec!["propose_task_edits"]);
        assert_eq!(names(&on_task).1, vec!["propose_task_edits"]);
    }

    // PVC-FR-LGYT, ERP-FR-LXFF: in one round, the call of a legacy name loses
    // its provider item, which holds the old name. The call of a current name
    // beside it keeps its item under `Identity::Stored`.
    #[test]
    fn a_legacy_call_loses_its_provider_item_and_its_neighbour_keeps_one() {
        let legacy = call("c1", "read_change");
        let current = call("c2", "read_file");
        let rounds = vec![
            Message::Assistant(AssistantMessage::new(vec![
                AssistantContent::ToolCall(legacy.clone())
                    .with_native(serde_json::json!({ "name": "read_change" })),
                AssistantContent::ToolCall(current.clone())
                    .with_native(serde_json::json!({ "name": "read_file" })),
            ])),
            Message::tool_result(legacy.id.clone(), legacy.function.name.clone(), "PROMPT"),
            Message::tool_result(current.id.clone(), current.function.name.clone(), "FILE"),
        ];
        let out = rounds_for_turn(
            &rounds,
            &offered(&["read_task", "read_file"]),
            Identity::Stored,
            1,
            CallTarget::Other,
        );
        let Message::Assistant(assistant) = &out[0] else { panic!("assistant") };
        let items: Vec<(String, Option<serde_json::Value>)> = assistant
            .content
            .iter()
            .filter_map(|block| match block {
                AssistantContent::ToolCall(c) => {
                    Some((c.function.name.to_string(), block.native_item().cloned()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            items,
            vec![
                ("read_task".to_string(), None),
                ("read_file".to_string(), Some(serde_json::json!({ "name": "read_file" }))),
            ],
        );
        assert_eq!(call_ids(&out), vec!["c1".to_string(), "c2".to_string()], "stored ids");
    }

    // PVC-FR-PXOE: a call of a name that is not a legacy name is replayed as
    // stored.
    #[test]
    fn a_call_of_another_name_is_replayed_as_stored() {
        let rounds = round("c1", "read_file", "FILE");
        for target in [CallTarget::Other, CallTarget::OpenSpecChange] {
            let out =
                rounds_for_turn(&rounds, &offered(&["read_file"]), Identity::Stored, 1, target);
            assert_eq!(out, rounds, "{target:?}");
        }
    }

    // ERP-FR-QZNV: the ending call keeps its result, and every other call gets
    // the not-run line naming the ending tool.
    #[test]
    fn the_ending_call_keeps_its_result() {
        let calls = vec![call("c1", "read_file"), call("c2", "ask_user_comment")];
        let out = ending_results(&calls, 1, "posted");
        let texts = result_texts(&out);
        assert!(texts[0].ends_with("Not run: the turn ended on ask_user_comment."), "{texts:?}");
        assert!(texts[1].ends_with("posted"), "{texts:?}");
        let Message::User { content } = &out[0] else { panic!("user") };
        let UserContent::ToolResult(r) = &content[0] else { panic!("result") };
        assert_eq!(r.call, CallId::from_wire("c1"));
    }
}
