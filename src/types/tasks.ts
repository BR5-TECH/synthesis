// Tasks (NAW-new-artifact.md / DRP-tasks-panel.md)
//
// Split out of one `types.ts` that had grown past four thousand lines.
// Every name is re-exported from `./index`, so `from "../types"` still
// resolves to the same set and no import site moved.

import { Participant } from "./comments";
import { TaskGraduation } from "./graduation";
import type { TaskSequence, SupersededMarker } from "./newTaskProposals";

// ---------------------------------------------------------------------------
// Tasks (NAW-new-artifact.md / DRP-tasks-panel.md, stored by `tasks.rs`)
// ---------------------------------------------------------------------------

/**
 * NAW-FR-16: a task carries one of four positions.
 *
 * `active` and `archived` are the two a control sets, and moving between them
 * is reversible at any time and costs nothing.
 *
 * `archived` retires a task from the Tasks panel's default view (DRP-FR-07)
 * and takes nothing off disk: the task keeps its files, its threads, and its
 * conversation, opens and edits exactly as an active one does, and graduates
 * like any other. There is no readiness position — Graduate carries no
 * precondition on the status, because activating it is itself the author's
 * judgement that the specification is finished (NAW-FR-17).
 *
 * `published` is a legacy position that no operation sets (DRS-FR-VKQO). A
 * task stored with it reads `published` until its next save, rename, move, or
 * archive. It is **not** read-only: such a task edits, renames, graduates,
 * and archives exactly as an active one does (DRS-FR-OGZC). Whether a task
 * was published comes from its publication store, never from this status.
 */
export type TaskStatus =
  | "active"
  | "archived"
  | "graduated"
  | "published"
  /**
   * NAW-FR-16 / DRS-FR-WFLY: a task that a claim of a GitHub issue created. No
   * control sets it. The task is read-only for its whole life and offers
   * Graduate alone (NAW-FR-UEWC, NAW-FR-AXFQ).
   */
  | "github_shadow";

/**
 * DRS-FR-XDWS: the GitHub issue a GitHub-shadow task mirrors. A task that
 * carries it is a shadow task whatever its status, and the backend refuses
 * every edit of it with `task_github_shadow`.
 */
export interface GithubIssueLink {
  /** Normalized host. A link stored without one reads as `github.com`. */
  repositoryHost?: string;
  repositoryOwner: string;
  repositoryName: string;
  issueNumber: number;
  issueUrl: string;
  projectNodeId: string;
  claimState: "claimed";
}

/** DRS-FR-XDWS: whether a task mirrors a GitHub issue. */
export function isGithubShadow(task: {
  status: TaskStatus;
  githubIssue?: GithubIssueLink | null;
}): boolean {
  return !!task.githubIssue || task.status === "github_shadow";
}

/**
 * The persisted task record. Field names must match `TaskRecord` in
 * `src-tauri/src/tasks.rs` byte-for-byte.
 */
export interface TaskRecord {
  id: string;
  name: string;
  /**
   * NAW-FR-25 / DRS-FR-25: the task-relative path of the task's **one
   * prompt**, whose name and the task's name are one thing.
   *
   * Optional on the wire only because a task whose storage is not the single
   * prompt DRS-FR-11 requires is still *listed* (DRS-FR-15) — it simply does
   * not open. Every operation that reads or writes the prompt refuses such a
   * task with `task_not_single_file` rather than acting on a guess.
   */
  promptPath?: string | null;
  status: TaskStatus;
  createdAt: string;
  updatedAt: string;
  /** DRS-FR-MUWV: the graduation run this task follows. */
  followsRunId?: string | null;
  /** DRS-FR-XDWS: present on a GitHub-shadow task alone. */
  githubIssue?: GithubIssueLink | null;
  /** DRS-FR-MXQF. */
  sequence?: TaskSequence | null;
  /** DRS-FR-LPCX. */
  superseded?: SupersededMarker | null;
}

/**
 * DRS-FR-06: what `create_task` hands back — the record, and the task-relative
 * path of the one file it was created holding, which the tab opens on.
 */
