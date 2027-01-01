//! The destination of a proposal, and each place that the author can choose
//! (EDN-FR-NTFF to EDN-FR-PHMD).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use super::{folder_name, same_folder, standalone_id, EditDestination};
use crate::comments::{self, Attachment, Comment};
use crate::factory::hld::index::read_index;
use crate::factory::hld::links::{normalized, refs_of};
use crate::factory::hld::parse::{parse_parts, ParsedPart};
use crate::factory::hld::{HldIndex, HldPart, TaskText};
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::model::{FactoryItemKind, ItemStatus};
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::fs::RootFs;
use crate::git::write_guard::{branch_at, commands::is_known_main};
use crate::graduation::GraduationRunState;
use crate::logging::{log_warn, Domain, BUFFER};
use crate::map_plan::{MapPlanProposal, RowState};
use crate::prompt_proposals::{HunkState, PromptChangeProposal};
use crate::streams::WorkStream;
use crate::tasks::{TaskStatus, TaskSummary};
use crate::text_hunks::hunks::ProposalHunk;
use crate::worktree::{content_root_in, offset_in_checkout};

/// EDN-FR-VAFA: one place that the author can choose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DestinationOption {
    pub destination: EditDestination,
    /// The task, the stream, or the folder of the worktree.
    pub name: String,
    /// `None` for a task with no branch yet, and for a detached head.
    pub branch: Option<String>,
    pub is_task: bool,
    /// EDN-FR-BKER: the edit belongs to this task.
    pub fits: bool,
    /// A run works on it.
    pub busy: bool,
    pub is_main: bool,
}

/// EDN-FR-NTFF: which rule gave the destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DestinationReason {
    Chosen,
    ActiveBranch,
    Task,
    Session,
}

/// EDN-FR-VAFA.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditDestinations {
    pub selected: Option<DestinationOption>,
    pub reason: Option<DestinationReason>,
    pub options: Vec<DestinationOption>,
}

/// EDN-FR-BKER: one open task of the project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct OpenTask {
    /// The item of the plan, or [`standalone_id`] of a task that is none.
    pub item_id: String,
    pub name: String,
    /// The task that holds its text.
    pub task_id: Option<String>,
    /// The entries of the link lines of its item.
    pub hld: Vec<String>,
    /// HLI-FR-RIGY: the names of the parts that its item links.
    pub linked: Vec<String>,
    pub stream_id: Option<String>,
    /// Runs of other tasks work on the stream too, so it is no branch of this task.
    pub shares_stream: bool,
}

impl OpenTask {
    /// Whether a `task_start` with `item_id` means this task. A task that went into
    /// the plan keeps the name that it had before.
    fn is_named(&self, item_id: &str) -> bool {
        let standalone = self.task_id.as_deref().map(standalone_id);
        self.item_id == item_id || standalone.as_deref() == Some(item_id)
    }
}

fn is_open(status: ItemStatus) -> bool {
    !matches!(status, ItemStatus::Merged | ItemStatus::Dropped)
}

/// EDN-FR-PHMD: whether an edit on the branch of the stream can still get into the
/// target branch. The application removes a stream whose pull request is merged.
fn takes_work(stream: &WorkStream) -> bool {
    !crate::streams::pull_request_merged(stream)
}

/// Whether the pull request of the stream is merged, so its branch takes no more work.
pub(crate) fn is_merged<R: Runtime>(app: &AppHandle<R>, stream_id: &str) -> bool {
    crate::streams::stream_by_id(app, stream_id).is_some_and(|stream| !takes_work(&stream))
}

/// EDN-FR-BKER: the runs that say on which stream a task is.
#[derive(Default)]
struct TaskRuns {
    /// The stream of the newest run of each task.
    streams: HashMap<String, String>,
    /// The tasks of each stream.
    tasks: HashMap<String, HashSet<String>>,
    /// The tasks that a run holds.
    held: HashSet<String>,
}

