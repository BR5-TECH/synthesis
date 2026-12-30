/**
 * Tasks, their statistics and assets, and the change proposals made against
 * them.
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import { decidedOn } from "../types";
import type {
  DecisionContext,
  EditDestination,
  DecisionOutcome,
  TaskChangeProposal,
  TaskStatistics,
  PromptChangeProposal,
  PromptDecisionOutcome,
  CandidateSaved,
  ProposalHunks,
  TaskContents,
  TaskAsset,
  TaskAssetDiscarded,
  TaskAssetSweepScheduled,
  TaskCreated,
  TaskImageContent,
  TaskFolder,
  TaskHierarchy,
  TaskMatch,
  TaskHistoryContent,
  TaskHistoryList,
  TaskRecord,
  TaskStatus,
  TaskSummary,
  TaskPublicationView,
  GithubPublicationSettings,
  IssueUpdateOutcome,
  MetadataList,
  PublicationChoiceInput,
  NotePublicationAvailability,
  NotePublicationChoiceInput,
  NotePublicationOutcome,
  PublicationIssueType,
  PublicationMetadata,
  PublicationMetadataRefresh,
  PublicationMetadataStartupFailed,
  PublicationOutcome,
  PublicationRecoveryChoice,
  PublicationRemoteResolution,
  SaveResult,
} from "../types";

// --- Tasks (tasks.rs / NAW-new-artifact.md, DRP-tasks-panel.md) --------

/**
 * DRP-FR-02 / DRS-FR-08: the active worktree's whole tasks hierarchy from one
 * call — every folder at every depth, empty ones included, and every task with
 * the folder it is filed in, most-recent-activity first.
 *
 * Each task carries its file count rather than its files, so the panel renders
 * from this one call however deep the tree runs and never reads a task's
 * contents.
 */
export const listTasks = () => invoke<TaskHierarchy>("list_tasks");

/**
 * NAW-FR-03 / DRS-FR-06: create a task and return its record together with the
 * one Markdown file it was created holding, which the tab opens on. `name` unset
 * is named provisionally (NAW-FR-04).
 *
 * DRS-FR-07: `folder` is the **only** thing a creation says about where anything
 * goes — the tasks folder the task is filed in (DRP-FR-26). A task carries no
 * project destination: where its specification lands is the graduation agent's
 * choice from the captured prompt (NAW-FR-19).
 *
 * DRS-FR-MUWV: `followsRunId` names the graduation run that the task follows.
 */
export const createTask = (args: {
  name?: string | null;
  folder?: string | null;
  followsRunId?: string | null;
}) =>
  invoke<TaskCreated>("create_task", {
    name: args.name ?? null,
    folder: args.folder ?? null,
    // Absent where the task follows no run.
    followsRunId: args.followsRunId ?? undefined,
  });

// --- The organisation of the tasks root (DRP-FR-22 … DRP-FR-28) ----------
//
// None of these five reaches inside a task. `createTaskFolder` below, which
// reads almost the same, creates a folder in ONE task's own file tree and is
// invoked by the New Artifact tab; these address the author's organising
// folders under the tasks root and are invoked by the Tasks panel alone.

/** DRP-FR-23 / DRS-FR-30: one empty folder directly inside `parent`. */
export const createTasksFolder = (parent: string, name: string) =>
  invoke<TaskFolder>("create_tasks_folder", { parent, name });

/**
 * DRP-FR-24 / DRS-FR-30: rename in place. The folder keeps its parent, its
 * subtree and every task beneath it, ids and files intact.
 */
export const renameTasksFolder = (path: string, name: string) =>
  invoke<TaskFolder>("rename_tasks_folder", { path, name });

/**
 * DRP-FR-25 / DRS-FR-31: remove the folder, reparenting every direct child into
 * its parent first. Deletes no task.
 */
export const deleteTasksFolder = (path: string) =>
  invoke<void>("delete_tasks_folder", { path });

/**
 * DRP-FR-27 / DRS-FR-32: file a task under another folder. Changes exactly one
 * thing about it — where its directory sits.
 */
export const moveTaskToFolder = (taskId: string, folder: string) =>
  invoke<TaskSummary>("move_task_to_folder", { taskId, folder });

/** DRP-FR-27 / DRS-FR-33: move a folder and its whole subtree. */
export const moveTasksFolder = (path: string, destination: string) =>
  invoke<TaskFolder>("move_tasks_folder", { path, destination });

