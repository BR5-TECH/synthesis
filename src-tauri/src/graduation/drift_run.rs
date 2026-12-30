//! A drift run (`GRD-graduation.md` GRD-FR-VVZH, GRD-FR-LFVP, GRD-FR-GVUS,
//! GRD-FR-DWAQ, GRD-FR-PFSB).
//!
//! A drift run does the turns of one check of `crate::factory::drift`. It has no
//! task and no stream, it changes no file, and it makes no commit. It works in
//! the queue `drift`, it starts only when nothing else waits for a slot, and it
//! gives its slot back after a part while something else waits. It holds its queue
//! and its slot only while a turn of it works.

use super::*;

/// GRD-FR-VVZH: the queue of each drift run of the project.
pub const DRIFT_QUEUE_KEY: &str = "drift";

/// Whether a queue key names the queue of the drift runs.
pub fn is_drift_queue_key(key: &str) -> bool {
    key == DRIFT_QUEUE_KEY
}

/// GRU-FR-YREV: how long the title of a drift run is, in characters.
const MAX_NAME: usize = 80;

/// GRD-FR-VVZH: what makes a run a drift run, and what it records.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftData {
    /// The start of the request: the run's title.
    pub name: String,
    pub check_id: String,
    /// DRF-FR-TYFD: the commit of the checkout, pinned at the first dispatch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The part in work, counted from one. Zero before the first part.
    #[serde(default)]
    pub part: u32,
    /// How many parts the check has. Zero before the scope is known.
    #[serde(default)]
    pub parts: u32,
}

/// The title of a drift run: the start of its request, on one line.
fn title_of(request: &str) -> String {
    let line = request.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(MAX_NAME) {
        Some((at, _)) => format!("{}…", line[..at].trim_end()),
        None => line,
    }
}

impl GraduationRun {
    /// GRD-FR-VVZH: whether this run is a drift run.
    pub fn is_drift(&self) -> bool {
        self.drift.is_some()
    }

    /// GRD-FR-KAKU, GRD-FR-VVZH: whether this run is of a kind that has no task
    /// and no stream, and makes no commit.
    pub fn is_taskless(&self) -> bool {
        self.is_pr_summary() || self.is_drift()
    }

    /// GRD-FR-CCHK, GRD-FR-PUFC, GRD-FR-DWAQ: whether this run holds nothing
    /// once it failed.
    pub fn failure_frees(&self) -> bool {
        self.is_taskless() || self.is_merge()
    }

    /// GRD-FR-GVUS, GRD-FR-DWAQ: whether this is a drift run with no turn that works.
    /// It changes nothing, so nothing waits for it while it rests, and it takes a new
    /// slot as a run that never started does.
    pub fn is_drift_at_rest(&self) -> bool {
        self.is_drift() && !self.state.is_agent_work()
    }
}

/// GRD-FR-DWAQ: a drift run that the end of the application or of the project stopped
/// goes on by itself: the author asked for it, and it changes nothing. A run that the
/// author paused waits for Continue.
pub(crate) fn continue_stopped_drift_runs<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    queue: &GraduationQueue,
) {
    for run in queue.runs.iter().filter(|run| drift_goes_on_by_itself(run)) {
        let continued =
            commands::continue_graduation_run(app.clone(), run.id.clone(), Default::default());
        let fields = log_fields! { "run_id" => run.id.clone() };
        let domains = &[Domain::Backend];
        match continued {
            Ok(_) => logging::log_info(
                app,
                &BUFFER,
                domains,
                "graduation continued a drift run after a restart",
                fields,
            ),
            // The author can still press Continue.
            Err(_) => logging::log_warn(
                app,
                &BUFFER,
                domains,
                "graduation could not continue a drift run after a restart",
                fields,
            ),
        }
    }
}

/// See [`continue_stopped_drift_runs`].
pub(super) fn drift_goes_on_by_itself(run: &GraduationRun) -> bool {
    let closed = run
        .interruption
        .as_ref()
        .is_some_and(|stop| stop.reason == GraduationInterruptionReason::ProjectChanged);
    let interrupted = run.state == GraduationRunState::Interrupted;
    run.is_drift() && interrupted && (closed || remote_run::stopped_by_the_application(run))
}

