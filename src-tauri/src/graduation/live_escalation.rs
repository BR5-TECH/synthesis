//! The tool-form escalation of a live turn (`GXD-graduation-execution.md`
//! GXD-FR-NCCQ, GXD-FR-QPXW, GXD-FR-XWPN, GXD-FR-SDJY, GXD-FR-WWDL,
//! GXD-FR-FFJU; `ESU-escalate-to-user-tool.md` ESU-FR-MAWY, ESU-FR-CNON,
//! ESU-FR-HWKC, ESU-FR-BVIG; `RDC-read-decisions-tool.md`).
//!
//! The loop holds its own copy of the run while the turn runs, and a command
//! that answers holds another. So this process holds the escalation of each
//! live turn here, as `live_turn` holds its permissions. Every read and every
//! write of the run takes it from here (`overlay`), so no copy brings back a
//! question that was answered or drops an answer the ledger took.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use tokio::sync::oneshot;

use super::*;
use crate::tools::author_tools::{
    AuthorDesk, DecisionView, DecisionsView, EscalationEnd, EscalationWait, GivenAnswer,
    SteeringView, WaitClock,
};

/// ESU-FR-08: the refusal of a call while a question of the run waits.
pub const ALREADY_ESCALATED: &str = "A question of this run already waits for the author. Do not ask again: wait for its answer, or end your turn as the earlier answer said.";
/// The refusal of a call whose run cannot take a question now.
pub const NOT_ESCALATABLE: &str =
    "The run cannot take a question now. Continue your work, or end your turn with escalation_required.";

/// One live turn's tool-form escalation.
struct Ask {
    /// The dispatch of the turn (`live_turn::next_generation`).
    generation: u64,
    /// The escalation that waits for the author, or `None` once answered.
    open: Option<GraduationEscalation>,
    /// The way an answer reaches the waiting call, while it waits.
    waiting: Option<oneshot::Sender<Vec<GivenAnswer>>>,
    /// GXD-FR-XWPN: the ledger length before the first answer of this turn,
    /// and the entries the answers of this turn added.
    ledger_base: Option<usize>,
    added: Vec<GraduationDecision>,
    /// GXD-FR-SDJY: answers given after the wait ended.
    pending: Vec<GraduationEscalationAnswer>,
}

static ASKS: LazyLock<Mutex<HashMap<String, Ask>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// GXD-FR-SDJY: the answers given after the wait of a turn that returned, by
/// run id, until the loop settles that turn.
static LATE: LazyLock<Mutex<HashMap<String, Vec<GraduationEscalationAnswer>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// GXD-FR-SDJY: hold `answers` for the loop to take. No answers hold nothing.
pub fn keep_late_answers(run_id: &str, answers: Vec<GraduationEscalationAnswer>) {
    if !answers.is_empty() {
        LATE.lock().unwrap_or_else(|e| e.into_inner()).insert(run_id.to_string(), answers);
    }
}

/// GXD-FR-SDJY: take the answers that the author gave after the wait of the
/// turn of `run_id` that returned last. Empty where there are none.
pub fn take_late_answers(run_id: &str) -> Vec<GraduationEscalationAnswer> {
    LATE.lock().unwrap_or_else(|e| e.into_inner()).remove(run_id).unwrap_or_default()
}

fn asks() -> std::sync::MutexGuard<'static, HashMap<String, Ask>> {
    ASKS.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a turn's tool-form escalation left when the turn returned.
#[derive(Debug, Default)]
pub struct TurnEscalation {
    /// GXD-FR-WWDL / GXD-FR-FFJU: the escalation that still waits.
    pub open: Option<GraduationEscalation>,
}

/// GRD-FR-GGNZ, GOB-FR-PFRX: give `run` the escalation, the ledger entries,
/// and the pending answers that this process holds for its live turn. A run
/// with a live escalation waits at its stage.
pub(super) fn overlay(run: &mut GraduationRun) {
    if !run.state.is_agent_work() {
        return;
    }
    let held = asks();
    let Some(ask) = held.get(&run.id) else { return };
    match &ask.open {
        Some(open) => run.escalation = Some(open.clone()),
        None => {
            if run.escalation.as_ref().is_some_and(|e| e.route == GraduationEscalationRoute::Tool) {
                run.escalation = None;
            }
        }
    }
    extend_ledger(run, ask);
    if !ask.pending.is_empty() {
        run.checkpoint.pending_escalation_answers = ask.pending.clone();
    }
    if ask.open.as_ref().is_some_and(|open| open.live_until.is_some()) {
        run.observability.stage_condition = GraduationStageCondition::Waiting;
    }
}

