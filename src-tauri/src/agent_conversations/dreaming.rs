//! Dreaming (`DRM-dreaming.md`): the default agent goes over its own memory while
//! nobody talks to it. This file says when a dream runs and when it stops.
//! `material` finds what the agent did not go over yet, `evidence` checks what a
//! change rests on, and `cycle` makes the calls.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::*;
use crate::agent_memory::model::{Dream, DreamPlan, MemoryError};
use crate::agent_memory::AgentMemory;
use crate::project_scope::ProjectStores;

mod cycle;
pub(super) mod evidence;
mod material;

#[cfg(test)]
pub(crate) use cycle::DREAM_PROMPT_TEMPLATE;

/// DRM-FR-TXCE.
const QUIET: Duration = Duration::from_secs(10 * 60);
const QUIET_AFTER_START: Duration = Duration::from_secs(2 * 60);
/// DRM-FR-WKEQ, in hours.
pub(crate) const NEXT_HOURS: std::ops::RangeInclusive<u32> = 1..=168;
const DEFAULT_NEXT_HOURS: u32 = 12;
/// DRM-FR-UEQG.
const LONGEST_PAUSE_AFTER_FAILURES: u32 = 24;
/// DRM-FR-BNAN.
const DAY_TOKENS: u64 = 300_000;
/// The time between two looks, and between two looks where nothing was new.
const TICK: Duration = Duration::from_secs(60);
const REST_AFTER_NOTHING: Duration = Duration::from_secs(10 * 60);
/// DRM-FR-YAPJ.
const REST_AFTER_LOSS: Duration = Duration::from_secs(24 * 60 * 60);

/// DRM-FR-TBZW to DRM-FR-HJKT: what a project knows of its turns and of its dream.
pub(super) struct DreamWatch(Mutex<Watch>);

struct Watch {
    /// The start of the project in this process.
    opened: Instant,
    /// The last start or end of a turn.
    last_turn: Option<Instant>,
    /// The last look that found nothing.
    nothing_at: Option<Instant>,
    /// DRM-FR-YAPJ: the end of a dream whose record could not be kept.
    lost_at: Option<Instant>,
    /// How many times something moved that a dream must not run beside.
    moves: u64,
    /// Set to stop the dream that runs.
    stop: Option<Arc<AtomicBool>>,
}

impl Default for DreamWatch {
    fn default() -> Self {
        DreamWatch(Mutex::new(Watch {
            opened: Instant::now(),
            last_turn: None,
            nothing_at: None,
            lost_at: None,
            moves: 0,
            stop: None,
        }))
    }
}

impl DreamWatch {
    fn held(&self) -> MutexGuard<'_, Watch> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A turn started or ended.
    pub(super) fn turn_moved(&self) {
        let mut watch = self.held();
        watch.moves += 1;
        watch.last_turn = Some(Instant::now());
        watch.nothing_at = None;
    }

    /// DRM-FR-HJKT. A dream that is about to start does not start.
    pub(super) fn stop(&self) {
        let mut watch = self.held();
        watch.moves += 1;
        if let Some(stop) = &watch.stop {
            stop.store(true, Ordering::SeqCst);
        }
    }

    pub(super) fn moves(&self) -> u64 {
        self.held().moves
    }

    /// DRM-FR-TBZW, DRM-FR-TXCE: whether a look is due at `now`.
    fn may_look(&self, now: Instant) -> bool {
        let watch = self.held();
        let quiet = match watch.last_turn {
            Some(at) => now.saturating_duration_since(at) >= QUIET,
            None => now.saturating_duration_since(watch.opened) >= QUIET_AFTER_START,
        };
        let rests = watch
            .nothing_at
            .is_some_and(|at| now.saturating_duration_since(at) < REST_AFTER_NOTHING);
        let lost =
            watch.lost_at.is_some_and(|at| now.saturating_duration_since(at) < REST_AFTER_LOSS);
        quiet && !rests && !lost && watch.stop.is_none()
    }

    /// DRM-FR-YAPJ: no store knows what this dream cost and when the next one is due.
    fn end_was_lost(&self) {
        self.held().lost_at = Some(Instant::now());
    }

    fn found_nothing(&self) {
        self.held().nothing_at = Some(Instant::now());
    }

    /// The flag that stops the dream, or `None` where a dream runs already, or where
    /// something moved after `seen`: the material of the dream is then old.
    pub(super) fn begin(&self, seen: u64) -> Option<Arc<AtomicBool>> {
        let mut watch = self.held();
        if watch.stop.is_some() || watch.moves != seen {
            return None;
        }
        Some(Arc::clone(watch.stop.insert(Arc::default())))
    }

    pub(super) fn over(&self) {
        self.held().stop = None;
    }
}

/// DRM-FR-HJKT: stop the dream of the project, where one runs. A change of the memory
/// by the author does this too: the dream still holds what was erased.
pub(crate) fn stop_dream<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(turns) = app.try_project_store::<TurnRegistry>() {
        turns.dreams.stop();
    }
}

