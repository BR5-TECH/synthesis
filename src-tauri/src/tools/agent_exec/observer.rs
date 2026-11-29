//! Watching a run happen (EAC-FR-32), and the small results the launch reads
//! back from it.
//!
//! Split out of `agent_exec.rs` for size alone. The items keep the visibility
//! they had, widened to `pub(super)` only where the module root or a sibling
//! part calls them.

use std::sync::Arc;

use super::*;

// ---------------------------------------------------------------------------
// Watching a run happen (EAC-FR-32)
// ---------------------------------------------------------------------------

/// Turns raw lines into masked, normalized activity, and hands each one to the
/// log and to the caller's sink.
///
/// It sits between the runtime and everyone downstream precisely so that
/// masking happens once, here, on the only path a byte of either stream can
/// take to a reader. Nothing below it is trusted to mask, and nothing above it
/// has to.
pub(super) struct LaunchObserver<'a, S: LogSink + Clone + Send + Sync + 'static> {
    pub(super) descriptor: &'static descriptor::VendorExecutionDescriptor,
    /// Every value this launch handed the container that a record may not
    /// carry, owned because the observer outlives the borrows they came from.
    pub(super) secrets: Vec<String>,
    /// How many bytes an unterminated piece has to hold back so that a secret
    /// split across a delivery boundary is never emitted as a fragment.
    pub(super) carry_len: usize,
    pub(super) sink: Option<&'a Arc<dyn AgentActivitySink>>,
    /// EAC-FR-VSNM: who must keep the run, if anyone.
    pub(super) durable: Option<&'a Arc<dyn DurableOutputSink>>,
    /// EAC-FR-CPEP: linked to the caller's token. A durable failure cancels
    /// this one and never the caller's own.
    pub(super) cancel: runtime::CancellationToken,
    /// EAC-FR-DUTR: the first failure the durable sink answered, which ends
    /// delivery.
    pub(super) durable_failure: std::sync::Mutex<Option<DurableOutputFailure>>,
    pub(super) log: S,
    /// EAC-FR-42: whether this execution may write `DEBUG` records into the
    /// session buffer at all.
    ///
    /// False for an execution carrying the semantic-rebase mount, whose task
    /// holds a captured graduation prompt and whose streams hold the
    /// specification text the agent is reading and writing — material a
    /// reconciliation's records may not carry at any level a reader can lower
    /// the floor to (per `../core/GRB-graduation-rebase.md` GRB-FR-OHWT). The
    /// **sink is unaffected**: the turn stays watchable in the run's own
    /// activity stream.
    pub(super) logs_activity: bool,
    /// EAC-FR-HRTK, EAC-FR-QLMD: the milestone state of this call, present for
    /// the four kinds of turn that announce milestones.
    pub(super) milestones: Option<std::sync::Mutex<milestone::MilestoneState>>,
    pub(super) vendor: String,
    pub(super) container: String,
    /// One per channel, holding the tail of an unterminated piece.
    pub(super) carry: std::sync::Mutex<(Vec<u8>, Vec<u8>)>,
}