/// GXD-FR-XWPN: give a copy of the run the ledger entries of this turn's
/// answers that it does not hold yet. A copy read between two answers holds
/// the first and gets the second alone.
fn extend_ledger(run: &mut GraduationRun, ask: &Ask) {
    let Some(base) = ask.ledger_base else { return };
    let held = run.checkpoint.decisions.len();
    if (base..base + ask.added.len()).contains(&held) {
        run.checkpoint.decisions.extend(ask.added[held - base..].iter().cloned());
    }
}

/// How an accepted answer set reached the turn (GXD-FR-XWPN, GXD-FR-SDJY).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    /// The waiting call got the answers.
    ToTheWaitingCall,
    /// No call waits: the answers wait for the phase that asked.
    ToThePhaseThatAsked,
}

impl Delivery {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ToTheWaitingCall => "to_the_waiting_call",
            Self::ToThePhaseThatAsked => "to_the_phase_that_asked",
        }
    }
}

/// GXD-FR-WWDL, GXD-FR-SDJY, GXD-FR-FFJU: the turn of the dispatch with
/// `generation` returned. What its escalation left is taken from this process
/// and given to `run`: the ledger entries of its answers at once, and the
/// open escalation and the pending answers for the loop to settle.
pub fn end_turn(run: &mut GraduationRun, generation: u64) -> TurnEscalation {
    let ask = {
        let mut held = asks();
        match held.get(&run.id) {
            Some(ask) if ask.generation == generation => held.remove(&run.id),
            _ => None,
        }
    };
    let Some(ask) = ask else { return TurnEscalation::default() };
    extend_ledger(run, &ask);
    // The answer of the turn is read by the loop, not by an overlay: a run that
    // still holds a tool escalation here is the loop's to settle.
    if run.escalation.as_ref().is_some_and(|e| e.route == GraduationEscalationRoute::Tool) {
        run.escalation = None;
    }
    let open = ask.open.map(|mut open| {
        open.live_until = None;
        open
    });
    keep_late_answers(&run.id, ask.pending);
    TurnEscalation { open }
}

/// GXD-FR-NCCQ: a new dispatch of `run_id` begins. An escalation that an
/// earlier dispatch left in this process, for example after a panic, is let
/// go, so no overlay gives it to the new turn.
pub fn begin_turn(run_id: &str) {
    asks().remove(run_id);
    LATE.lock().unwrap_or_else(|e| e.into_inner()).remove(run_id);
}

/// GXD-FR-EKEU: whether `run` holds an open tool-form escalation of its live
/// turn, which an answer set may answer.
pub fn holds_open(run: &GraduationRun) -> bool {
    run.state.is_agent_work() && asks().get(&run.id).is_some_and(|ask| ask.open.is_some())
}

/// GXD-FR-XWPN / GXD-FR-SDJY: an accepted answer set against the open
/// tool-form escalation of `run`. The ledger takes the entries, and the
/// answers go to the waiting call, or wait for the phase that asked where the
/// wait ended. `None` where the run holds no open tool-form escalation.
pub fn answer(
    run: &mut GraduationRun,
    escalation: &GraduationEscalation,
    answers: &[GraduationEscalationAnswer],
    entries: Vec<GraduationDecision>,
) -> Option<Delivery> {
    let mut held = asks();
    let ask = held.get_mut(&run.id).filter(|ask| ask.open.is_some())?;
    // The run in hand is overlaid, so it holds the entries of earlier answers
    // of this turn already.
    ask.ledger_base.get_or_insert(run.checkpoint.decisions.len().saturating_sub(ask.added.len()));
    ask.added.extend(entries.iter().cloned());
    ask.open = None;
    let given: Vec<GivenAnswer> = escalation
        .questions
        .iter()
        .filter_map(|question| {
            let answer = answers.iter().find(|a| a.position == question.position)?;
            Some(GivenAnswer {
                position: question.position,
                question: question.question.clone(),
                answer: answer.answer.clone(),
                summary: answer.summary.clone(),
                note: answer.note.clone(),
                by: "author",
            })
        })
        .collect();
    let delivered = ask.waiting.take().is_some_and(|sender| sender.send(given).is_ok());
    if !delivered {
        ask.pending = answers.to_vec();
        run.checkpoint.pending_escalation_answers = answers.to_vec();
    }
    run.checkpoint.decisions.extend(entries);
    run.escalation = None;
    drop(held);
    super::live_turn::note_wait_end(&run.id);
    Some(if delivered { Delivery::ToTheWaitingCall } else { Delivery::ToThePhaseThatAsked })
}