fn task_runs<R: Runtime>(app: &AppHandle<R>) -> TaskRuns {
    let mut found = TaskRuns::default();
    let runs = crate::graduation::project_queue(app).map(|queue| queue.runs).unwrap_or_default();
    // The oldest run is first, so the newest one of a task stays.
    for run in runs.into_iter().filter(|run| run.state != GraduationRunState::Discarded) {
        let task = run.input.task_id.clone();
        if task.is_empty() {
            continue;
        }
        if !run.state.is_terminal() {
            found.held.insert(task.clone());
        }
        if !run.stream_id.is_empty() {
            found.tasks.entry(run.stream_id.clone()).or_default().insert(task.clone());
            found.streams.insert(task, run.stream_id);
        }
    }
    found
}

/// EDN-FR-BKER: the open tasks: those of the plan, and then the other tasks of the
/// project. A Factory that cannot be read has none, so the author still chooses from
/// the other places.
fn open_tasks<R: Runtime>(app: &AppHandle<R>) -> Vec<OpenTask> {
    let runs = task_runs(app);
    let lives = |id: &String| crate::streams::stream_by_id(app, id).is_some_and(|s| takes_work(&s));
    let of_runs = |task: &str| runs.streams.get(task).cloned().filter(lives);
    let mut in_plan = HashSet::new();
    let mut tasks = plan_tasks(app, &mut in_plan);
    for task in tasks.iter_mut() {
        // The author can start a task of the plan from its page.
        task.stream_id = task
            .stream_id
            .take()
            .filter(lives)
            .or_else(|| task.task_id.as_deref().and_then(of_runs));
    }
    // A run on no stream works in a worktree of the author, so its start is over.
    tasks.retain(|task| {
        let is_held = task.task_id.as_ref().is_some_and(|id| runs.held.contains(id));
        task.stream_id.is_some() || !is_held
    });
    for summary in standalone_tasks(app).into_iter().filter(|t| !in_plan.contains(&t.id)) {
        let stream_id = of_runs(&summary.id);
        let can_start = is_startable(summary.status) && !runs.held.contains(&summary.id);
        if stream_id.is_some() || can_start {
            tasks.push(OpenTask {
                item_id: standalone_id(&summary.id),
                name: summary.name,
                task_id: Some(summary.id),
                hld: Vec::new(),
                linked: Vec::new(),
                stream_id,
                shares_stream: false,
            });
        }
    }
    for task in tasks.iter_mut() {
        let of_stream = task.stream_id.as_ref().and_then(|id| runs.tasks.get(id));
        task.shares_stream = of_stream.is_some_and(|tasks| tasks.len() > 1);
    }
    tasks
}

/// The open tasks of the plan, with the stream that the Factory made for each. Each
/// task of the plan goes into `known`, also one that is not open.
fn plan_tasks<R: Runtime>(app: &AppHandle<R>, known: &mut HashSet<String>) -> Vec<OpenTask> {
    let Ok(snapshot) = Snapshot::take(app, &LiveEffects) else { return Vec::new() };
    let state = snapshot.state(snapshot.roles(app));
    let name_of = |id: &str| snapshot.plan.item(id).map(|i| i.name.clone());
    let mut open = Vec::new();
    for item in state.items {
        let task_id = match item.task_text {
            Some(TaskText::Task { task_id }) => Some(task_id),
            _ => None,
        };
        known.extend(task_id.clone());
        let is_task = item.kind != FactoryItemKind::Feature && !item.delivered_outside;
        if !is_task || !is_open(item.status) {
            continue;
        }
        let record = snapshot.store.task(&item.item_id);
        open.push(OpenTask {
            name: item.name.or_else(|| name_of(&item.item_id)).unwrap_or(item.item_id.clone()),
            task_id,
            stream_id: record.and_then(|record| record.stream_id.clone()),
            hld: item.hld,
            linked: item.linked,
            item_id: item.item_id,
            shares_stream: false,
        });
    }
    open
}