impl<'a, S: LogSink + Clone + Send + Sync + 'static> LaunchObserver<'a, S> {
    /// Emit one activity to every reader of this run.
    pub(super) fn emit(&self, event: AgentActivityEvent) {
        // A record per event, at DEBUG. The level is what lets a reader who is
        // chasing something else raise the floor and put a chatty run back in
        // the background, without the run having to be less observable
        // (LOG-FR-07) — except for the one execution kind that may write no
        // such record at all (EAC-FR-42).
        if self.logs_activity {
            logging::log_debug(
                &self.log,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent activity",
                log_fields! {
                    "vendor" => self.vendor.as_str(),
                    "container" => self.container.as_str(),
                    "channel" => event.channel,
                    "kind" => event.kind,
                    "summary" => event.summary.as_str(),
                    // The whole event, so a reader who exports or copies a record
                    // has what the panel showed rather than a shortened form of it.
                    "event" => event.payload.as_str(),
                    "event_truncated" => event.payload_truncated,
                },
            );
        }
        if let Some(sink) = self.sink {
            sink.activity(event.clone());
        }
        if let Some(durable) = self.durable {
            self.deliver_durable(durable, &event);
        }
    }

    /// EAC-FR-DWGS / EAC-FR-IRKZ / EAC-FR-CXUE: hand one safe activity to the
    /// durable sink and wait for its answer.
    ///
    /// An excluded kind goes no further than this check, and what is built
    /// here has no payload field. The first failure cancels the run through the
    /// linked token and ends delivery (EAC-FR-DUTR, EAC-FR-CPEP).
    fn deliver_durable(&self, durable: &Arc<dyn DurableOutputSink>, event: &AgentActivityEvent) {
        if !is_safe_kind(event.kind) {
            return;
        }
        {
            let failed = match self.durable_failure.lock() {
                Ok(held) => held.is_some(),
                Err(poisoned) => poisoned.into_inner().is_some(),
            };
            if failed {
                return;
            }
        }
        let activity = DurableActivity {
            record_id: crate::notes::new_note_id(),
            at: event.at.clone(),
            channel: event.channel,
            kind: event.kind,
            summary: descriptor::summary_line(&event.summary),
        };
        if let Err(failure) = durable.record(activity) {
            logging::log_error(
                &self.log,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent run output could not be kept",
                log_fields! {
                    "vendor" => self.vendor.as_str(),
                    "container" => self.container.as_str(),
                    "code" => failure.code.as_str(),
                },
            );
            match self.durable_failure.lock() {
                Ok(mut held) => held.get_or_insert(failure),
                Err(poisoned) => poisoned.into_inner().get_or_insert(failure),
            };
            self.cancel.cancel();
        }
    }

    /// EAC-FR-ZVRP: the failure the durable sink answered, if it answered one.
    pub(super) fn take_durable_failure(&self) -> Option<DurableOutputFailure> {
        match self.durable_failure.lock() {
            Ok(mut held) => held.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        }
    }

    /// One masked, bounded piece of text, read as an activity and emitted.
    fn observe(&self, channel: runtime::StreamChannel, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        let masked = protocol::mask_secrets(text, &self.secret_refs());
        let read = match channel {
            // Both pinned protocols define stderr as diagnostics and nothing
            // else (CCP-FR-14, CDX-FR-18), so there is no event vocabulary to
            // read it against — what it says is what it says.
            runtime::StreamChannel::Stderr => descriptor::VendorActivity {
                kind: descriptor::ActivityKind::Diagnostic,
                summary: descriptor::summary_line(&masked),
            },
            runtime::StreamChannel::Stdout => match self.read_stdout(&masked) {
                Some(read) => read,
                // EAC-FR-HTSN: every line of the message became a milestone.
                None => return,
            },
        };
        let (payload, payload_truncated) = bounded_payload(&masked);
        self.emit(AgentActivityEvent {
            at: crate::notes::now_rfc3339(),
            channel: channel.as_str(),
            kind: read.kind.as_str(),
            summary: read.summary,
            payload,
            payload_truncated,
        });
    }

    /// EAC-FR-HRTK / EAC-FR-HTSN: one masked stdout line read as an activity,
    /// after the milestone markers in its agent text became activities of
    /// their own. `None` where nothing of the message is left to report.
    fn read_stdout(&self, masked: &str) -> Option<descriptor::VendorActivity> {
        let Some(state) = self.milestones.as_ref() else {
            return Some(self.descriptor.activity(masked));
        };
        let texts = std::cell::RefCell::new(Vec::<String>::new());
        let read = self.descriptor.activity_filtered(masked, &|text| {
            texts.borrow_mut().push(text.to_string());
            text.to_string()
        });
        let texts = texts.into_inner();
        if !texts.iter().any(|text| text.contains("SYNTHESIS_MILESTONE")) {
            return Some(read);
        }
        let scanned: Vec<(Vec<milestone::Marker>, String)> = {
            let mut held = match state.lock() {
                Ok(held) => held,
                Err(poisoned) => poisoned.into_inner(),
            };
            texts.iter().map(|text| held.scan(text)).collect()
        };
        if scanned.iter().all(|(markers, _)| markers.is_empty()) {
            return Some(read);
        }
        for marker in scanned.iter().flat_map(|(markers, _)| markers) {
            let summary = marker.summary();
            self.emit(AgentActivityEvent {
                at: crate::notes::now_rfc3339(),
                channel: runtime::StreamChannel::Stdout.as_str(),
                kind: descriptor::ActivityKind::Milestone.as_str(),
                payload: summary.clone(),
                summary,
                payload_truncated: false,
            });
        }
        let rests: Vec<String> = scanned.into_iter().map(|(_, rest)| rest).collect();
        let next = std::cell::Cell::new(0usize);
        let stripped = self.descriptor.activity_filtered(masked, &|_| {
            let at = next.get();
            next.set(at + 1);
            rests.get(at).cloned().unwrap_or_default()
        });
        if stripped.kind == descriptor::ActivityKind::Message
            && rests.iter().all(|rest| rest.trim().is_empty())
        {
            return None;
        }
        Some(stripped)
    }

    pub(super) fn secret_refs(&self) -> Vec<&str> {
        self.secrets.iter().map(String::as_str).collect()
    }

    /// The same masking every observed line goes through, for the two events
    /// the executor writes about its own invocation.
    pub(super) fn mask(&self, text: &str) -> String {
        protocol::mask_secrets(text, &self.secret_refs())
    }
}

