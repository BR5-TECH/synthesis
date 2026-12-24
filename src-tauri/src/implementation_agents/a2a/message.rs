//! The messages an A2A turn sends (EAA-FR-QMBE, EAA-FR-NPGZ, EAA-FR-SAVM,
//! EAA-FR-WZKG).

use serde_json::{json, Map, Value};

use super::super::protocol::AgentTaskRequest;
use super::super::TurnKind;

/// EAA-FR-NPGZ: the metadata keys of every message.
pub(super) const META_TURN_KIND: &str = "synthesis.turn_kind";
pub(super) const META_SKILL_ID: &str = "synthesis.skill_id";

/// Where a message goes: a new task, a new task in a context, or the same
/// task.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Target {
    pub context_id: Option<String>,
    pub task_id: Option<String>,
    /// EAA-FR-WZKG: the earlier task of a new task in the same context.
    pub reference_task_ids: Vec<String>,
}

/// EAA-FR-QMBE, EAA-FR-NPGZ: one `ROLE_USER` message with a new
/// `messageId`, a `text` part, and a `data` part with the task document.
pub(super) fn build(
    text: &str,
    document: &[u8],
    target: &Target,
    turn_kind: TurnKind,
    skill_id: Option<&str>,
) -> Value {
    let data: Value = serde_json::from_slice(document).unwrap_or(Value::Null);
    let mut message = Map::new();
    message.insert("messageId".into(), json!(crate::notes::new_note_id()));
    message.insert("role".into(), json!("ROLE_USER"));
    message.insert(
        "parts".into(),
        json!([
            { "text": text, "mediaType": "text/plain" },
            { "data": data, "mediaType": "application/json" },
        ]),
    );
    if let Some(context) = &target.context_id {
        message.insert("contextId".into(), json!(context));
    }
    if let Some(task) = &target.task_id {
        message.insert("taskId".into(), json!(task));
    }
    if !target.reference_task_ids.is_empty() {
        message.insert("referenceTaskIds".into(), json!(target.reference_task_ids));
    }
    let mut metadata = Map::new();
    metadata.insert(META_TURN_KIND.into(), json!(turn_kind.as_str()));
    metadata.insert(META_SKILL_ID.into(), skill_id.map_or(Value::Null, |s| json!(s)));
    message.insert("metadata".into(), Value::Object(metadata));
    json!({ "message": Value::Object(message) })
}

/// EAA-FR-QMBE: the text of a fresh turn: the instruction and the response
/// contract.
pub(super) fn fresh_text(task: &AgentTaskRequest, contract: &str) -> String {
    format!("{}\n\n{contract}", task.instruction)
}

/// EAA-FR-SAVM, ESU-FR-RYRO: the text of a resumed turn: the author's
/// answers or the correction, then the instruction and the response contract.
pub(super) fn resume_text(task: &AgentTaskRequest, contract: &str) -> String {
    let input = task.input.as_ref();
    let mut lead = String::new();
    let answers = input
        .and_then(|i| i.get("escalation_answers"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if !answers.is_empty() {
        lead.push_str("The author answered your questions:\n");
        for (index, answer) in answers.iter().enumerate() {
            let text = answer.get("answer").and_then(Value::as_str).unwrap_or_default();
            // The positions of the answers count from 1, as the questions do.
            let position =
                answer.get("position").and_then(Value::as_u64).unwrap_or(index as u64 + 1);
            lead.push_str(&format!("{position}. {text}"));
            if let Some(note) = answer.get("note").and_then(Value::as_str) {
                lead.push_str(&format!(" ({note})"));
            }
            lead.push('\n');
        }
    }
    if let Some(correction) = input.and_then(|i| i.get("correction")).and_then(Value::as_str) {
        lead.push_str("Correct your answer: ");
        lead.push_str(correction);
        lead.push('\n');
    }
    if lead.is_empty() {
        return fresh_text(task, contract);
    }
    format!("{lead}\n{}", fresh_text(task, contract))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(input: Value) -> AgentTaskRequest {
        serde_json::from_value(json!({
            "protocol_version": 1,
            "instruction": "Do the work.",
            "input": input,
            "execution": { "timeout_ms": 60000, "cancellation": "caller_controlled" },
        }))
        .unwrap()
    }

    // EAA-FR-QMBE, EAA-FR-NPGZ: a fresh message is a ROLE_USER message with a
    // text part and a data part, and its metadata names the turn kind and the
    // skill.
    #[test]
    fn a_fresh_message_has_two_parts_and_the_metadata() {
        let sent = build(
            "text",
            br#"{"protocol_version":1}"#,
            &Target::default(),
            TurnKind::Work,
            Some("code"),
        );
        let message = &sent["message"];
        assert_eq!(message["role"], "ROLE_USER");
        assert!(!message["messageId"].as_str().unwrap().is_empty());
        let parts = message["parts"].as_array().unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["text"], "text");
        assert_eq!(parts[1]["data"]["protocol_version"], 1);
        assert_eq!(message["metadata"][META_TURN_KIND], "work");
        assert_eq!(message["metadata"][META_SKILL_ID], "code");
        assert!(message.get("taskId").is_none());
        assert!(message.get("contextId").is_none());
        let other = build("t", b"{}", &Target::default(), TurnKind::Work, None);
        assert_ne!(other["message"]["messageId"], message["messageId"]);
    }

    // EAA-FR-SAVM, EAA-FR-WZKG: a message to the same task names the task and
    // its context; a new task in the context names the earlier task.
    #[test]
    fn a_resumed_message_names_its_task_or_context() {
        let same = Target {
            context_id: Some("ctx".into()),
            task_id: Some("t1".into()),
            reference_task_ids: vec![],
        };
        let sent = build("t", b"{}", &same, TurnKind::Work, None);
        assert_eq!(sent["message"]["taskId"], "t1");
        assert_eq!(sent["message"]["contextId"], "ctx");
        let new = Target {
            context_id: Some("ctx".into()),
            task_id: None,
            reference_task_ids: vec!["t1".into()],
        };
        let sent = build("t", b"{}", &new, TurnKind::Work, None);
        assert!(sent["message"].get("taskId").is_none());
        assert_eq!(sent["message"]["referenceTaskIds"], json!(["t1"]));
    }

    // EAA-FR-SAVM, ESU-FR-RYRO: the answers, or the correction, lead the text
    // of a resumed turn.
    #[test]
    fn the_resume_text_holds_the_answers_or_the_correction() {
        let answered = task(json!({ "escalation_answers": [
            { "position": 1, "answer": "Use Postgres", "summary": "Postgres", "note": "the 16 one" }
        ]}));
        let text = resume_text(&answered, "CONTRACT");
        assert!(
            text.starts_with("The author answered your questions:\n1. Use Postgres (the 16 one)")
        );
        assert!(text.ends_with("Do the work.\n\nCONTRACT"));
        let corrected = task(json!({ "correction": "Send one JSON document." }));
        assert!(resume_text(&corrected, "C")
            .starts_with("Correct your answer: Send one JSON document."));
        assert_eq!(resume_text(&task(json!({})), "C"), "Do the work.\n\nC");
    }
}
