//! A merge run: the graduation run a conflict merge is handed to
//! (`GRD-graduation.md` GRD-FR-MRNQ and the requirements that follow it).
//!
//! A stream merge that Git settles on its own never reaches this module. One it
//! cannot settle becomes a run that carries `merge` data. The run is the merge's
//! only durable record. It reconciles the merge in a worktree of its own, seeded
//! from the merge snapshot, and the result reaches the base branch only after a
//! review has let it through.

use super::*;
use crate::project::OpenProject as _;
use crate::project_scope::ProjectStores;
use crate::streams::{StreamMergeConflict, StreamMergePublication};

/// GRL-FR-CZBT: how many passes one budget window of a merge run grants.
///
/// A constant of the merge run and not a project setting. Continue after the
/// budget is spent moves the window's floor and grants this many passes again.
pub const MERGE_PASS_BUDGET: u32 = 2;

/// How the result of an applied merge was published.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergePublished {
    /// Left unstaged in the base worktree.
    Uncommitted,
    /// One merge commit on the base branch.
    Commit,
    /// GRD-FR-PRBZ: the local commits of a pull run, replayed onto its upstream.
    Rebased,
    /// GRD-FR-YQXE: a restart found the stream on the base branch, so the run
    /// wrote nothing.
    AlreadyMerged,
}

/// GRD-FR-SQXC: one restart of the merge on the tips that stood then.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeRestart {
    /// RFC 3339 UTC.
    pub at: String,
    /// The pass that follows the restart.
    pub pass: u32,
    pub previous_base_tip: String,
    pub previous_stream_tip: String,
    pub base_tip: String,
    pub stream_tip: String,
    /// GRD-FR-BHHZ: the paths that lost the work of the run.
    #[serde(default)]
    pub redo_paths: Vec<String>,
}

/// GRD-FR-AQNW: what an applied merge wrote.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationMergeResult {
    pub published: MergePublished,
    /// The merge commit, where the publication made one, or the new tip of a
    /// rebased branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Project-relative paths the result changes against the base tip.
    #[serde(default)]
    pub merged_paths: Vec<String>,
}

/// GRD-FR-PLSB: the kind of ref a pull run brings into the local branch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PullSource {
    /// The branch's own upstream (`GTC-git.md` GTC-FR-EGIP).
    #[default]
    Upstream,
    /// The remote-tracking ref of the default branch (GTC-FR-JVJT).
    DefaultBranch,
}

/// GRD-FR-PLSB: what makes a merge run a pull run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullMergeSubject {
    /// The local branch, which is the run's base branch.
    pub branch: String,
    /// The source ref's short name, which is the run's stream branch: the
    /// upstream, or the remote-tracking ref of the default branch.
    pub upstream: String,
    /// GRD-FR-PLSB: which ref the run brings in. A stored subject without it
    /// reads as `upstream`.
    #[serde(default)]
    pub source: PullSource,
    /// The absolute path of the worktree that holds the local branch.
    pub worktree_path: String,
    pub strategy: crate::git::PullStrategy,
}

/// GRD-FR-KZPT: what a merge run pins and carries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationMergeData {
    /// `Merge <stream name>`: the run's title. Never a draft name.
    pub name: String,
    pub stream_branch: String,
    pub base_branch: String,
    /// The pinned full object id of the base branch.
    pub base_tip: String,
    /// The pinned full object id of the stream branch.
    pub stream_tip: String,
    /// The revision both branches last shared.
    pub merge_base: String,
    /// The merge snapshot commit.
    pub snapshot_commit: String,
    pub publication: StreamMergePublication,
    /// Every path the Git merge changes against the base tip.
    #[serde(default)]
    pub changed_paths: Vec<String>,
    /// The paths Git could not merge.
    #[serde(default)]
    pub unresolved_paths: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<StreamMergeConflict>,
    /// GRD-FR-SQXC: the restarts of the merge, oldest first.
    #[serde(default)]
    pub restarts: Vec<MergeRestart>,
    /// GRD-FR-PZPW: the commit of a carried tree that the merge worktree does
    /// not hold yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carried_commit: Option<String>,
    /// Written when the merge is applied (GRD-FR-AQNW).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<GraduationMergeResult>,
    /// GRD-FR-PLSB: present on a pull run alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull: Option<PullMergeSubject>,
    /// OFP-FR-AQDH: OpenSpec mode was active when the merge run was created,
    /// so the specs gate of GRL-FR-ZDNL runs before each merge review. A
    /// record written before this field existed reads as false.
    #[serde(default)]
    pub openspec_gate: bool,
}

/// What the stream merge handoff gives this module.
#[derive(Clone, Debug)]
pub struct MergeRunRequest {
    pub run_id: String,
    pub project_key: String,
    pub stream_id: String,
    pub stream_name: String,
    pub stream_branch: String,
    pub base_branch: String,
    pub base_tip: String,
    pub stream_tip: String,
    pub merge_base: String,
    pub snapshot_commit: String,
    pub publication: StreamMergePublication,
    pub changed_paths: Vec<String>,
    pub unresolved_paths: Vec<String>,
    pub conflicts: Vec<StreamMergeConflict>,
    /// GRD-FR-PLSB: the subject of a pull run, with the worktree's name.
    pub pull: Option<(PullMergeSubject, String)>,
}