/// NAT-FR-BZUF, PFU-FR-CIBH: the refusal where the run record cannot take a
/// note or a follow-up now. It never fails the turn.
pub const RECORD_FAILED: &str = "The application could not record this now. Put it in your answer.";

fn level_word(level: crate::tools::author_tools::NoteLevel) -> &'static str {
    match level {
        crate::tools::author_tools::NoteLevel::Info => "info",
        crate::tools::author_tools::NoteLevel::Warning => "warning",
    }
}

fn kind_word(kind: crate::tools::author_tools::FollowUpKindArg) -> &'static str {
    match kind {
        crate::tools::author_tools::FollowUpKindArg::Task => "task",
        crate::tools::author_tools::FollowUpKindArg::Defect => "defect",
    }
}

/// RNF-FR-TJVW: take one of `limit` places, or `false` where none is left.
fn take_one(count: &std::sync::atomic::AtomicUsize, limit: usize) -> bool {
    use std::sync::atomic::Ordering;
    count.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| (n < limit).then_some(n + 1)).is_ok()
}

/// GXD-FR-NCCQ: the author desk of one dispatch of a run.
pub struct GraduationAuthorDesk<R: tauri::Runtime> {
    pub app: tauri::AppHandle<R>,
    pub run_id: String,
    /// The dispatch of the turn. The desk changes only the live turn of it.
    pub generation: u64,
    /// The turn the answers are delivered into.
    pub origin: GraduationEscalationOrigin,
    /// PSS-FR-JFCB: the question wait read before the dispatch, and
    /// EAC-FR-OPPF: at most the longest wait that the CLI of the turn holds.
    wait: std::sync::Mutex<Duration>,
    pub clock: WaitClock,
    /// RNF-FR-MJFJ: the turn kind and the pass that a note or a follow-up
    /// of this turn records.
    pub turn_kind: &'static str,
    pub pass: u32,
    /// RBU-FR-HWTC: a work turn of a run that can update its branch.
    branch_update: bool,
    /// RNF-FR-TJVW: the notes and the follow-ups this turn recorded.
    notes: std::sync::atomic::AtomicUsize,
    follow_ups: std::sync::atomic::AtomicUsize,
}

impl<R: tauri::Runtime> GraduationAuthorDesk<R> {
    pub fn new(
        app: &tauri::AppHandle<R>,
        run: &GraduationRun,
        generation: u64,
        origin: GraduationEscalationOrigin,
        wait_ms: u64,
    ) -> Arc<Self> {
        Arc::new(Self {
            app: app.clone(),
            run_id: run.id.clone(),
            generation,
            origin,
            wait: std::sync::Mutex::new(Duration::from_millis(wait_ms)),
            clock: WaitClock::default(),
            turn_kind: origin.decision_turn(run.is_merge()),
            pass: run.pass(),
            branch_update: origin == GraduationEscalationOrigin::Work
                && super::branch_update::run_can_update(run),
            notes: Default::default(),
            follow_ups: Default::default(),
        })
    }

    fn persist(&self, op: &str) {
        let _ = runs::save_live_fields(&self.app, &self.run_id, op);
    }

    /// NAT-FR-RIGL, PFU-FR-DLHJ: a refused call, with the level or the kind.
    fn refused_for(&self, tool: &str, reason: &str, kind: &str) {
        logging::log_warn(
            &self.app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation agent tool call refused",
            log_fields! {
                "run_id" => self.run_id.clone(),
                "tool" => tool,
                "reason" => reason,
                "kind" => kind,
            },
        );
    }