export interface TaskCreated {
  task: TaskRecord;
  file: string;
}

// -- Task assets (task_assets.rs / DAS-task-assets.md) -------------------

/**
 * DAS-FR-02 / DAS-FR-05: one stored image, as `storeTaskImage` answers with it.
 *
 * The `reference` is what the surface inserts into the prompt, so no caller
 * derives a path of its own; the `path` is what `readTaskImage` and
 * `discardTaskImage` name the same file by. An image is **not a file of the
 * task** (NAW-FR-56): it sits in the task's own `assets/` folder beside the
 * one prompt, and no surface renders a file tree, an asset list, or a per-asset
 * selection for it.
 */
export interface TaskAsset {
  /** The task-relative path of the stored file: `assets/<opaque-id>.<ext>`. */
  path: string;
  /** The Markdown destination that resolves to it: `../assets/<opaque-id>.<ext>`. */
  reference: string;
  mediaType: string;
  /** The name the image was supplied under, absent where none was. */
  filename?: string | null;
  bytes: number;
}

/** DAS-FR-08: what `readTaskImage` serves back, base64-encoded. */
export interface TaskImageContent {
  mediaType: string;
  filename?: string | null;
  data: string;
}

/** DAS-FR-09: what `discardTaskImage` answers with. */
export interface TaskAssetDiscarded {
  /** True where the asset is not on disk when this returns. */
  discarded: boolean;
  /** True where a valid reference in the saved prompt still names it. */
  retained: boolean;
}

/**
 * DAS-FR-15: what `sweepTaskAssets` answers with — an **acknowledgement and
 * not a result**.
 *
 * It says that a pass will run and whether this request joined one already
 * pending, and it carries no tally, because no tally exists yet. A caller that
 * wants the outcome reads the log; a surface wants neither and asks for neither
 * (NAW-FR-55).
 */
export interface TaskAssetSweepScheduled {
  scheduled: boolean;
  coalesced: boolean;
}

// -- Task history (task_history.rs / DHS-task-history.md) ----------------

/**
 * DHS-FR-07 / DHS-FR-08: why a version exists — the task's creation, or a
 * change the author accepted from an agent. Nothing else puts a row in the rail
 * (NAW-FR-36).
 */
export type TaskHistorySource =
  | { kind: "original" }
  | { kind: "proposal_accepted"; proposalId: string; agent: Participant };

/** One settled version of a task's prompt (DHS-FR-05, DHS-FR-09). */
export interface TaskHistoryEntry {
  /** Opaque, stable, and derived from neither the task, the path, nor the content. */
  id: string;
  draftId: string;
  /** `1` for `Original`, increasing by one per entry — the rail's sort key. */
  seq: number;
  /** The task-relative path the prompt occupied when the snapshot was taken. */
  path: string;
  createdAt: string;
  byteLen: number;
  sha256: string;
  source: TaskHistorySource;
}

/**
 * DHS-FR-10: the live prompt's own digest, returned beside the entries so the
 * rail can say whether the author has typed since the last settled version
 * (NAW-FR-37) without reading a snapshot.
 */
export interface LivePrompt {
  path: string;
  byteLen: number;
  sha256: string;
  /** The live prompt's bytes are the newest entry's bytes. */
  matchesLatest: boolean;
}

/** What `list task history` answers with (DHS-FR-10). */
export interface TaskHistoryList {
  /** Ascending `seq`, oldest first. */
  entries: TaskHistoryEntry[];
  live: LivePrompt;
}

/**
 * What `load task history entry` answers with (DHS-FR-11) — the snapshot's
 * text together with the digest it was verified against.
 */
export interface TaskHistoryContent {
  content: string;
  sha256: string;
}

/**
 * DHS-FR-22: a version became visible, or a reconciliation withdrew one — in
 * which case `entry` is null.
 */
export interface TaskHistoryChanged {
  taskId: string;
  entry: TaskHistoryEntry | null;
}

/**
 * DRS-FR-17 / DRP-FR-17: why a task survived the panel's text filter. A row
 * matched on its contents is annotated; one matched on its name is not, because
 * the reason is already on the row.
 */