/// DRM-FR-WKEQ, DRM-FR-UEQG: the instant `hours` after now.
fn in_hours(hours: u32) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    crate::notes::format_rfc3339_utc(now + i64::from(hours) * 60 * 60)
}

/// DRM-FR-UEQG: the plan after a dream that failed.
fn after_failure(plan: &DreamPlan) -> DreamPlan {
    let failures = plan.failures.saturating_add(1);
    let hours = 1u32.checked_shl(plan.failures).unwrap_or(LONGEST_PAUSE_AFTER_FAILURES);
    let hours = hours.min(LONGEST_PAUSE_AFTER_FAILURES);
    DreamPlan { next_at: Some(in_hours(hours)), failures, ..plan.clone() }
}

fn warn<R: tauri::Runtime>(app: &tauri::AppHandle<R>, message: &'static str, error: &MemoryError) {
    logging::log_warn(
        app,
        app.project_store::<TurnRegistry>().buffer(),
        &[Domain::Ai],
        message,
        log_fields! { "code" => error.code(), "reason" => error.reason() },
    );
}

/// What starts a dream.
#[derive(Clone, Copy)]
enum Start {
    /// DRM-FR-YWPE: the look of the timer at this instant.
    Timer(Instant),
    /// DRM-FR-SUQD: a test asked for it, so it waits for nothing.
    Asked,
}

/// DRM-FR-JPQZ: why no dream starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoDream {
    MemoryOff,
    Busy,
    /// The time of the next dream did not come.
    TooEarly,
    DayLimit,
    NothingNew,
    /// The reason is in the log.
    Unreadable,
}

impl NoDream {
    pub(crate) fn code(self) -> &'static str {
        match self {
            NoDream::MemoryOff => "memory_off",
            NoDream::Busy => "busy",
            NoDream::TooEarly => "too_early",
            NoDream::DayLimit => "day_limit",
            NoDream::NothingNew => "nothing_new",
            NoDream::Unreadable => "memory_unavailable",
        }
    }
}

/// DRM-FR-LRRR: one tool call of a dream that started or ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DreamCall {
    pub id: String,
    pub tool: String,
    pub key_input: Option<String>,
    pub state: ToolCallState,
}

/// Who follows a dream.
pub type DreamObserver = Box<dyn Fn(DreamCall) + Send + Sync>;

/// A dream that can start.
struct Ready<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    roots: OwnedRoots,
    memory: AgentMemory,
    due: Due,
    stop: Arc<AtomicBool>,
}

fn ready<R: tauri::Runtime>(app: &tauri::AppHandle<R>, start: Start) -> Result<Ready<R>, NoDream> {
    let turns = app.try_project_store::<TurnRegistry>().ok_or(NoDream::Unreadable)?;
    // Before each check, so nothing moves between a check and the start unseen.
    let seen = turns.dreams.moves();
    if !crate::agent_memory::dreams_are_on(app) {
        return Err(NoDream::MemoryOff);
    }
    if crate::project_move::moves_now(app) || turns.any_runs() {
        return Err(NoDream::Busy);
    }
    if matches!(start, Start::Timer(now) if !turns.dreams.may_look(now)) {
        return Err(NoDream::TooEarly);
    }
    let roots = crate::conversation::notices::roots_of(app).ok_or(NoDream::Unreadable)?;
    let owner = crate::agent_memory::default_identity(app).map_err(|_| NoDream::Unreadable)?;
    let proof = Arc::new(evidence::ProjectEvidence { app: app.clone(), roots: roots.clone() });
    let memory = crate::agent_memory::memory_for_dream(app, &owner, &roots, proof);
    let due = due(app, &roots, &memory, start).unwrap_or_else(|error| {
        warn(app, "the material of a dream could not be read", &error);
        Err(NoDream::Unreadable)
    });
    let due = due.inspect_err(|_| {
        if matches!(start, Start::Timer(_)) {
            turns.dreams.found_nothing();
        }
    })?;
    let stop = turns.dreams.begin(seen).ok_or(NoDream::Busy)?;
    Ok(Ready { app: app.clone(), roots, memory, due, stop })
}

impl<R: tauri::Runtime> Ready<R> {
    /// The dream, on the calling thread. `None` where it panicked.
    fn run(self, observer: Option<&DreamObserver>) -> Option<Dream> {
        let Ready { app, roots, memory, due, stop } = self;
        let started_at = now_rfc3339();
        let plan = due.plan.clone();
        // A panic must not leave a dream that never ends.
        let run = std::panic::AssertUnwindSafe(|| {
            cycle::dream(&app, &roots, &memory, due, &stop, observer)
        });
        let ended = std::panic::catch_unwind(run);
        let turns = app.project_store::<TurnRegistry>();
        turns.dreams.over();
        if ended.is_err() {
            turns.dreams.found_nothing();
            cycle::keep_panicked(&app, &memory, &plan, started_at);
            logging::log_error(
                &app,
                turns.buffer(),
                &[Domain::Ai, Domain::Backend],
                "dream panicked",
                log_fields! {},
            );
        }
        ended.ok()
    }
}