    fn log_refusal(&self, reason: &str) {
        // ESU-FR-15: the run id, the origin, and the reason; no question text.
        logging::log_warn(
            &self.app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation refused an escalation",
            log_fields! {
                "run_id" => self.run_id.clone(),
                "origin" => self.origin.as_str(),
                "route" => GraduationEscalationRoute::Tool.as_str(),
                "reason" => reason,
            },
        );
    }
}

/// ESU-FR-HWKC: the wait of `run_id` ended with no answer. Its `live_until`
/// is cleared, and the escalation stays open.
fn wait_ended<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run_id: &str, generation: u64) -> bool {
    let ended = {
        let mut held = asks();
        match held.get_mut(run_id).filter(|ask| ask.generation == generation) {
            Some(ask) if ask.open.is_some() => {
                ask.waiting = None;
                if let Some(open) = ask.open.as_mut() {
                    open.live_until = None;
                }
                true
            }
            _ => false,
        }
    };
    if ended {
        let _ = runs::save_live_fields(app, run_id, "end_question_wait");
    }
    ended
}

fn log_wait_end<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    outcome: &str,
    waited: Duration,
) {
    // ESU-FR-BVIG.
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Ai, Domain::Backend],
        "graduation question wait ended",
        log_fields! {
            "run_id" => run_id,
            "route" => GraduationEscalationRoute::Tool.as_str(),
            "outcome" => outcome,
            "waited_s" => waited.as_secs() as i64,
        },
    );
}