export interface TaskMatch {
  taskId: string;
  matchedIn: "name" | "contents";
}

/** One row of the Tasks panel (DRP-FR-03). */
export interface TaskSummary {
  id: string;
  name: string;
  status: TaskStatus;
  /**
   * DRS-FR-29: the tasks-root-relative path of the folder this task is filed
   * in, `""` being the implicit root. Not a fact held beside the task — it is
   * where the task's directory sits, so there is no second copy of it to
   * disagree with the disk.
   *
   * Optional on the wire so a summary from a build without the field still
   * folds; absent reads as the root.
   */
  folder?: string;
  /**
   * DRS-FR-15: this task's storage is not the single prompt DRS-FR-11
   * requires, so it cannot be opened, edited, or graduated. The row still
   * renders — dropping it would read as data loss for material still on disk —
   * and offers Delete alone (DRP-FR-33).
   *
   * Optional on the wire so a summary from a build without the field still
   * folds; absent reads as consistent, which is the ordinary case.
   */
  inconsistent?: boolean;
  updatedAt: string;
  /**
   * DRP-FR-19: an agent has proposed a change to this task that the author has
   * not yet decided (DCP-FR-04). Carried on the summary rather than fetched per
   * row, so the panel's marker costs it no call of its own — its cost claim is
   * one `list_tasks` however many tasks the worktree holds.
   *
   * Optional on the wire so a summary from a build without the field still
   * folds; absent reads as "none", which is the safe direction.
   */
  hasPendingProposal?: boolean;
  /**
   * DRS-FR-18: the graduation run the project's queue holds for this task, or
   * absent where it holds none. Read from the queue and never cached, so the
   * row shows what the queue holds rather than what the task remembers.
   */
  graduation?: TaskGraduation | null;
  /** DRS-FR-XDWS: present on a GitHub-shadow task alone (DRP-FR-ZRJJ). */
  githubIssue?: GithubIssueLink | null;
  /**
   * DRS-FR-PXHW: the newest record of the task's publication store, on every
   * status, or absent where the task holds none. The Tasks panel shows its
   * publication marker from this (DRP-FR-TQUB).
   */
  publication?: TaskListPublication | null;
  /** DRS-FR-HIOF: the place of this task in a decomposition (DRP-FR-KAWD). */
  sequence?: TaskSequence | null;
  /** DRS-FR-HIOF: the superseded marker (DRP-FR-AOLJ). */
  superseded?: SupersededMarker | null;
}

/** DRS-FR-PXHW: the newest publication record, as a `list_tasks` row carries it. */
export interface TaskListPublication {
  repositoryHost: string;
  repositoryOwner: string;
  repositoryName: string;
  issueNumber: number;
  issueUrl: string;
  /** RFC 3339 UTC. */
  publishedAt: string;
}

/**
 * One of the author's organising directories under the tasks root
 * (DRS-FR-29). Deliberately *not* a `TaskNode`: that is a path inside one
 * task's own file tree, and the two never name the same thing.
 *
 * It carries no id, because a tasks folder's identity is its path — the
 * directory structure is the whole of the organisation, and there is nothing
 * beside it to hold an id in.
 */
export interface TaskFolder {
  /** Tasks-root-relative, e.g. `UI/Components`. */
  path: string;
  /** Tasks-root-relative path of the containing folder; `""` for top-level. */
  parent: string;
}

/**
 * DRS-FR-08 / DRP-FR-20: the active worktree's whole tasks organisation, from
 * one call — every folder at every depth, empty ones included, and every task
 * with the folder it is filed in.
 */
export interface TaskHierarchy {
  folders: TaskFolder[];
  tasks: TaskSummary[];
}

/** Body plus checksum, on the same contract `loadArtifactContentsById` serves. */
export interface TaskContents {
  body: string;
  checksum: string;
}

// -- Graduation (graduation.rs / GRD-graduation.md) -------------------------

/** GSU-FR-NCJN: decided once, at enqueue, and never changed under a run. */