/**
 * DRP-FR-13 / DRS-FR-17: the tasks the entered text is found in — matched
 * against each task's name and against the text of every file it holds, each
 * result saying which of the two matched (DRP-FR-17).
 *
 * The one call this panel makes that reads a task's files, which is why it is
 * dispatched on a settled query rather than per keystroke.
 */
export const searchTasks = (text: string) =>
  invoke<TaskMatch[]>("search_tasks", { text });

export const openTask = (id: string) => invoke<TaskRecord>("open_task", { id });

/** DRP-FR-11: relabel. An empty name is refused rather than stored. */
export const renameTask = (id: string, name: string) =>
  invoke<TaskRecord>("rename_task", { id, name });

/** NAW-FR-16: move between the two status positions; reversible at any time. */
export const setTaskStatus = (id: string, status: TaskStatus) =>
  invoke<TaskRecord>("set_task_status", { id, status });

/**
 * DRP-FR-12: remove the task and everything it holds. Writes nothing into the
 * project, because a task has never been in it.
 */
export const deleteTask = (id: string) =>
  invoke<void>("delete_task", { id });

// --- Task statistics (statistics.rs / DSS-task-statistics-storage.md) ----
//
// The two the Information modal and its editing-activity observer reach
// (DFI-FR-ZGBU, DFI-FR-XKRM). Neither invokes a task, conversation, proposal,
// history, or graduation operation of any kind.

/**
 * DSS-FR-YOVS: the task's captured lifetime aggregate totals, each carrying its
 * own availability.
 *
 * The modal's one read. It creates no telemetry activation boundary
 * (DSS-FR-JRSY), so opening Information for a task that has captured nothing
 * leaves it with nothing captured.
 */
export const readTaskStatistics = (taskId: string) =>
  invoke<TaskStatistics>("read_task_statistics", { taskId });

/**
 * DSS-FR-RIDW: record one settled foreground editing interval for a task.
 *
 * Invoked by the observer of DFI-FR-XKRM rather than by the modal, and
 * fire-and-forget: a failed or slow call never delays the author, blocks a
 * surface, or produces a visible error.
 */
export const recordTaskEditingInterval = (
  taskId: string,
  startedAt: string,
  endedAt: string,
) =>
  invoke<void>("record_task_editing_interval", {
    taskId,
    startedAt,
    endedAt,
  });

// --- Task assets (task_assets.rs / DAS-task-assets.md) ------------------
//
// The four the New Artifact tab invokes (NAW-FR-50 … NAW-FR-55). None of them
// adds a file to the task's `files/`, which still holds the one prompt, and
// none reaches outside the task. `read_prompt_images` is not among them: the
// bytes a conversation is handed reach it inside the backend and no frontend
// call can ask for them (DAS-FR-22).

/**
 * DAS-FR-02 / DAS-FR-05: store a pasted or dropped image under the task's own
 * `assets/` folder and answer with the destination to insert.
 *
 * The returned `reference` is the Markdown destination the surface writes —
 * `../assets/<opaque-id>.png` — so no caller derives a path of its own. The
 * supplied `filename` is metadata alone and never reaches the path (DAS-FR-02).
 *
 * Refused with `unsupported_media_type`, `image_too_large`, or
 * `malformed_image` where the image is not acceptable, with
 * `task_locked_by_graduation` where a run holds the task, and with
 * `asset_store_failed` where the store did not happen — three different things
 * to tell the author (NAW-FR-51).
 */
export const storeTaskImage = (
  taskId: string,
  mediaType: string,
  filename: string | null,
  data: string,
) =>
  invoke<TaskAsset>("store_task_image", {
    taskId,
    mediaType,
    filename,
    data,
  });

/**
 * DAS-FR-08: the stored bytes of an image the prompt references, for the
 * surface to draw (NAW-FR-52).
 *
 * `path` is the destination the Markdown carries or the task-relative path the
 * store returned; both name the same file. A path naming nothing under the
 * task's `assets/` is `asset_not_found` and one leaving the task is
 * `path_escape`, and nothing outside the task is opened, followed, or
 * requested to reach either answer (DAS-FR-07).
 */
export const readTaskImage = (taskId: string, path: string) =>
  invoke<TaskImageContent>("read_task_image", { taskId, path });

/**
 * DAS-FR-09: take back a store whose reference never reached the saved prompt.
 *
 * Idempotent — a path naming nothing is reported discarded having had nothing to
 * discard — and it removes nothing an asset a saved reference still names, which
 * it reports as retained instead.
 */