impl<R: tauri::Runtime> AuthorDesk for GraduationAuthorDesk<R> {
    fn question_wait(&self) -> Duration {
        *self.wait.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn limit_question_wait(&self, longest: Duration) {
        let mut wait = self.wait.lock().unwrap_or_else(|e| e.into_inner());
        *wait = (*wait).min(longest);
    }

    fn escalate(
        &self,
        reason: String,
        questions: Vec<GraduationEscalationQuestion>,
    ) -> Result<EscalationWait, String> {
        // ESU-FR-08: one escalation per run, whatever route raised the one
        // that stands.
        let stored = match runs::load_run(&self.app, &self.run_id) {
            Ok(run) => run,
            Err(_) => {
                self.log_refusal("run_unreadable");
                return Err(NOT_ESCALATABLE.to_string());
            }
        };
        if !stored.state.is_agent_work() {
            self.log_refusal("not_escalatable_now");
            return Err(NOT_ESCALATABLE.to_string());
        }
        if stored.escalation.is_some() {
            self.log_refusal("already_escalated");
            return Err(ALREADY_ESCALATED.to_string());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let wait = self.question_wait();
        let live = !wait.is_zero();
        let live_until =
            live.then(|| crate::notes::format_rfc3339_utc(now + wait.as_secs() as i64));
        let counts: Vec<String> = questions.iter().map(|q| q.options.len().to_string()).collect();
        let question_count = questions.len();
        let escalation = GraduationEscalation {
            reason,
            questions,
            origin: self.origin,
            raised_at: crate::notes::format_rfc3339_utc(now),
            // DIB-FR-VRDP: the vendor of the live turn names the agent that
            // asked. The session is set when the turn returns (GXD-FR-WWDL).
            resume: stored.live_turn.as_ref().and_then(|turn| turn.backend.cli_vendor()).map(
                |vendor| GraduationResumeRef {
                    vendor: Some(vendor.to_string()),
                    ..GraduationResumeRef::default()
                },
            ),
            route: GraduationEscalationRoute::Tool,
            live_until,
        };
        let (sender, receiver) = oneshot::channel();
        {
            let mut held = asks();
            match held.get_mut(&self.run_id) {
                Some(ask) if ask.generation == self.generation => {
                    if ask.open.is_some() {
                        drop(held);
                        self.log_refusal("already_escalated");
                        return Err(ALREADY_ESCALATED.to_string());
                    }
                    ask.open = Some(escalation);
                    ask.waiting = live.then_some(sender);
                }
                _ => {
                    let waiting = live.then_some(sender);
                    held.insert(
                        self.run_id.clone(),
                        Ask {
                            generation: self.generation,
                            open: Some(escalation),
                            waiting,
                            ledger_base: None,
                            added: Vec::new(),
                            pending: Vec::new(),
                        },
                    );
                }
            }
        }
        // ESU-FR-15: counts alone, never the text.
        logging::log_info(
            &self.app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation recorded an escalation",
            log_fields! {
                "run_id" => self.run_id.clone(),
                "origin" => self.origin.as_str(),
                "route" => GraduationEscalationRoute::Tool.as_str(),
                "questions" => question_count as i64,
                "options" => counts.join(","),
                "live" => live,
            },
        );
        self.persist("record_tool_escalation");
        let app = self.app.clone();
        let run_id = self.run_id.clone();
        let generation = self.generation;
        Ok(Box::pin(async move {
            let started = std::time::Instant::now();
            if !live {
                log_wait_end(&app, &run_id, "wait_ended", Duration::ZERO);
                return EscalationEnd::WaitEnded;
            }
            let mut receiver = receiver;
            let end = tokio::select! {
                answered = &mut receiver => match answered {
                    Ok(answers) => EscalationEnd::Answered(answers),
                    Err(_) => EscalationEnd::TurnEnded,
                },
                _ = tokio::time::sleep(wait) => {
                    // An answer that came at the moment the wait ended still
                    // reaches the call.
                    if let Ok(answers) = receiver.try_recv() {
                        EscalationEnd::Answered(answers)
                    } else if wait_ended(&app, &run_id, generation) {
                        EscalationEnd::WaitEnded
                    } else if let Ok(answers) = receiver.try_recv() {
                        EscalationEnd::Answered(answers)
                    } else {
                        EscalationEnd::TurnEnded
                    }
                }
            };
            let outcome = match &end {
                EscalationEnd::Answered(_) => "answered",
                EscalationEnd::WaitEnded => "wait_ended",
                EscalationEnd::TurnEnded => "turn_ended",
            };
            log_wait_end(&app, &run_id, outcome, started.elapsed());
            end
        }))
    }

    fn read_decisions(&self) -> Option<DecisionsView> {
        let run = runs::load_run(&self.app, &self.run_id).ok()?;
        let view = decisions_view(&run, self.turn_kind);
        // RDC-FR-PJGB: counts alone.
        logging::log_debug(
            &self.app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation agent read the decisions",
            log_fields! {
                "run_id" => self.run_id.clone(),
                "decisions" => view.decisions.len() as i64,
                "steering" => view.author_steering.len() as i64,
            },
        );
        Some(view)
    }

    fn notify(
        &self,
        level: crate::tools::author_tools::NoteLevel,
        text: String,
    ) -> Result<String, String> {
        use crate::tools::author_tools::{NoteLevel, NOTES_PER_TURN, NOTE_LIMIT_TEXT};
        if !take_one(&self.notes, NOTES_PER_TURN) {
            self.refused_for("notify_author", "turn_limit", level_word(level));
            return Err(NOTE_LIMIT_TEXT.to_string());
        }
        let level = match level {
            NoteLevel::Info => AgentNoteLevel::Info,
            NoteLevel::Warning => AgentNoteLevel::Warning,
        };
        super::run_notes::record_agent_note(
            &self.app,
            &self.run_id,
            level,
            text,
            self.turn_kind,
            self.pass,
        )
        .map(|note| note.id)
        .map_err(|_| {
            // RNF-FR-TJVW: an entry that was not recorded uses no place.
            self.notes.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            RECORD_FAILED.to_string()
        })
    }

    fn propose_follow_up(
        &self,
        follow_up: crate::tools::author_tools::FollowUpArgs,
    ) -> Result<String, String> {
        use crate::tools::author_tools::{
            FollowUpKindArg, FOLLOW_UPS_PER_TURN, FOLLOW_UP_LIMIT_TEXT,
        };
        if !take_one(&self.follow_ups, FOLLOW_UPS_PER_TURN) {
            self.refused_for("propose_follow_up", "turn_limit", kind_word(follow_up.kind));
            return Err(FOLLOW_UP_LIMIT_TEXT.to_string());
        }
        let input = super::run_notes::FollowUpInput {
            kind: match follow_up.kind {
                FollowUpKindArg::Task => FollowUpKind::Task,
                FollowUpKindArg::Defect => FollowUpKind::Defect,
            },
            title: follow_up.title,
            description: follow_up.description,
            reason: follow_up.reason,
        };
        super::run_notes::record_follow_up(
            &self.app,
            &self.run_id,
            input,
            self.turn_kind,
            self.pass,
        )
        .map(|follow_up| follow_up.id)
        .map_err(|_| {
            // RNF-FR-TJVW: an entry that was not recorded uses no place.
            self.follow_ups.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            RECORD_FAILED.to_string()
        })
    }

    fn read_messages(&self) -> Vec<crate::tools::author_tools::AuthorMessage> {
        use crate::implementation_agents::{SteeringInbox, SteeringMode};
        // GXD-FR-IOWL: a desk of an earlier dispatch takes no message.
        if !super::live_turn::is_of(&self.run_id, self.generation) {
            return Vec::new();
        }
        let inbox = super::steering::GraduationSteeringInbox {
            app: self.app.clone(),
            run_id: self.run_id.clone(),
        };
        // RAM-FR-XCUS / RAM-FR-HVHK: the interrupt entries first, then the
        // after-step ones, each delivered as it is read.
        let mut messages = Vec::new();
        while let Some(message) = inbox.take(true) {
            messages.push(crate::tools::author_tools::AuthorMessage {
                id: message.id,
                text: message.text,
                mode: match message.mode {
                    SteeringMode::Interrupt => "interrupt",
                    SteeringMode::AfterStep => "after_step",
                },
                from: message.by.as_str(),
            });
        }
        // RAM-FR-HFPG: the count alone, never a text.
        logging::log_info(
            &self.app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation agent read the author's messages",
            log_fields! {
                "run_id" => self.run_id.clone(),
                "tool" => "read_author_messages",
                "delivered" => messages.len() as i64,
            },
        );
        messages
    }

    fn messages_waiting(&self) -> usize {
        // GXD-FR-IOWL: a desk of an earlier dispatch counts nothing.
        if !super::live_turn::is_of(&self.run_id, self.generation) {
            return 0;
        }
        super::steering::queued_count(&self.run_id)
    }

    fn offers_branch_update(&self) -> bool {
        self.branch_update
    }

    fn request_branch_update(&self) -> Result<String, String> {
        // GXD-FR-IOWL: a desk of an earlier dispatch records nothing.
        if !super::live_turn::is_of(&self.run_id, self.generation) {
            return Err(super::branch_update::NOT_KEPT_REFUSAL.to_string());
        }
        super::branch_update::request(&self.app, &self.run_id)
    }

    fn tools_attached(&self) {
        // RST-FR-PPUU: the CLI turn is steerable from now on.
        if super::live_turn::steer_on_read(&self.run_id, self.generation) {
            let _ = runs::save_live_fields(&self.app, &self.run_id, "steer_on_read");
        }
    }

    fn refused(&self, tool: &str) {
        logging::log_warn(
            &self.app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation agent tool call refused",
            log_fields! { "run_id" => self.run_id.clone(), "tool" => tool },
        );
    }

    fn clock(&self) -> &WaitClock {
        &self.clock
    }
}

/// RDC-FR-EMIU, RDC-FR-GDBT: the ledger in ledger order, and the delivered
/// steering entries in delivery order.
pub fn decisions_view(run: &GraduationRun, turn_kind: &str) -> DecisionsView {
    let decisions = run
        .checkpoint
        .decisions
        .iter()
        .map(|d| DecisionView {
            question: d.question.clone(),
            answer: d.answer.clone(),
            summary: d.summary.clone(),
            note: d.note.clone(),
            turn: d.turn.clone(),
            pass: d.pass,
        })
        .collect();
    let author_steering = steering::delivered_for(run, turn_kind)
        .into_iter()
        .map(|e| SteeringView {
            text: e.text.clone(),
            from: e.by.as_str(),
            turn: e.turn_kind.clone(),
            pass: e.pass,
        })
        .collect();
    DecisionsView { decisions, author_steering }
}

#[cfg(test)]
mod tests;