impl<'a, S: LogSink + Clone + Send + Sync + 'static> runtime::StreamObserver
    for LaunchObserver<'a, S>
{
    fn line(&self, channel: runtime::StreamChannel, bytes: &[u8], whole: bool) {
        let mut held = match self.carry.lock() {
            Ok(held) => held,
            // A poisoned lock means a previous call panicked mid-observation.
            // The run itself is unaffected and the carry is only ever a tail of
            // text, so it is taken as it stands rather than propagating the
            // panic into the pipe pump and killing the capture.
            Err(poisoned) => poisoned.into_inner(),
        };
        let carry = match channel {
            runtime::StreamChannel::Stdout => &mut held.0,
            runtime::StreamChannel::Stderr => &mut held.1,
        };

        let mut piece = std::mem::take(carry);
        piece.extend_from_slice(bytes);

        // A piece that was cut at the reassembly bound rather than at a line
        // ending may have been cut through a credential. Holding back the last
        // `carry_len` bytes means the two halves are rejoined before anything
        // is masked, so no fragment of a secret is ever emitted (EAC-FR-29).
        // A secret that lies wholly in the piece but reaches into that tail is
        // held back whole, as its tail alone would leave its head unmasked.
        let emit_upto = if whole {
            piece.len()
        } else {
            straddle_free_cut(
                &piece,
                piece.len().saturating_sub(self.carry_len),
                &self.secret_refs(),
            )
        };
        if !whole {
            carry.extend_from_slice(&piece[emit_upto..]);
        }
        drop(held);

        if emit_upto == 0 {
            return;
        }
        let text = String::from_utf8_lossy(&piece[..emit_upto]);
        self.observe(channel, &text);
    }
}

/// EAC-FR-32 / EAC-FR-29: the cut `at` of a piece, moved back to the start of
/// each secret that starts before it and ends after it, so that no secret is
/// emitted in two parts. Each move can bring the cut into another secret, so
/// it repeats until no secret crosses it.
pub(super) fn straddle_free_cut(piece: &[u8], at: usize, secrets: &[&str]) -> usize {
    let mut cut = at.min(piece.len());
    loop {
        let earlier = secrets
            .iter()
            .map(|secret| secret.as_bytes())
            .filter(|secret| secret.len() > 1)
            .filter_map(|secret| {
                // A start at or after the cut is held back already, and a
                // start before `cut + 1 - len` ends at or before the cut.
                let first = (cut + 1).saturating_sub(secret.len());
                (first..cut).find(|&start| piece[start..].starts_with(secret))
            })
            .min();
        match earlier {
            Some(start) if start < cut => cut = start,
            _ => return cut,
        }
    }
}

/// The verbatim event, bounded (EAC-FR-32).
///
/// Cut on a character boundary so a reader is never handed half a character,
/// and said to be cut, because an event silently shortened reads as a complete
/// one that happened to be small.
pub(super) fn bounded_payload(text: &str) -> (String, bool) {
    if text.len() <= protocol::LIMIT_ACTIVITY_EVENT {
        return (text.to_string(), false);
    }
    let end =
        (0..=protocol::LIMIT_ACTIVITY_EVENT).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
    (text[..end].to_string(), true)
}

pub(super) fn merge_session(
    reported: Option<protocol::SessionRef>,
    run_session_id: Option<String>,
) -> Option<protocol::SessionRef> {
    // EAC-FR-21: the identifier is the one the *run* reported at the position
    // its descriptor names, not the one the agent wrote into its envelope. The
    // precedence is the whole point of the rule — an agent does not reliably
    // know the id its CLI assigned, and for a vendor whose identity the
    // executor assigns, the run's value is the one already asserted against
    // what was handed to it. Letting the envelope win would discard a verified
    // identifier in favour of a string a model composed, and hand the caller a
    // reference that resumes nothing.
    //
    // The envelope's own value survives only where the run reported none, which
    // is a vendor with no session to report rather than a disagreement.
    let mut session = reported.unwrap_or_default();
    if let Some(id) = run_session_id {
        session.session_id = Some(id);
    }
    // The envelope's fields were bounds-checked during validation; the run's was
    // not, and it is grafted on here — so the merged value is sanitized rather
    // than either half.
    let session = session.sanitized();
    if session.is_empty() {
        None
    } else {
        Some(session)
    }
}

pub(super) fn directory_problem(error: &crate::fs::FsError) -> DirectoryProblem {
    use crate::fs::FsError;
    match error {
        FsError::NotFound { .. } => DirectoryProblem::Missing,
        FsError::NotADirectory { .. } => DirectoryProblem::NotADirectory,
        _ => DirectoryProblem::Inaccessible,
    }
}