/// Each task of the project that is not archived.
fn standalone_tasks<R: Runtime>(app: &AppHandle<R>) -> Vec<TaskSummary> {
    let Ok(root) = crate::factory::settings::project_root(app) else { return Vec::new() };
    let tasks = crate::tasks::list_tasks_impl(&root).tasks;
    let is_listed = |t: &TaskSummary| {
        !t.inconsistent && (is_startable(t.status) || t.status == TaskStatus::Graduated)
    };
    tasks.into_iter().filter(is_listed).collect()
}

fn is_startable(status: TaskStatus) -> bool {
    matches!(status, TaskStatus::Active | TaskStatus::Published)
}

/// The name of the open task that `item_id` means.
pub(super) fn task_name<R: Runtime>(app: &AppHandle<R>, item_id: &str) -> Option<String> {
    open_tasks(app).into_iter().find(|t| t.is_named(item_id)).map(|t| t.name)
}

/// The name of the open task whose branch is this stream.
pub(super) fn task_name_of_stream<R: Runtime>(app: &AppHandle<R>, stream: &str) -> Option<String> {
    let is_its = |t: &OpenTask| !t.shares_stream && t.stream_id.as_deref() == Some(stream);
    open_tasks(app).into_iter().find(is_its).map(|t| t.name)
}

/// EDN-FR-TSRK: the branch of a task that has one takes the place of its start.
pub(crate) fn settled<R: Runtime>(
    app: &AppHandle<R>,
    destination: EditDestination,
) -> EditDestination {
    let EditDestination::TaskStart { item_id } = &destination else { return destination };
    let task = open_tasks(app).into_iter().find(|t| t.is_named(item_id));
    match task.and_then(|t| t.stream_id) {
        Some(stream_id) => EditDestination::Stream { stream_id },
        None => destination,
    }
}

/// EDN-FR-XHOI: each id by which a `task_start` can name the task `task_id`.
pub(crate) fn names_of_task<R: Runtime>(app: &AppHandle<R>, task_id: &str) -> Vec<String> {
    let mut names = vec![standalone_id(task_id)];
    let of_plan = plan_tasks(app, &mut HashSet::new());
    let named = of_plan.into_iter().filter(|t| t.task_id.as_deref() == Some(task_id));
    names.extend(named.map(|t| t.item_id));
    names
}

/// EDN-FR-DLXK: whether the item can still start. `None` where the plan cannot be
/// read, so nothing is known of the item.
pub(crate) fn is_item_open<R: Runtime>(app: &AppHandle<R>, item_id: &str) -> Option<bool> {
    if let Some(task_id) = item_id.strip_prefix("task:") {
        // A task that is implemented has no start to wait for.
        let mut tasks = standalone_tasks(app).into_iter();
        return Some(tasks.any(|t| t.id == task_id && is_startable(t.status)));
    }
    let snapshot = Snapshot::take(app, &LiveEffects).ok()?;
    Some(snapshot.view.status(item_id).is_some_and(is_open))
}

/// The content root of each worktree of the repository of `active` that stands on
/// the disk, the active one first. The list of Git worktrees that
/// `crate::worktree` gives has no hidden worktree of the application.
pub(crate) fn content_roots(active: &RootFs) -> Vec<PathBuf> {
    let mut roots = vec![active.path().to_path_buf()];
    let Ok(context) = crate::worktree::context_for(active.path()) else { return roots };
    let offset = offset_in_checkout(active.path());
    for entry in context.worktrees.iter().filter(|w| !w.is_missing && !w.is_active) {
        roots.push(content_root_in(Path::new(&entry.path), &offset));
    }
    roots
}

