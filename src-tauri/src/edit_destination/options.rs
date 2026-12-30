//! The destination of a proposal, and each place that the author can choose
//! (EDN-FR-NTFF to EDN-FR-PHMD).

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use super::{folder_name, same_folder, EditDestination};
use crate::comments::{self, Attachment, Comment};
use crate::factory::hld::parse::parse_features;
use crate::factory::hld::TaskText;
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::model::{FactoryItemKind, ItemStatus};
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::fs::RootFs;
use crate::git::write_guard::{branch_at, commands::is_known_main};
use crate::map_plan::{MapPlanProposal, RowState};
use crate::prompt_proposals::{HunkState, PromptChangeProposal};
use crate::streams::WorkStream;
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
    pub item_id: String,
    pub name: String,
    /// The task that holds its text.
    pub task_id: Option<String>,
    pub hld: Vec<String>,
    pub stream_id: Option<String>,
}

fn is_open(status: ItemStatus) -> bool {
    !matches!(status, ItemStatus::Merged | ItemStatus::Dropped)
}

/// EDN-FR-BKER: the open tasks. A Factory that cannot be read has none, so the
/// author still chooses from the other places.
fn open_tasks<R: Runtime>(app: &AppHandle<R>) -> Vec<OpenTask> {
    let Ok(snapshot) = Snapshot::take(app, &LiveEffects) else { return Vec::new() };
    let state = snapshot.state(snapshot.roles(app));
    let name_of = |id: &str| snapshot.plan.item(id).map(|i| i.name.clone());
    let stream_of = |id: &str| {
        let stream = snapshot.store.task(id).and_then(|record| record.stream_id.clone());
        stream.filter(|id| crate::streams::stream_by_id(app, id).is_some())
    };
    let tasks = state.items.into_iter().filter(|item| {
        item.kind != FactoryItemKind::Feature && is_open(item.status) && !item.delivered_outside
    });
    tasks
        .map(|item| OpenTask {
            name: item.name.or_else(|| name_of(&item.item_id)).unwrap_or(item.item_id.clone()),
            task_id: match item.task_text {
                Some(TaskText::Task { task_id }) => Some(task_id),
                _ => None,
            },
            stream_id: stream_of(&item.item_id),
            hld: item.hld,
            item_id: item.item_id,
        })
        .collect()
}

/// The name of the open task `item_id`.
pub(super) fn task_name<R: Runtime>(app: &AppHandle<R>, item_id: &str) -> Option<String> {
    open_tasks(app).into_iter().find(|t| t.item_id == item_id).map(|t| t.name)
}

/// The name of the open task whose branch is this stream.
pub(super) fn task_name_of_stream<R: Runtime>(app: &AppHandle<R>, stream: &str) -> Option<String> {
    open_tasks(app).into_iter().find(|t| t.stream_id.as_deref() == Some(stream)).map(|t| t.name)
}

/// EDN-FR-TSRK: the branch of a task that has one takes the place of its start.
pub(crate) fn settled<R: Runtime>(
    app: &AppHandle<R>,
    destination: EditDestination,
) -> EditDestination {
    let EditDestination::TaskStart { item_id } = &destination else { return destination };
    let task = open_tasks(app).into_iter().find(|t| t.item_id == *item_id);
    match task.and_then(|t| t.stream_id) {
        Some(stream_id) => EditDestination::Stream { stream_id },
        None => destination,
    }
}

/// EDN-FR-DLXK: whether the item can still start. `None` where the plan cannot be
/// read, so nothing is known of the item.
pub(crate) fn is_item_open<R: Runtime>(app: &AppHandle<R>, item_id: &str) -> Option<bool> {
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

/// EDN-FR-BKER: the ids of the HLD features that the hunks add or change in
/// `current`.
pub(super) fn touched_features(current: &str, hunks: &[&ProposalHunk]) -> BTreeSet<String> {
    let features = parse_features(current);
    let mut ids = BTreeSet::new();
    for hunk in hunks {
        let own = |text: &str| parse_features(text).into_iter().map(|f| f.id);
        let stated: Vec<String> = own(hunk.after_text()).chain(own(hunk.before_text())).collect();
        if stated.is_empty() {
            // The hunk changes a part of the text of a feature.
            let start = current.get(..hunk.anchor.hint_start).unwrap_or(current);
            let line = start.matches('\n').count() + 1;
            let inside = features.iter().filter(|f| f.line <= line && line < f.end_line);
            ids.extend(inside.map(|f| f.id.clone()).next_back());
        }
        ids.extend(stated);
    }
    ids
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
/// topic, or else those that cite a feature of the edit.
pub(super) fn fitting(
    tasks: &[OpenTask],
    of_topic: &HashSet<String>,
    features: &BTreeSet<String>,
) -> Vec<String> {
    let ids = |keep: &dyn Fn(&OpenTask) -> bool| -> Vec<String> {
        tasks.iter().filter(|t| keep(t)).map(|t| t.item_id.clone()).collect()
    };
    let topical = ids(&|t| t.task_id.as_ref().is_some_and(|id| of_topic.contains(id)));
    if !topical.is_empty() {
        return topical;
    }
    ids(&|t| t.hld.iter().any(|id| features.contains(id)))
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

/// The option of a stream. `task` is the task that it belongs to, and whether it
/// fits.
fn of_stream(stream: &WorkStream, task: Option<(&OpenTask, bool)>) -> DestinationOption {
    DestinationOption {
        destination: EditDestination::Stream { stream_id: stream.id.clone() },
        name: task.map_or_else(|| stream.name.clone(), |(t, _)| t.name.clone()),
        branch: Some(stream.branch.clone()),
        is_task: task.is_some(),
        fits: task.is_some_and(|(_, fits)| fits),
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

/// EDN-FR-BKER: the item ids of the tasks that fit the edits of a proposal.
fn fitting_of(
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
    let features = touched_features(&current, &standing);
    fitting(tasks, &tasks_of_topic(store, root, record), &features)
}

/// EDN-FR-VAFA, EDN-FR-PHMD: each place that stands now.
fn options_of<R: Runtime>(
    app: &AppHandle<R>,
    root: &RootFs,
    store: &RootFs,
    record: Option<&PromptChangeProposal>,
) -> Vec<DestinationOption> {
    let tasks = open_tasks(app);
    let fits = record.map(|r| fitting_of(root, store, r, &tasks)).unwrap_or_default();
    let streams: Vec<WorkStream> = crate::streams::live_streams(app);
    let mut options: Vec<DestinationOption> = Vec::new();
    for task in &tasks {
        let fits = fits.contains(&task.item_id);
        match task.stream_id.as_ref().and_then(|id| streams.iter().find(|s| s.id == *id)) {
            Some(stream) if stream.is_missing => {}
            Some(stream) => options.push(of_stream(stream, Some((task, fits)))),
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
    // A stable sort, so the tasks keep the order of the plan.
    options.sort_by_key(|o| !o.fits);
    let of_tasks = crate::factory::orchestrator::task_branches::task_branch_streams(app);
    let own = streams.iter().filter(|s| !s.is_missing && !of_tasks.contains(&s.id));
    options.extend(own.map(|stream| of_stream(stream, None)));
    let offset = offset_in_checkout(root.path());
    let copies: Vec<PathBuf> =
        streams.iter().map(|s| content_root_in(&s.worktree(), &offset)).collect();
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
