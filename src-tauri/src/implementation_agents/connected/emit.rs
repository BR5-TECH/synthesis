//! Where the activity of an ACP turn goes (EAP-FR-PNWU, EAC-FR-YOEL), and the
//! log records of the executor (EAP-FR-QWOG).
//!
//! Every text is masked here, once, before any reader gets it (EAC-FR-29).
//! The durable sink gets the safe kinds alone, with no payload (EAC-FR-DWGS),
//! and its first failure stops the turn (EAC-FR-ZVRP).

use std::sync::{Arc, Mutex};

use super::stop::{Stop, StopCause};
use crate::implementation_agents::activity::{bounded_payload, summary_line, ActivityKind};
use crate::implementation_agents::{
    is_safe_kind, protocol, AgentActivityEvent, AgentActivitySink, DurableActivity,
    DurableOutputFailure, DurableOutputSink,
};
use crate::log_fields;
use crate::logging::{self, Domain, Fields, LogLevel, LogSink, BUFFER};

/// The domains of every record of the executor (EAC-FR-29).
const DOMAINS: [Domain; 2] = [Domain::Ai, Domain::Backend];

/// The channel of an activity: the agent's protocol messages, its stderr, or
/// the executor itself.
pub(in crate::implementation_agents) const CHANNEL_AGENT: &str = "stdout";
pub(in crate::implementation_agents) const CHANNEL_STDERR: &str = "stderr";
pub(in crate::implementation_agents) const CHANNEL_EXECUTOR: &str = "executor";

/// The activity and the log of one turn.
pub(in crate::implementation_agents) struct TurnEmitter<S: LogSink + Clone + Send + Sync + 'static>
{
    pub(in crate::implementation_agents) log: S,
    pub(in crate::implementation_agents) activity: Option<Arc<dyn AgentActivitySink>>,
    pub(in crate::implementation_agents) durable: Option<Arc<dyn DurableOutputSink>>,
    /// Every value no record may carry: the bearer secret.
    secrets: Vec<String>,
    pub(in crate::implementation_agents) backend_id: String,
    pub(in crate::implementation_agents) transport: &'static str,
    durable_failure: Mutex<Option<DurableOutputFailure>>,
    /// The value every durable activity of this turn carries.
    turn: String,
    stop: Stop,
    /// EAA-FR-GVTB: the fields every record of the turn also names, such as
    /// the A2A task id and its state. Ids and states alone.
    context: Mutex<Fields>,
    /// The `method` field of an activity record: `session/update` for ACP.
    activity_method: &'static str,
}

impl<S: LogSink + Clone + Send + Sync + 'static> TurnEmitter<S> {
    pub(in crate::implementation_agents) fn new(
        log: S,
        activity: Option<Arc<dyn AgentActivitySink>>,
        durable: Option<Arc<dyn DurableOutputSink>>,
        secrets: Vec<String>,
        backend_id: String,
        transport: &'static str,
        stop: Stop,
    ) -> Self {
        TurnEmitter {
            log,
            activity,
            durable,
            secrets: secrets.into_iter().filter(|s| !s.is_empty()).collect(),
            backend_id,
            transport,
            durable_failure: Mutex::new(None),
            turn: crate::notes::new_note_id(),
            stop,
            context: Mutex::new(Fields::new()),
            activity_method: "session/update",
        }
    }

    /// The `method` field of the activity records of a protocol other than
    /// ACP.
    pub(in crate::implementation_agents) fn with_activity_method(
        mut self,
        method: &'static str,
    ) -> Self {
        self.activity_method = method;
        self
    }

    /// EAA-FR-GVTB: set one field that every later record names.
    pub(in crate::implementation_agents) fn set_context(&self, key: &str, value: &str) {
        self.context
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.to_string(), serde_json::json!(value));
    }

    fn context(&self) -> Fields {
        self.context.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// EAC-FR-29: `text` with every held value masked.
    pub(in crate::implementation_agents) fn mask(&self, text: &str) -> String {
        let refs: Vec<&str> = self.secrets.iter().map(String::as_str).collect();
        protocol::mask_secrets(text, &refs)
    }

    /// Emit one activity to the activity sink, the durable sink, and a `DEBUG`
    /// record. The summary and the payload are masked here.
    pub(in crate::implementation_agents) fn emit(
        &self,
        channel: &'static str,
        kind: ActivityKind,
        summary: &str,
        payload: &str,
    ) {
        let summary = summary_line(&self.mask(summary));
        let (payload, payload_truncated) = bounded_payload(&self.mask(payload));
        let event = AgentActivityEvent {
            at: crate::notes::now_rfc3339(),
            channel,
            kind: kind.as_str(),
            summary,
            payload,
            payload_truncated,
        };
        // EAP-FR-QWOG: the record names the backend, the transport, and the
        // kind. Its summary is already masked; a payload stays out of the
        // log, as it can hold a file's content or a command's output.
        let mut fields = log_fields! {
            "backend_id" => self.backend_id.as_str(),
            "transport" => self.transport,
            "method" => self.activity_method,
            "outcome" => "observed",
            "channel" => channel,
            "kind" => event.kind,
        };
        fields.extend(self.context());
        logging::log_debug(&self.log, &BUFFER, &DOMAINS, "agent activity", fields);
        if let Some(sink) = &self.activity {
            sink.activity(event.clone());
        }
        if let Some(durable) = &self.durable {
            self.deliver_durable(durable, &event);
        }
    }

    /// EAC-FR-DWGS / EAC-FR-ZVRP: one safe activity to the durable sink. The
    /// first failure stops the turn and ends delivery.
    fn deliver_durable(&self, durable: &Arc<dyn DurableOutputSink>, event: &AgentActivityEvent) {
        if !is_safe_kind(event.kind) {
            return;
        }
        if self.durable_failure.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
            return;
        }
        let activity = DurableActivity {
            record_id: crate::notes::new_note_id(),
            at: event.at.clone(),
            channel: event.channel,
            kind: event.kind,
            summary: summary_line(&event.summary),
            // EAC-FR-IACL: a protocol agent turn delivers no fact of a call.
            turn: self.turn.clone(),
            text: None,
            parent_call_id: None,
            call: None,
            detail: None,
        };
        if let Err(failure) = durable.record(activity) {
            self.record(
                LogLevel::Error,
                "agent run output could not be kept",
                "durable_output",
                "failed",
                log_fields! { "code" => failure.code.as_str() },
            );
            self.durable_failure.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(failure);
            self.stop.stop(StopCause::DurableFailed);
        }
    }

    /// EAC-FR-ZVRP: the failure the durable sink answered, if any.
    pub(in crate::implementation_agents) fn take_durable_failure(
        &self,
    ) -> Option<DurableOutputFailure> {
        self.durable_failure.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// EAP-FR-QWOG: one log record of the executor. It names the backend id,
    /// the transport, the method, and the outcome. `extra` holds counts and
    /// codes alone.
    pub(in crate::implementation_agents) fn record(
        &self,
        level: LogLevel,
        message: &str,
        method: &str,
        outcome: &str,
        extra: Fields,
    ) {
        let mut fields = log_fields! {
            "backend_id" => self.backend_id.as_str(),
            "transport" => self.transport,
            "method" => method,
            "outcome" => outcome,
        };
        fields.extend(self.context());
        fields.extend(extra);
        logging::log(&self.log, &BUFFER, level, &DOMAINS, message, fields);
    }
}