/// EDN-FR-BKER: the names of the HLD parts that the hunks add or change in the
/// file `path`, which holds `current`, with the parts that hold a changed line. A
/// part that the index holds has its name of the index, as the links of an item do.
/// A part that an edit adds has each name that a link can give it.
pub(super) fn touched_parts(
    index: &HldIndex,
    path: &str,
    current: &str,
    hunks: &[&ProposalHunk],
) -> BTreeSet<String> {
    let files = index.files.iter().filter(|f| f.path == path);
    let held: Vec<&HldPart> = files.flat_map(|f| &f.parts).collect();
    let mut names = BTreeSet::new();
    for hunk in hunks {
        let added = parse_parts(hunk.after_text());
        let before = hunk.before_text();
        let start = current.get(..hunk.anchor.hint_start).unwrap_or(current);
        let first = start.matches('\n').count() + 1;
        // A new part stands at a place, and changes no part around it.
        if !before.is_empty() || added.is_empty() {
            let last = first + before.trim_end().matches('\n').count();
            let changed = held.iter().filter(|p| p.line <= last && first < p.end_line);
            names.extend(changed.map(|p| normalized(&p.key)));
        }
        // A name that the index does not hold is of a part that the edit adds.
        for part in added {
            let new = names_of_added(&held, first, part).into_iter().map(|n| normalized(&n));
            names.extend(new.filter(|name| index.resolve(name).is_none()));
        }
    }
    names
}

/// HLI-FR-QYDF, HLI-FR-DNWK: each name of a part that a hunk adds at the line
/// `at`: its ID, its title, and `<section> > <title>`.
fn names_of_added(held: &[&HldPart], at: usize, part: ParsedPart) -> Vec<String> {
    // The text of a hunk can have no heading, so the section is that of the place.
    let holds_it = |h: &&&HldPart| {
        let above = h.level.is_some_and(|level| part.level.is_none_or(|own| level < own));
        above && h.line <= at && at < h.end_line
    };
    let of_place = || held.iter().rfind(holds_it).map(|h| h.title.clone());
    let full = part.section.clone().or_else(of_place).map(|s| format!("{s} > {}", part.title));
    [part.id, Some(part.title), full].into_iter().flatten().collect()
}

/// EDN-FR-BKER: the tasks that a plan proposal of the same topic made or changed.
fn tasks_of_topic(store: &RootFs, root: &RootFs, record: &PromptChangeProposal) -> HashSet<String> {
    let Some(thread) = comments::read_discussion_by_id(store, root, &record.thread_id) else {
        return HashSet::new();
    };
    let proposals = crate::map_plan::proposals_in(store, &record.thread_id);
    made_in_topic(&thread.comments, &proposals, &record.comment_id)
}

/// The tasks of the accepted rows of `proposals` that a comment of the topic of
/// `comment_id` holds.
pub(super) fn made_in_topic(
    comments: &[Comment],
    proposals: &[MapPlanProposal],
    comment_id: &str,
) -> HashSet<String> {
    let own = comments.iter().find(|c| c.id == comment_id);
    let Some(own) = own.and_then(|c| c.topic_id.as_deref()) else { return HashSet::new() };
    let of_topic: HashSet<&str> = comments
        .iter()
        .filter(|c| c.topic_id.as_deref() == Some(own))
        .flat_map(|c| c.attachments.iter())
        .filter_map(|a| match a {
            Attachment::MapPlanProposal { proposal_id, .. } => Some(proposal_id.as_str()),
            _ => None,
        })
        .collect();
    proposals
        .iter()
        .filter(|p| of_topic.contains(p.id.as_str()))
        .flat_map(|p| p.rows.iter())
        .filter(|row| row.state == RowState::Accepted)
        .filter_map(|row| row.result.as_ref().and_then(|r| r.task_id.clone()))
        .collect()
}