/// GRD-FR-VCTH: the title of a merge run.
pub fn merge_title(stream_name: &str) -> String {
    format!("Merge {stream_name}")
}

/// GRD-FR-VCTH: the title of a pull run from the upstream.
pub fn pull_title(upstream: &str, branch: &str) -> String {
    format!("Pull {upstream} into {branch}")
}

/// GRD-FR-VCTH: the title of a pull run from the default branch, where
/// `default_ref` is its remote-tracking ref, for example `origin/main`.
pub fn update_title(default_ref: &str, branch: &str) -> String {
    let default_branch = default_ref.split_once('/').map_or(default_ref, |(_, name)| name);
    format!("Update {branch} from {default_branch}")
}

/// GRD-FR-VCTH: the title of the pull run `subject` describes.
pub fn pull_subject_title(subject: &PullMergeSubject) -> String {
    match subject.source {
        PullSource::Upstream => pull_title(&subject.upstream, &subject.branch),
        PullSource::DefaultBranch => update_title(&subject.upstream, &subject.branch),
    }
}

/// GRD-FR-MRNQ: enqueue a merge run, durably, and tell every reader.
///
/// The run enters `queued` like every run. It is not dispatched here: the caller
/// offers the queue a dispatch once it has released the repository update guard,
/// because a claim of the stream is refused while that guard is held.
pub fn enqueue_merge_run<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    request: MergeRunRequest,
) -> Result<GraduationRun, String> {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    if request.project_key.is_empty() {
        return Err(ERR_NO_PROJECT_OPEN.to_string());
    }

    let (title, prompt) = match &request.pull {
        Some((subject, _)) => (
            pull_subject_title(subject),
            format!(
                "Reconcile the pull of the {} {} into the local branch {} by {}.",
                match subject.source {
                    PullSource::Upstream => "upstream",
                    PullSource::DefaultBranch => "default branch",
                },
                subject.upstream,
                subject.branch,
                subject.strategy.as_str()
            ),
        ),
        None => (
            merge_title(&request.stream_name),
            format!(
                "Reconcile the merge of the work stream \"{}\" (branch {}) into the branch {}.",
                request.stream_name, request.stream_branch, request.base_branch
            ),
        ),
    };
    // GRD-FR-PQKY: a pull run works for the worktree that holds its branch.
    let direct_target = request.pull.as_ref().map(|(subject, worktree_name)| DirectTarget {
        worktree_path: subject.worktree_path.clone(),
        worktree_name: worktree_name.clone(),
        branch: subject.branch.clone(),
    });
    let input = CapturedGraduationInput {
        draft_id: String::new(),
        draft_name: String::new(),
        prompt_checksum: crate::fs::sha256_bytes(prompt.as_bytes()),
        prompt,
        captured_at: crate::notes::now_rfc3339(),
    };
    let mut run = commands::build_run(
        &request.project_key,
        request.stream_id.clone(),
        request.stream_name.clone(),
        direct_target,
        input,
        StandingWork::Keep,
        None,
    );
    run.id = request.run_id.clone();
    run.merge = Some(GraduationMergeData {
        name: title,
        stream_branch: request.stream_branch,
        base_branch: request.base_branch,
        base_tip: request.base_tip,
        stream_tip: request.stream_tip,
        merge_base: request.merge_base,
        snapshot_commit: request.snapshot_commit,
        publication: request.publication,
        changed_paths: request.changed_paths,
        unresolved_paths: request.unresolved_paths,
        conflicts: request.conflicts,
        restarts: Vec::new(),
        carried_commit: None,
        result: None,
        pull: request.pull.map(|(subject, _)| subject),
        // OFP-FR-AQDH: the mode at the creation of the run, read once.
        openspec_gate: crate::openspec::OpenSpec::mode_active(
            app.open_project_state().and_then(|state| state.require_root().ok()).as_ref(),
        ),
    });
    // GRS-FR-KDOY: both log streams are created in the write that creates the
    // run, so a run that has emitted nothing still has two readable ones.
    crate::graduation::logs::initialize(app, &mut run);
    runs::save_run(app, &mut run)?;
    events::announce_queue(app, &run);
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend],
        "graduation enqueued a merge run",
        log_fields! {
            "run_id" => run.id.clone(),
            "stream_id" => run.stream_id.clone(),
            "unresolved" => run.merge.as_ref().map(|m| m.unresolved_paths.len()).unwrap_or(0) as i64,
        },
    );
    Ok(run)
}

impl GraduationRun {
    /// GRD-FR-MRNQ: whether this run is a merge run.
    pub fn is_merge(&self) -> bool {
        self.merge.is_some()
    }