export const discardTaskImage = (taskId: string, path: string) =>
  invoke<TaskAssetDiscarded>("discard_task_image", { taskId, path });

/**
 * DAS-FR-15: schedule one housekeeping pass over this task.
 *
 * A **trigger and not a query**: it answers that a pass was scheduled and
 * whether this request joined one already pending, and it carries no account of
 * what any pass found. Nothing waits on it and nothing renders from it —
 * housekeeping is something the application does about a task rather than
 * something the author is shown (NAW-FR-55).
 */
export const sweepTaskAssets = (taskId: string) =>
  invoke<TaskAssetSweepScheduled>("sweep_task_assets", { taskId });

/**
 * DCP-FR-09: every change proposed against this task — pending, accepted, and
 * rejected alike — most recently created first.
 *
 * Reads records and never a candidate's text, so a task carrying a long history
 * of proposals costs a tab no more on open than one carrying none.
 */
export const listTaskChangeProposals = (taskId: string) =>
  invoke<TaskChangeProposal[]>("list_task_change_proposals", { taskId });

/**
 * DCP-FR-10 / DCR-FR-05: the proposal's changes in proposal order, each with
 * where it lands in the prompt as it stands now.
 *
 * A change whose placement is `lost` names text the author has since rewritten
 * (DCP-FR-BMLX). The placement is derived on every read and never stored, so
 * undoing that edit brings the change back by itself.
 */
export const loadTaskChangeProposalHunks = (proposalId: string) =>
  invoke<ProposalHunks>("load_task_change_proposal_hunks", { proposalId });

/**
 * DCR-FR-13 / DCP-FR-11: accept one change. Writes only the text this change
 * names, through the task's own save path, and leaves every other change of
 * the proposal undecided.
 *
 * Refused `anchor_lost` when the prompt no longer holds the text the change
 * names, and `hunk_already_decided` when it has been decided already. The
 * comment that answers the agent is appended by the decision that leaves
 * nothing undecided, not by this one (DCP-FR-15).
 */
export const acceptTaskChangeHunk = (
  proposalId: string,
  hunkId: string,
  feedback?: string | null,
) =>
  invoke<DecisionOutcome>("accept_task_change_hunk", {
    proposalId,
    hunkId,
    feedback: feedback ?? null,
  });

/**
 * DCP-FR-DRYI: accept the named changes, in order, as one acceptance: one
 * prompt write, one History version, and one event. The first change refused
 * stops the batch, and the outcome names it in `stopped`.
 */
export const acceptTaskChangeHunks = (
  proposalId: string,
  hunkIds: string[],
  feedback?: string | null,
) =>
  invoke<DecisionOutcome>("accept_task_change_hunks", {
    proposalId,
    hunkIds,
    feedback: feedback ?? null,
  });

/**
 * DCR-FR-13 / DCP-FR-14: reject one change. Writes nothing into the task.
 *
 * Never refused for a lost anchor, which is what makes rejection the way an
 * author clears a change whose text they have already rewritten (DCP-FR-BMLX).
 */
export const rejectTaskChangeHunk = (
  proposalId: string,
  hunkId: string,
  feedback?: string | null,
) =>
  invoke<DecisionOutcome>("reject_task_change_hunk", {
    proposalId,
    hunkId,
    feedback: feedback ?? null,
  });

/**
 * DCR-FR-MTFD / DCP-FR-PWSF: hold one change for discussion, or release it.
 *
 * Undecided either way, so the change goes on holding the task's pending slot.
 * It records that the author has answered without settling.
 */
export const setTaskChangeHunkDiscussing = (
  proposalId: string,
  hunkId: string,
  discussing: boolean,
) =>
  invoke<TaskChangeProposal>("set_task_change_hunk_discussing", {
    proposalId,
    hunkId,
    discussing,
  });

/**
 * DCP-FR-25 / DCR-FR-26: write the author's rewrite of one change into proposal
 * storage.
 *
 * **Not a change to the task.** It touches only the proposal's own files: no
 * file under the task's `files/` is written, `updated_at` is not refreshed, no
 * `"tasks changed"` is emitted, and no decision operation is called. Refused
 * `already_decided` for a decided change and `candidate_stale` when storage has
 * moved on since `baselineChecksum` was read (DCP-FR-26, DCP-FR-27).
 */