/// EDN-FR-BKER, EDN-FR-HKXF: the item ids of the tasks that fit: those of the
/// topic, or else those that link a part of the edit.
pub(super) fn fitting(
    tasks: &[OpenTask],
    of_topic: &HashSet<String>,
    parts: &BTreeSet<String>,
) -> Vec<String> {
    let ids = |keep: &dyn Fn(&OpenTask) -> bool| -> Vec<String> {
        tasks.iter().filter(|t| keep(t)).map(|t| t.item_id.clone()).collect()
    };
    let topical = ids(&|t| t.task_id.as_ref().is_some_and(|id| of_topic.contains(id)));
    if !topical.is_empty() {
        return topical;
    }
    let touched = |name: &str| parts.contains(&normalized(name));
    // The link lines can name a part that the edit adds, which the index does not
    // hold yet.
    let written = |t: &OpenTask| t.hld.iter().flat_map(|e| refs_of(e)).any(|r| touched(r.text()));
    ids(&|t| t.linked.iter().any(|name| touched(name)) || written(t))
}

/// EDN-FR-NTFF, EDN-FR-HKXF: the default of a proposal with no choice. `session`
/// is the stream that the author chose for the typed edits of the session.
pub(super) fn default_of(
    options: &[DestinationOption],
    session: Option<&str>,
) -> Option<(DestinationOption, DestinationReason)> {
    let active = options.iter().find(|o| o.destination == EditDestination::Active)?;
    if !active.is_main {
        return Some((active.clone(), DestinationReason::ActiveBranch));
    }
    let stream_of = |o: &DestinationOption| match &o.destination {
        EditDestination::Stream { stream_id } => Some(stream_id.clone()),
        _ => None,
    };
    let fits: Vec<&DestinationOption> = options.iter().filter(|o| o.fits).collect();
    if let [only] = fits[..] {
        if stream_of(only).is_some() {
            return Some((only.clone(), DestinationReason::Task));
        }
    }
    let session = session?;
    let found = options.iter().find(|o| stream_of(o).as_deref() == Some(session));
    found.map(|o| (o.clone(), DestinationReason::Session))
}

/// The option of a stream, which is the branch of `task` where there is one.
fn of_stream(stream: &WorkStream, task: Option<&OpenTask>, fits: bool) -> DestinationOption {
    DestinationOption {
        destination: EditDestination::Stream { stream_id: stream.id.clone() },
        name: task.map_or_else(|| stream.name.clone(), |t| t.name.clone()),
        branch: Some(stream.branch.clone()),
        is_task: task.is_some(),
        fits,
        busy: stream.busy_run_id.is_some(),
        is_main: false,
    }
}

/// The option of the worktree at the content root `path`.
fn of_worktree<R: Runtime>(
    app: &AppHandle<R>,
    path: &Path,
    destination: EditDestination,
) -> DestinationOption {
    DestinationOption {
        destination,
        name: folder_name(path),
        branch: branch_at(path),
        is_task: false,
        fits: false,
        busy: false,
        is_main: is_known_main(app, path),
    }
}

/// The HLD index of the project. Settings or a file that do not read leave parts
/// out of it, so fewer tasks fit.
fn hld_index<R: Runtime>(app: &AppHandle<R>, root: &RootFs) -> HldIndex {
    let (index, code) = match crate::factory::settings::read_record(root) {
        Ok(settings) => {
            let (index, unreadable) = read_index(root, &settings);
            (index, (!unreadable.is_empty()).then(|| "hld_file_unreadable".to_string()))
        }
        Err(e) => (HldIndex::default(), Some(e.code)),
    };
    if let Some(code) = code {
        log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "hld parts not read for an edit destination",
            crate::log_fields! { "code" => &code },
        );
    }
    index
}

/// EDN-FR-BKER: the item ids of the tasks that fit the edits of a proposal.
fn fitting_of<R: Runtime>(
    app: &AppHandle<R>,
    root: &RootFs,
    store: &RootFs,
    record: &PromptChangeProposal,
    tasks: &[OpenTask],
) -> Vec<String> {
    let hunks = crate::prompt_proposals::hunks_of(root, store, record);
    let stands =
        |id: &str| record.ledger.iter().any(|r| r.id == id && r.state != HunkState::Withdrawn);
    let standing: Vec<&ProposalHunk> = hunks.iter().filter(|h| stands(&h.id)).collect();
    let current = root.read_text(root.path().join(&record.artifact_id)).unwrap_or_default();
    let index = hld_index(app, root);
    let parts = touched_parts(&index, &record.artifact_id, &current, &standing);
    fitting(tasks, &tasks_of_topic(store, root, record), &parts)
}