    /// GRD-FR-PLSB: whether this run is a pull run.
    pub fn is_pull(&self) -> bool {
        self.merge.as_ref().is_some_and(|merge| merge.pull.is_some())
    }
}

/// WKS-FR-BKBW: file away the `failed` merge runs of a stream whose merge landed
/// after them, so the stream's row names no failure that is settled. The
/// caller holds no store hold: each write takes it.
pub fn archive_failed_merges<R: tauri::Runtime>(app: &tauri::AppHandle<R>, stream_id: &str) {
    let Some(queue) = project_queue(app) else {
        return;
    };
    let failed = queue.runs.iter().filter(|run| {
        run.stream_id == stream_id
            && run.is_merge()
            && !run.is_pull()
            && run.state == GraduationRunState::Failed
            && !run.archived
    });
    for run in failed {
        let (level, outcome) = match commands::set_archived(app, &run.id, true) {
            Ok(_) => (crate::logging::LogLevel::Info, "archived".to_string()),
            Err(reason) => (crate::logging::LogLevel::Warn, reason),
        };
        logging::log(
            app,
            &BUFFER,
            level,
            &[Domain::Backend],
            "graduation filed away a failed merge run whose stream merged later",
            log_fields! { "run_id" => run.id.clone(), "outcome" => outcome },
        );
    }
}

/// What one boundary record of a merge run says (GLG-FR-QNLC, GLG-FR-WYSP).
pub(crate) struct MergeBoundary<'a> {
    pub level: crate::logging::LogLevel,
    pub domains: &'a [Domain],
    pub message: &'a str,
    /// Which boundary: `dispatch`, `tip_check`, `restart`, `apply` or
    /// `cleanup`.
    pub boundary: &'a str,
    /// What the boundary found, in the words of GLG-FR-QNLC.
    pub outcome: &'a str,
    /// The pass the boundary lies in, where it lies inside one.
    pub pass: Option<u32>,
    /// How many paths the boundary concerns, where it concerns any.
    pub paths: Option<usize>,
    /// Anything else the boundary can say without file content.
    pub extra: crate::logging::Fields,
}

/// GLG-FR-QNLC, GLG-FR-WYSP, GRB-FR-OHWT: one record at one boundary of a merge
/// run, correlated by the run id.
///
/// It carries the run, the stream, the outcome, the pass where the boundary lies
/// inside one, a count of paths, and the object ids of the two pinned tips. It
/// carries no file content, no marker text, no finding text and no prompt.
pub(crate) fn log_merge_boundary<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    record: MergeBoundary<'_>,
) {
    let mut fields = log_fields! {
        "run_id" => run.id.clone(),
        "stream_id" => run.stream_id.clone(),
        "boundary" => record.boundary,
        "outcome" => record.outcome,
    };
    if let Some(data) = run.merge.as_ref() {
        fields.insert("base_tip".to_string(), serde_json::json!(data.base_tip));
        fields.insert("stream_tip".to_string(), serde_json::json!(data.stream_tip));
    }
    if let Some(pass) = record.pass {
        fields.insert("pass".to_string(), serde_json::json!(pass));
    }
    if let Some(paths) = record.paths {
        fields.insert("paths".to_string(), serde_json::json!(paths as u64));
    }
    fields.extend(record.extra);
    crate::logging::log(app, &BUFFER, record.level, record.domains, record.message, fields);
}

/// GRD-FR-PFMD / GRD-FR-KZPT: remove everything an **ended** merge run owns.
///
/// Idempotent. A run a loop of this process is still inside is left alone,
/// whether or not the loop still holds the run's claim: its own thread removes
/// what the run owns when the turn that stands in it has returned, so a discard
/// never pulls a worktree from under a turn that is still stopping.
pub fn reclaim_ended_merge_run<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &GraduationRun) {
    if run.merge.is_none() || !run.state.is_terminal() {
        return;
    }
    if app.try_project_store::<GraduationState>().is_some_and(|state| state.is_looping(&run.id)) {
        return;
    }
    // GLG-FR-QNLC: one record for one cleanup. A run that has nothing left
    // standing is reclaimed again at every later read, and says nothing.
    if !driver::merge_workspace::stands(app, run) {
        return;
    }
    let (level, outcome, message, extra) = match driver::merge_workspace::release(app, run) {
        Ok(()) => (
            crate::logging::LogLevel::Info,
            "reclaimed",
            "graduation reclaimed what a merge run owned",
            crate::logging::Fields::new(),
        ),
        Err(reason) => (
            crate::logging::LogLevel::Error,
            "reclaim_failed",
            "graduation could not reclaim what a merge run owned",
            log_fields! { "reason" => reason },
        ),
    };
    log_merge_boundary(
        app,
        run,
        MergeBoundary {
            level,
            domains: &[Domain::Backend],
            message,
            boundary: "cleanup",
            outcome,
            pass: None,
            paths: None,
            extra,
        },
    );
}
