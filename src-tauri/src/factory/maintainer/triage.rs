//! MNT-FR-YOAL to MNT-FR-MLLC: one small call that says if an event needs the agent.

use std::time::Duration;

use serde::Deserialize;
use tauri::{AppHandle, Runtime};

use crate::agent_conversations::{ask_background, BackgroundCall, InputSection};
use crate::comments::DiscussionTarget;
use crate::factory::discussions::sees::{triage_facts, Reader};
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::store::home;
use crate::logging::{log_warn, Domain, BUFFER};

use super::load;
use super::model::{MaintainerAction, Signal};

/// MNT-FR-YOAL: the prompt of the call, compiled into the binary.
pub const PROMPT: &str = include_str!("../../../../resources/prompts/event-triage.md");

/// MNT-FR-MLLC.
const LIMIT: Duration = Duration::from_secs(60);
/// MNT-FR-OLPG.
const REASON_CHARS: usize = 300;
/// MNT-FR-YOAL.
const EARLIER_ACTIONS: usize = 5;

/// What the call says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Triage {
    Act,
    /// Nothing is to do, and why.
    Nothing(String),
}

#[derive(Deserialize)]
struct Reply {
    act: bool,
    #[serde(default)]
    reason: String,
}

/// MNT-FR-MLLC: what a reply says. `None` where it can not be read.
pub(super) fn read(reply: &str) -> Option<Triage> {
    let object = reply.get(reply.find('{')?..=reply.rfind('}')?)?;
    let Reply { act, reason } = serde_json::from_str(object).ok()?;
    if act {
        return Some(Triage::Act);
    }
    let reason = reason.split_whitespace().collect::<Vec<_>>().join(" ");
    let reason: String = reason.chars().take(REASON_CHARS).collect();
    (!reason.is_empty()).then_some(Triage::Nothing(reason))
}

fn action_line(action: &MaintainerAction) -> String {
    let outcome = serde_json::to_value(action.outcome).unwrap_or_default();
    let outcome = outcome.as_str().unwrap_or_default().to_string();
    format!("- {} {}: {outcome}", action.at, action.kind.as_str())
}

/// The newest actions on the subject, the newest first.
pub(super) fn earlier(actions: &[MaintainerAction], run_id: Option<&str>) -> String {
    let of_subject = |a: &&MaintainerAction| run_id.is_none() || a.run_id.as_deref() == run_id;
    let newest = actions.iter().rev().filter(of_subject).take(EARLIER_ACTIONS);
    newest.map(action_line).collect::<Vec<_>>().join("\n")
}

/// Ask the background model. `thread` is the discussion that the call counts for.
pub fn ask<R: Runtime>(
    app: &AppHandle<R>,
    target: &DiscussionTarget,
    signals: &[Signal],
    thread: Option<&str>,
) -> Triage {
    let run_id = target.factory_owner().and_then(|(_, subject)| subject);
    let section = |tag: &str, body: String| InputSection {
        tag: tag.into(),
        body: if body.is_empty() { "None.".into() } else { body },
        ..InputSection::default()
    };
    let lines: Vec<String> = signals.iter().map(|s| format!("- {}", s.text)).collect();
    let actions = home(app).and_then(|h| load(&h)).map(|s| s.actions).unwrap_or_default();
    let reader = Reader::new(app, &LiveEffects);
    let call = BackgroundCall {
        prompt: PROMPT,
        input: vec![
            section("signals", lines.join("\n")),
            section("facts", triage_facts(&reader, run_id)),
            section("earlier_actions", earlier(&actions, run_id)),
        ],
        limit: LIMIT,
        spent_on: thread,
    };
    let code = match ask_background(app, call) {
        Ok(reply) => match read(&reply) {
            Some(triage) => return triage,
            None => "reply_not_readable".to_string(),
        },
        Err(code) => code,
    };
    log_warn(
        app,
        &BUFFER,
        &[Domain::Ai, Domain::Backend],
        "an event could not be triaged, so the agent looks at it",
        crate::log_fields! { "code" => code, "signals" => signals.len() },
    );
    Triage::Act
}

#[cfg(test)]
mod tests {
    use super::super::model::{ActionCause, ActionKind, ActionOutcome};
    use super::*;

    // MNT-FR-MLLC, MNT-FR-OLPG: a reply that says nothing to do has a reason in one
    // line. Each other reply starts the turn or can not be read.
    #[test]
    fn a_reply_is_read_or_the_agent_looks() {
        let nothing = |reason: &str| Some(Triage::Nothing(reason.into()));
        let long = "x".repeat(400);
        for (reply, expected) in [
            (r#"{ "act": true, "reason": "It hangs." }"#.to_string(), Some(Triage::Act)),
            (
                "```json\n{\"act\": false, \"reason\": \"It\\ngoes  on.\"}\n```".into(),
                nothing("It goes on."),
            ),
            (format!(r#"{{"act":false,"reason":"{long}"}}"#), nothing(&long[..300])),
            (r#"{ "act": false }"#.into(), None),
            ("Nothing to do.".into(), None),
        ] {
            assert_eq!(read(&reply), expected, "{reply}");
        }
    }

    // MNT-FR-YOAL: the newest actions of the run, and of each run for the floor.
    #[test]
    fn the_earlier_actions_are_the_newest_of_the_subject() {
        let action = |at: usize, run: &str| MaintainerAction {
            id: format!("a{at}"),
            at: format!("t{at}"),
            kind: ActionKind::Restart,
            run_id: Some(run.into()),
            item_id: None,
            cause: ActionCause::Event,
            signals: Vec::new(),
            reason: "SECRET".into(),
            until: Vec::new(),
            outcome: ActionOutcome::Done,
            result: None,
        };
        let actions: Vec<_> =
            (0..8).map(|at| action(at, if at < 6 { "g1" } else { "g2" })).collect();
        let of_run = earlier(&actions, Some("g1"));
        assert_eq!(of_run.lines().count(), 5);
        assert!(of_run.starts_with("- t5 restart: done") && !of_run.contains("SECRET"), "{of_run}");
        assert!(earlier(&actions, None).starts_with("- t7"));
        assert_eq!(earlier(&actions, Some("g9")), "");
    }
}