/// EDN-FR-VAFA, EDN-FR-PHMD: each place that stands now.
fn options_of<R: Runtime>(
    app: &AppHandle<R>,
    root: &RootFs,
    store: &RootFs,
    record: Option<&PromptChangeProposal>,
) -> Vec<DestinationOption> {
    let tasks = open_tasks(app);
    let fits = record.map(|r| fitting_of(app, root, store, r, &tasks)).unwrap_or_default();
    let all = crate::streams::live_streams(app);
    let mut options: Vec<DestinationOption> = Vec::new();
    let streams: Vec<WorkStream> = all.iter().filter(|s| takes_work(s)).cloned().collect();
    // A stream that has the runs of more than one task is a stream of the author.
    let mut fits_on: HashSet<&str> = HashSet::new();
    let mut of_tasks = crate::factory::orchestrator::task_branches::task_branch_streams(app);
    for task in &tasks {
        let fits = fits.contains(&task.item_id);
        match task.stream_id.as_ref().and_then(|id| streams.iter().find(|s| s.id == *id)) {
            Some(stream) if stream.is_missing => {}
            Some(stream) if task.shares_stream => {
                of_tasks.remove(&stream.id);
                if fits {
                    fits_on.insert(&stream.id);
                }
            }
            Some(stream) => {
                of_tasks.insert(stream.id.clone());
                options.push(of_stream(stream, Some(task), fits));
            }
            None => options.push(DestinationOption {
                destination: EditDestination::TaskStart { item_id: task.item_id.clone() },
                name: task.name.clone(),
                branch: None,
                is_task: true,
                fits,
                busy: false,
                is_main: false,
            }),
        }
    }
    let own = streams.iter().filter(|s| !s.is_missing && !of_tasks.contains(&s.id));
    options.extend(own.map(|s| of_stream(s, None, fits_on.contains(s.id.as_str()))));
    // A stable sort, so the tasks keep the order of the plan.
    options.sort_by_key(|o| (!o.is_task, !o.fits));
    let offset = offset_in_checkout(root.path());
    let copies: Vec<PathBuf> =
        all.iter().map(|s| content_root_in(&s.worktree(), &offset)).collect();
    for path in content_roots(root).into_iter().skip(1) {
        if !copies.iter().any(|copy| same_folder(copy, &path)) {
            let destination = EditDestination::Worktree { path: path.display().to_string() };
            options.push(of_worktree(app, &path, destination));
        }
    }
    options.push(of_worktree(app, root.path(), EditDestination::Active));
    options
}

/// EDN-FR-VAFA: the destination of a proposal and each choice.
pub fn destinations_of<R: Runtime>(
    app: &AppHandle<R>,
    root: &RootFs,
    store: &RootFs,
    record: Option<&PromptChangeProposal>,
) -> EditDestinations {
    let options = options_of(app, root, store, record);
    // EDN-FR-GTGG: a choice holds while its place stands.
    let chosen = record.and_then(|r| r.destination.clone()).map(|d| settled(app, d));
    let chosen = chosen.and_then(|d| options.iter().find(|o| same_place(&o.destination, &d)));
    let found = match chosen {
        Some(option) => Some((option.clone(), DestinationReason::Chosen)),
        None => default_of(&options, crate::edit_redirect::chosen_stream(app).as_deref()),
    };
    let (selected, reason) = found.unzip();
    EditDestinations { selected, reason, options }
}

/// Whether two destinations are one place, however the path is written.
fn same_place(one: &EditDestination, other: &EditDestination) -> bool {
    match (one, other) {
        (EditDestination::Worktree { path: a }, EditDestination::Worktree { path: b }) => {
            same_folder(Path::new(a), Path::new(b))
        }
        _ => one == other,
    }
}