export const editTaskChangeHunk = (
  proposalId: string,
  hunkId: string,
  after: string,
  baselineChecksum: string,
) =>
  invoke<CandidateSaved>("edit_task_change_hunk", {
    proposalId,
    hunkId,
    after,
    baselineChecksum,
  });

/**
 * DCR-FR-13 / DCP-FR-14: decline the whole proposal — reject every change of it
 * that is still undecided. Writes nothing into the task.
 *
 * The escape hatch the task needs: a change held for discussion still occupies
 * the task's one pending slot, and this is what releases it (DCP-FR-04).
 */
export const declineTaskChangeProposal = (
  proposalId: string,
  feedback?: string | null,
) =>
  invoke<DecisionOutcome>("decline_task_change_proposal", {
    proposalId,
    feedback: feedback ?? null,
  });

// --- Prompt change proposals (prompt_proposals.rs / PCP) -------------------

/**
 * PCP-FR-10: every change proposed against this prompt artifact — pending,
 * accepted, and rejected alike — most recently created first.
 *
 * Reads records and never a candidate's text, so an artifact carrying a long
 * history of proposals costs a tab no more on open than one carrying none.
 */
export const listPromptChangeProposals = (artifactId: string) =>
  invoke<PromptChangeProposal[]>("list_prompt_change_proposals", { artifactId });

/**
 * PCP-FR-LDHK / PCR-FR-QHZN: the changes one prompt or DOC proposal holds, each
 * with its placement against the file as it stands, and the baseline the next
 * hunk edit is checked against. The same shape as the task reading.
 */
export const loadPromptChangeProposalHunks = (proposalId: string) =>
  invoke<ProposalHunks>("load_prompt_change_proposal_hunks", { proposalId });

/**
 * PCP-FR-ZQAH / PCR-FR-AXPW: accept one change. The backend resolves it against
 * the file as it stands and writes the file through the project's own write
 * path. `decidedAt` is where the author decided, for the decision record
 * (CTL-FR-FCTC), here and in the decisions below. `destination` is the place that
 * the author saw (EDN-FR-FWKY).
 */
export const acceptPromptChangeHunk = (
  proposalId: string,
  hunkId: string,
  feedback?: string | null,
  decidedAt?: DecisionContext,
  destination?: EditDestination,
) =>
  invoke<PromptDecisionOutcome>("accept_prompt_change_hunk", {
    proposalId,
    hunkId,
    feedback: feedback ?? null,
    ...decidedOn(decidedAt),
    ...(destination ? { destination } : {}),
  });

/**
 * PCP-FR-ZIHB / PCP-FR-XTSA: accept the named changes, in order, as one
 * acceptance: one file write and one event. The first change refused stops the
 * batch, and the outcome names it in `stopped`.
 */
export const acceptPromptChangeHunks = (
  proposalId: string,
  hunkIds: string[],
  feedback?: string | null,
  decidedAt?: DecisionContext,
  destination?: EditDestination,
) =>
  invoke<PromptDecisionOutcome>("accept_prompt_change_hunks", {
    proposalId,
    hunkIds,
    feedback: feedback ?? null,
    ...decidedOn(decidedAt),
    ...(destination ? { destination } : {}),
  });

/** PCP-FR-RJHN: reject one change. Writes nothing to the file. */
export const rejectPromptChangeHunk = (
  proposalId: string,
  hunkId: string,
  feedback?: string | null,
  decidedAt?: DecisionContext,
) =>
  invoke<PromptDecisionOutcome>("reject_prompt_change_hunk", {
    proposalId,
    hunkId,
    feedback: feedback ?? null,
    ...decidedOn(decidedAt),
  });

/** PCP-FR-HLDQ / PCR-FR-HDMC: hold one change for its discussion. */
export const setPromptChangeHunkDiscussing = (
  proposalId: string,
  hunkId: string,
  discussing: boolean,
) =>
  invoke<PromptChangeProposal>("set_prompt_change_hunk_discussing", {
    proposalId,
    hunkId,
    discussing,
  });

/**
 * PCP-FR-EDTW: write the author's rewrite of one change's proposed text. Not a
 * change to the file. Refused `candidate_stale` when the stored changes moved
 * on since `baselineChecksum` was read.
 */
export const editPromptChangeHunk = (
  proposalId: string,
  hunkId: string,
  after: string,
  baselineChecksum: string,
) =>
  invoke<CandidateSaved>("edit_prompt_change_hunk", {
    proposalId,
    hunkId,
    after,
    baselineChecksum,
  });