/// DRM-FR-YWPE: start the next dream of the project, where one is due. Answers the
/// thread that runs it.
pub(crate) fn look<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    now: Instant,
) -> Option<std::thread::JoinHandle<()>> {
    let ready = ready(app, Start::Timer(now)).ok()?;
    Some(crate::project_scope::context::thread_spawn(move || {
        ready.run(None);
    }))
}

/// DRM-FR-SUQD, DRM-FR-LRRR: a dream at once, on the calling thread. `None` where it
/// panicked.
pub(crate) fn dream_now<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    observer: &DreamObserver,
) -> Result<Option<Dream>, NoDream> {
    let ready = ready(app, Start::Asked).inspect_err(|refused| {
        logging::log_info(
            app,
            &logging::BUFFER,
            &[Domain::Ai],
            "a dream that was asked for did not start",
            log_fields! { "code" => refused.code() },
        );
    })?;
    Ok(ready.run(Some(observer)))
}

/// What the next dream works with.
struct Due {
    plan: DreamPlan,
    material: material::Material,
    /// DRM-FR-BNAN: what is left of the tokens of the day.
    tokens: u64,
}

fn due<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: &OwnedRoots,
    memory: &AgentMemory,
    start: Start,
) -> Result<Result<Due, NoDream>, MemoryError> {
    let plan = memory.dream_plan()?;
    let waits = plan.next_at.as_ref().is_some_and(|at| *at > now_rfc3339());
    let quiet_hours = match start {
        Start::Timer(_) if waits => return Ok(Err(NoDream::TooEarly)),
        Start::Timer(_) => material::QUIET_HOURS,
        Start::Asked => 0,
    };
    let tokens = DAY_TOKENS.saturating_sub(memory.dreamed_today()?);
    if tokens < cycle::LAST_CALL_TOKENS {
        return Ok(Err(NoDream::DayLimit));
    }
    let material = material::unread(app, roots, memory, quiet_hours)?;
    if material.is_empty() && plan.agenda.trim().is_empty() {
        return Ok(Err(NoDream::NothingNew));
    }
    Ok(Ok(Due { plan, material, tokens }))
}

/// DRM-FR-YWPE: start the timer of the looks. Called once at application setup.
pub fn start_dream_timer<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let app = app.clone();
    crate::project_scope::context::spawn(async move {
        let mut ticker = tokio::time::interval(TICK);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            let app = app.clone();
            // The look reads files, so it does not stand on the timer.
            let _ = tauri::async_runtime::spawn_blocking(move || {
                crate::project_scope::for_each_project(&app, || {
                    drop(look(&app, Instant::now()));
                });
            })
            .await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // DRM-FR-TBZW, DRM-FR-TXCE, DRM-FR-HJKT.
    #[test]
    fn a_dream_waits_for_a_quiet_project_and_runs_alone() {
        let watch = DreamWatch::default();
        let after = |minutes: u64| Instant::now() + Duration::from_secs(minutes * 60);
        assert!(!watch.may_look(after(1)) && watch.may_look(after(3)), "after a start");
        watch.turn_moved();
        assert!(!watch.may_look(after(9)) && watch.may_look(after(11)), "after a turn");
        watch.found_nothing();
        assert!(!watch.may_look(after(9)) && watch.may_look(after(11)), "nothing was new");
        watch.end_was_lost();
        watch.turn_moved();
        assert!(!watch.may_look(after(23 * 60)) && watch.may_look(after(24 * 60 + 1)), "lost");
        watch.held().lost_at = None;
        let stop = watch.begin(watch.moves()).expect("the first dream");
        assert!(watch.begin(watch.moves()).is_none(), "one at a time");
        assert!(!watch.may_look(after(11)), "one at a time");
        watch.stop();
        assert!(stop.load(Ordering::SeqCst));
        watch.over();
        for moved in [DreamWatch::turn_moved, DreamWatch::stop] {
            let seen = watch.moves();
            moved(&watch);
            assert!(watch.begin(seen).is_none(), "it moved while the material was read");
        }
        assert!(watch.begin(watch.moves()).is_some_and(|stop| !stop.load(Ordering::SeqCst)));
    }

    // DRM-FR-UEQG.
    #[test]
    fn the_pause_after_failures_doubles_up_to_a_day() {
        let mut plan = DreamPlan { agenda: "Look at R-1.".into(), ..DreamPlan::default() };
        let mut hours = Vec::new();
        for _ in 0..40 {
            let before = in_hours(0);
            plan = after_failure(&plan);
            let ms = |at: &str| crate::statistics::time::parse_instant_ms(at).unwrap();
            let pause = ms(plan.next_at.as_deref().unwrap()) - ms(&before);
            hours.push((pause + 60_000) / 3_600_000);
        }
        assert_eq!(hours[..7], [1, 2, 4, 8, 16, 24, 24]);
        assert_eq!((hours[39], plan.failures, plan.agenda.as_str()), (24, 40, "Look at R-1."));
    }
}