/// GRD-FR-VVZH: a new drift run for one check, not stored yet.
pub(crate) fn new_drift_run<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    check_id: &str,
    request: &str,
) -> Result<GraduationRun, String> {
    let project_key = queue::project_key(app);
    if project_key.is_empty() {
        return Err(ERR_NO_PROJECT_OPEN.to_string());
    }
    // GRD-FR-KAKU: no task and no stream. The captured input stays empty.
    let input = CapturedGraduationInput {
        task_id: String::new(),
        task_name: String::new(),
        prompt: String::new(),
        prompt_checksum: String::new(),
        captured_at: crate::notes::now_rfc3339(),
    };
    let mut run = commands::build_run(
        &project_key,
        String::new(),
        String::new(),
        None,
        input,
        StandingWork::Keep,
        None,
    );
    run.drift = Some(DriftData {
        name: title_of(request),
        check_id: check_id.to_string(),
        commit: None,
        part: 0,
        parts: 0,
    });
    Ok(run)
}

/// GRD-FR-VVZH: store a new drift run at the end of the run order.
pub(crate) fn enqueue_drift_run<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
) -> Result<(), String> {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    // GRS-FR-KDOY: both log streams are created in the write that creates the
    // run.
    crate::graduation::logs::initialize(app, run);
    runs::save_run(app, run)?;
    events::announce_queue(app, run);
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend],
        "graduation enqueued a drift run",
        log_fields! { "run_id" => run.id.clone() },
    );
    Ok(())
}

/// The state of each run of the project, from the index of the run order alone.
pub fn run_states<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> std::collections::BTreeMap<String, GraduationRunState> {
    let (Ok(fs), Ok(base)) = (store::store_fs(app), store::store_base(app)) else {
        return Default::default();
    };
    let index = store::read_queue_index(&fs, &base, &queue::project_key(app));
    index.runs.into_iter().map(|entry| (entry.run_id, entry.state)).collect()
}

/// DRT-FR-QCTB: how many runs of the project start or end before the drift run `run_id`
/// can start (GRD-FR-LFVP). Zero for one that works.
pub fn runs_before_drift<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run_id: &str) -> usize {
    let Some(queue) = queue::project_queue(app) else { return 0 };
    let Some(at) = queue.runs.iter().position(|run| run.id == run_id) else { return 0 };
    if queue.runs[at].state != GraduationRunState::Queued {
        return 0;
    }
    let holders = queue::slot_holders(&queue);
    let state = app.try_project_store::<GraduationState>();
    let in_use = state.map_or(holders.len(), |state| state.slots_in_use(&holders));
    let full = scheduler::concurrency_limit(app).is_full(in_use);
    let before = queue.runs.iter().enumerate().filter(|(place, run)| {
        let waits = run.state == GraduationRunState::Queued;
        match run.is_drift() {
            // One drift run works at a time, and each of them gives way.
            true => *place < at && (waits || run.state.is_agent_work()),
            false => waits || (full && holders.contains(&run.id)),
        }
    });
    before.count()
}

/// GRD-FR-PFSB: remove the checkout of a drift run that has ended. Idempotent. A
/// run that a loop of this process is still inside is left alone.
pub fn reclaim_ended_drift_run<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &GraduationRun) {
    if !run.is_drift() || !run.state.is_terminal() {
        return;
    }
    if app.try_project_store::<GraduationState>().is_some_and(|state| state.is_looping(&run.id)) {
        return;
    }
    if !driver::drift_checkout::stands(app, run) {
        return;
    }
    if let Err(reason) = driver::drift_checkout::release(app, run) {
        logging::log_error(
            app,
            &BUFFER,
            &[Domain::Backend],
            "graduation could not reclaim the checkout of a drift run",
            log_fields! { "run_id" => run.id.clone(), "reason" => reason },
        );
    }
}