/**
 * PCP-FR-RJHN: decline the proposal — reject every change of it that is still
 * undecided. Writes nothing into the project.
 */
export const declinePromptChangeProposal = (
  proposalId: string,
  feedback?: string | null,
  decidedAt?: DecisionContext,
) =>
  invoke<PromptDecisionOutcome>("decline_prompt_change_proposal", {
    proposalId,
    feedback: feedback ?? null,
    ...decidedOn(decidedAt),
  });

/**
 * PCP-FR-NTEQ / PCR-FR-DMKE: take back the last acceptance of a proposal. The
 * file gets the text it had before, and the accepted changes are pending again.
 */
export const undoPromptChangeAcceptance = (proposalId: string, decidedAt?: DecisionContext) =>
  invoke<PromptDecisionOutcome>("undo_prompt_change_acceptance", {
    proposalId,
    ...decidedOn(decidedAt),
  });

/**
 * PCP-FR-14 / PCR-FR-15: finish an acceptance whose decision comment is still
 * owed.
 *
 * It decides nothing itself — against a proposal that owes no comment it is a
 * no-op returning that proposal as it stands — which is why the review's retry
 * invokes this and never a second acceptance, that being a
 * second decision rather than the completion of one.
 */
export const completePromptChangeDecision = (proposalId: string) =>
  invoke<PromptDecisionOutcome>("complete_prompt_change_decision", {
    proposalId,
  });

/**
 * The task counterpart of `loadArtifactContentsById`, on the same
 * body-plus-checksum contract, so the editing surface's dirty and baseline
 * handling is the one it already uses for an artifact (NAW-FR-10).
 */
export const loadTaskFileContents = (id: string, path: string) =>
  invoke<TaskContents>("load_task_file_contents", { id, path });

/** NAW-FR-13: write a task file; returns the checksum of the bytes written. */
/** DRS-FR-VWNK: `base` is the text that `body` comes from. The save keeps what something
 * else wrote into the file since then, and says so with `joined`. */
export const saveTaskFileContents = (id: string, path: string, body: string, base: string | null = null) =>
  invoke<SaveResult>("save_task_file_contents", { id, path, body, base });

/**
 * NAW-FR-40 / DHS-FR-10: the task's version history — every settled version
 * oldest first, together with the live prompt's own digest, which is what tells
 * the rail whether the author has typed since the last one (NAW-FR-37).
 *
 * Reads no snapshot payload, so a task carrying fifty versions costs the tab
 * exactly what one carrying a single version costs.
 */
export const listTaskHistory = (taskId: string) =>
  invoke<TaskHistoryList>("list_task_history", { taskId });

/**
 * NAW-FR-40 / DHS-FR-11: one version's text, verified against the digest its
 * manifest recorded. Invoked when a version is actually selected and at no other
 * moment, so an open rail costs nothing until the author asks to read one.
 */
export const loadTaskHistoryEntry = (entryId: string) =>
  invoke<TaskHistoryContent>("load_task_history_entry", { entryId });

// --- GitHub publication (github_publication.rs / GHP-github-publication.md) -

/**
 * GHP-FR-CWTG: the task's current publication, its whole history newest-first,
 * its standing attempt, and whether the action is offered right now.
 *
 * The tab's and the Information modal's one read (NAW-FR-TSQE, DFI-FR-BZQN).
 * It writes nothing and reaches GitHub only for the eligibility checks.
 */
export const getTaskPublication = (taskId: string) =>
  invoke<TaskPublicationView>("get_task_publication", { taskId });

/**
 * GHP-FR-WKDE: every configured Git remote, classified, and which one the next
 * attempt would use. Mutates nothing on GitHub (NAW-FR-DWKA).
 */
export const listPublicationRemotes = (taskId: string) =>
  invoke<PublicationRemoteResolution>("list_publication_remotes", { taskId });

/**
 * GHP-FR-CVYK: start a new attempt against the named remote. `persistRemote`
 * true stores the choice for later publications in this project (GHP-FR-PWXA).
 */
export const publishTaskToGithub = (args: {
  taskId: string;
  remoteName: string;
  persistRemote: boolean;
  publicationChoice: PublicationChoiceInput;
}) => invoke<PublicationOutcome>("publish_task_to_github", args);

/**
 * GHP-FR-MDLD: the repository, the settings, and the parent, Type, and
 * milestone lists the publication chooser renders. Mutates nothing on GitHub.
 */
export const loadPublicationMetadata = (taskId: string, remoteName: string) =>
  invoke<PublicationMetadata>("load_publication_metadata", {
    taskId,
    remoteName,
  });

/**
 * GHP-FR-JTYL: the cached lists of `remoteName`, or null where the cache holds
 * none for it. Contacts no network.
 */
export const getPublicationMetadataCache = (remoteName: string) =>
  invoke<PublicationMetadata | null>("get_publication_metadata_cache", {
    remoteName,
  });

/**
 * GHP-FR-SIMK: start a background refresh of the cache, or join the running
 * one. Answers when it ends.
 */
export const refreshPublicationMetadata = () =>
  invoke<PublicationMetadataRefresh>("refresh_publication_metadata");

/**
 * GHP-FR-KPXF: the failed startup refresh that the backend keeps, or null.
 * The backend discards it, so each failure is answered once.
 */
export const takePublicationMetadataStartupFailure = () =>
  invoke<PublicationMetadataStartupFailed | null>(
    "take_publication_metadata_startup_failure",
  );

/** GHP-FR-KVRH: the project's publication settings, defaults applied. */
export const getGithubPublicationSettings = () =>
  invoke<GithubPublicationSettings>("get_github_publication_settings");

/** GHP-FR-NQWX: persist the five settings, or refuse and write nothing. */
export const setGithubPublicationSettings = (
  settings: GithubPublicationSettings,
) =>
  invoke<GithubPublicationSettings>("set_github_publication_settings", {
    parentIssueTypes: settings.parentIssueTypes,
    subIssueType: settings.subIssueType,
    subIssueMilestonePolicy: settings.subIssueMilestonePolicy,
    rootIssueType: settings.rootIssueType,
    noteIssueType: settings.noteIssueType,
  });

/** GHP-FR-CNPX: whether **Publish to GitHub** is available on a note row. */
export const getNotePublicationAvailability = () =>
  invoke<NotePublicationAvailability>("get_note_publication_availability");

/**
 * GHP-FR-JGNI: publish a note as an issue of the publication repository, then
 * delete the note. The frontend sends no token.
 */
export const publishNoteToGithub = (args: {
  noteId: string;
  title: string;
  body: string;
  choice: NotePublicationChoiceInput;
}) => invoke<NotePublicationOutcome>("publish_note_to_github", args);

/**
 * GHP-FR-MAMB: open an issue of the publication repository in the system
 * browser. Any other address is refused.
 */
export const openPublicationRepositoryIssue = (url: string) =>
  invoke<void>("open_publication_repository_issue", { url });

/** GHP-FR-PTYL: the issue Types of the publication repository's owner. */
export const listGithubIssueTypes = () =>
  invoke<MetadataList<PublicationIssueType>>("list_github_issue_types");

/**
 * GHP-FR-OWLB: continue the standing attempt, reusing its marker and searching
 * for it before anything is created.
 */
export const retryTaskPublication = (taskId: string) =>
  invoke<PublicationOutcome>("retry_task_publication", { taskId });

/** GHP-FR-YPGL: the author's answer to a recovery choice. */
export const resolveTaskPublicationConflict = (
  taskId: string,
  choice: PublicationRecoveryChoice,
) =>
  invoke<PublicationOutcome>("resolve_task_publication_conflict", {
    taskId,
    choice,
  });

/** GHP-FR-EBSA: leave the attempt recoverable and add no history entry. */
export const cancelTaskPublicationConflict = (taskId: string) =>
  invoke<void>("cancel_task_publication_conflict", { taskId });

/** GHP-FR-NAXT: abandon the standing attempt, appending nothing. */
export const cancelTaskPublicationAttempt = (taskId: string) =>
  invoke<void>("cancel_task_publication_attempt", { taskId });

/**
 * GHP-FR-MZMW: edit the title and the body of the issue that the task's
 * current record names. A closed issue answers `issueClosed` and is edited only
 * when the call is made again with `updateClosed` true (GHP-FR-AXRU).
 */
export const updateTaskOnGithub = (taskId: string, updateClosed: boolean) =>
  invoke<IssueUpdateOutcome>("update_task_on_github", {
    taskId,
    updateClosed,
  });

/**
 * GHP-FR-MJTB: open one recorded issue in the system's external browser. A URL
 * no record of this task holds is refused, so no in-application page opens and
 * no arbitrary address can be reached through it.
 */
export const openPublicationIssue = (taskId: string, url: string) =>
  invoke<void>("open_publication_issue", { taskId, url });
