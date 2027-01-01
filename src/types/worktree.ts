// Worktree context (WTC-worktree-context.md / WTS-worktree-selector.md)
//
// Split out of one `types.ts` that had grown past four thousand lines.
// Every name is re-exported from `./index`, so `from "../types"` still
// resolves to the same set and no import site moved.

import { BottomSurface } from "./logging";
import type { StreamUpdateCommit } from "./streams";

// ---------------------------------------------------------------------------
// Worktree context (WTC-worktree-context.md / WTS-worktree-selector.md)
// ---------------------------------------------------------------------------

/** One of the repository's worktrees (WTC-FR-04 / WTC-FR-05). */
/** WTC-FR-CPRM: what can be said of the content root, and the way back. */
export interface ActiveRootState {
  state: "healthy" | "gone" | "unknown";
  primaryPath: string;
  /** The primary worktree's branch. Absent where it holds none. */
  primaryBranch?: string;
}

export interface WorktreeEntry {
  /** Absolute path of the worktree directory. */
  path: string;
  /** Display label — the directory's basename. */
  name: string;
  /** Checked-out branch; absent when `isDetached`. */
  branch?: string;
  /** Abbreviated commit id at HEAD. */
  headShortHash: string;
  isDetached: boolean;
  /** Rooting the project right now. */
  isActive: boolean;
  /** The repository's non-linked worktree. */
  isPrimary: boolean;
  /** Git lists it but its directory is gone. */
  isMissing: boolean;
  /** WTC-FR-QKZD: the work stream this worktree is the working copy of. */
  stream?: WorktreeStream;
  /** WTC-FR-NXPF: how far the branch stands behind the remote default branch. */
  defaultGap?: DefaultBranchGap;
}

/** WTC-FR-NXPF: the commits the remote default branch holds that a branch lacks. */
export interface DefaultBranchGap {
  /** The default branch, for example `main`. */
  defaultBranch: string;
  /** Its remote-tracking ref, for example `origin/main`. */
  defaultRef: string;
  behind: number;
}

/** WTC-FR-QKZD: what a worktree that is a work stream's carries. */
export interface WorktreeStream {
  streamId: string;
  streamName: string;
  /** The run holding the stream, if one does. */
  busyRunId?: string;
}

/** A branch with no worktree (WTC-FR-06). */
export interface BranchEntry {
  /** Local branch name, or the remote-tracking ref's short name. */
  name: string;
  kind: "local" | "remote";
  upstream?: string;
  headShortHash: string;
  /** WTC-FR-NXPF: the gap of a local branch. */
  defaultGap?: DefaultBranchGap;
}

/** Everything the worktree selector's dropdown renders from (WTC-FR-04). */
export interface WorktreeContext {
  repositoryRoot: string;
  activeWorktreePath: string;
  worktrees: WorktreeEntry[];
  /** Only branches with no worktree. */
  branches: BranchEntry[];
}

/** Payload of the backend `"worktree context changed"` event (WTC-FR-16). */
export interface WorktreeContextChangedPayload {
  activeWorktreePath: string;
  branch?: string;
  isDetached: boolean;
}

/**
 * Payload of the backend `"branches changed"` event (WTC-FR-25).
 *
 * A signal, not a data carrier: it names the repository and nothing else, so
 * each consumer reloads its own listing. The selector reads a `WorktreeContext`
 * and the Git panel reads `listBranches` — two different shapes — and a branch
 * set on the event would have to be one of them.
 */
export interface BranchesChangedPayload {
  repositoryRoot: string;
}

/**
 * How the remote half of a refresh ended (WTC-FR-23).
 *
 * `skipped` is "there was no remote half to run", not a failure: the project has
 * no primary remote, and there is no cause for the author to act on.
 */
export type RemoteRefreshState = "refreshed" | "skipped" | "failed";

/**
 * What `refreshWorktreesAndBranches` answers with (WTC-FR-23).
 *
 * The two halves are reported separately on purpose: `context` is always a fresh
 * enumeration of what is on disk, so a refresh that could not reach the remote
 * still reports a branch created or a worktree added since the last look.
 */
export interface RefreshOutcome {
  context: WorktreeContext;
  remoteState: RemoteRefreshState;
  /** The typed error, when `remoteState` is `"failed"`. */
  remoteError?: string;
}

/** GTC-FR-KDRW: how a pull ended. */
export type PullState =
  | "up_to_date"
  | "fast_forwarded"
  | "diverged"
  | "refused"
  | "fetch_failed";

/** What `pullCurrentBranch` answers with (GTC contract surface). */
export interface PullOutcome {
  state: PullState;
  /** The typed cause, for `refused` and `fetch_failed`. */
  error?: string;
  branch?: string;
  /** The upstream's short name, for example `origin/main`. */
  upstream?: string;
  localTip?: string;
  remoteTip?: string;
  ahead: number;
  behind: number;
  updatedPaths: string[];
  /** WTC-FR-PLHU: the refresh the pull ran first; always present. */
  refresh: RefreshOutcome;
}

/** GTC-FR-NJUY: how the author joins a diverged branch with its upstream. */
export type PullStrategy = "merge" | "rebase";

/** What `reconcilePull` answers with (GTC contract surface). */
export interface PullReconcileOutcome {
  state: "merged" | "rebased" | "handed_to_run" | "refused";
  error?: string;
  /** The new tip of the branch, for `merged` and `rebased`. */
  commit?: string;
  updatedPaths: string[];
  runId?: string;
  runTitle?: string;
}

/** The typed causes of a pull the UI words (GTC contract surface). */
export const PULL_ERRORS = {
  noBranch: "no branch is checked out",
  noUpstream: "no_upstream",
  upstreamGone: "upstream_gone",
  upstreamNotOnPrimaryRemote: "upstream_not_on_primary_remote",
  wouldOverwrite: "pull_would_overwrite",
  tipsMoved: "pull_tips_moved",
  pullInProgress: "pull_in_progress",
  mergeInProgress: "merge_in_progress",
  updateInProgress: "update_in_progress",
  pullRunActive: "pull_run_active",
  directGraduationActive: "direct graduation active",
  workStreamBusy: "work stream busy",
  unknownWorktree: "unknown_worktree",
  worktreeMissing: "worktree_missing",
  branchIsDefault: "branch_is_default",
  defaultRefMissing: "default_ref_missing",
  rebaseRewritesPublished: "rebase_rewrites_published",
  branchBelongsToWorkStream: "branch_belongs_to_work_stream",
} as const;

/** GTC-FR-QXHP: what an update from the default branch brings into one branch. */
export interface DefaultBranchUpdate {
  worktreePath: string;
  branch: string;
  defaultBranch: string;
  defaultRef: string;
  localTip: string;
  defaultTip: string;
  ahead: number;
  behind: number;
  /** GTC-FR-SOWR: the first fifty commits the branch lacks, newest first. */
  missingCommits: StreamUpdateCommit[];
  hasUpstream: boolean;
  /** GTC-FR-LLEC: false when a rebase would rewrite a published commit. */
  rebaseAllowed: boolean;
}

/**
 * One entry of the Git panel's branches section (GTC-FR-07). Deliberately
 * without a worktree association — that is `WorktreeContext`'s job.
 */
export interface GitBranch {
  name: string;
  kind: "local" | "remote";
  isCurrent: boolean;
}

export type CreateMode = "standalone" | "colocated";

/**
 * Layout preferences payload persisted via the `load_layout_preferences` /
 * `save_layout_preferences` channels (SNV-shell-navigation.md SNV-FR-08). A
 * loose, partial shape: the walking-skeleton frontend round-trips only the
 * main-window geometry fields, so every field is optional.
 *
 * IMPORTANT: `mainWindowOuterWidth` / `mainWindowOuterHeight` are persisted in
 * *logical* pixels. Tauri 2's `outerSize()` returns a `PhysicalSize` (raw device
 * pixels), so on a HiDPI display the value MUST be divided by the window's
 * scaleFactor before persisting; otherwise the window grows by scaleFactor on
 * every launch.
 */
/**
 * SNV-FR-08: the per-project layout payload of `"load layout preferences"` /
 * `"save layout preferences"`.
 *
 * Every field name here must match `LayoutPreferences` in
 * `src-tauri/src/layout.rs` byte-for-byte. The backend struct carries
 * `#[serde(default)]` and does not deny unknown fields, so a field named
 * differently on this side is not a deserialization error — it is silently
 * dropped on save and silently absent on load. Keeping the two in step is what
 * makes the round-trip real.
 *
 * All fields are optional: the backend returns `null` for a slot that was never
 * written, and a partial payload defaults the rest.
 */
export interface LayoutPreferences {
  /**
   * SNV-FR-34: the vertical panel's width as a fraction of the shell's inner
   * width — not a pixel count, so the panel keeps its proportion when the
   * window changes size (SNV-FR-35). Clamping lives in `state/panelLayout.ts`.
   */
  verticalPanelFraction?: number;
  verticalPanelSide?: "left" | "right";
  verticalPanelCollapsed?: boolean;
  verticalPanelHidden?: boolean;
  bottomPanelHeight?: number;
  bottomPanelCollapsed?: boolean;
  bottomPanelHidden?: boolean;
  /**
   * SNV-FR-08 / SNV-FR-46: which of Runs / Logs / Git / History the bottom
   * panel renders. Persisted per project so reopening a project returns to the
   * surface the author was last working in; absent means the Runs default
   * (RUN-FR-01).
   */
  bottomPanelSurface?: BottomSurface;

  // SNV-FR-08 / SNV-FR-12: main window outer dimensions (LOGICAL pixels) +
  // maximized state. The window's OS full-screen state is NOT here — it is
  // user-global, on the app-preferences record (SNV-FR-38 / GSS-FR-19).
  mainWindowOuterWidth?: number;
  mainWindowOuterHeight?: number;
  mainWindowMaximized?: boolean;

  /**
   * SNV-FR-08 / DDS-FR-PNXR: how each task's New Artifact tab is split between
   * its document column and its discussion column, keyed by task id.
   *
   * Here rather than on the task's own record because `draft.toml` is
   * committed content that travels with the task, and how one author has
   * arranged their columns is a view preference rather than part of what the
   * task says.
   */
  draftDiscussionRatios?: Record<string, string>;

  /**
   * SNV-FR-08 / DDS-FR-XQMF: whether each task's discussion column is hidden,
   * keyed by task id.
   *
   * Beside the ratio rather than inside it: hiding a column is not narrowing
   * it, and a task returned to must open on the arrangement it was left in.
   */
  draftDiscussionHidden?: Record<string, boolean>;

  /**
   * SNV-FR-08 / CMT-FR-30: how each file's Editor tab is split between its
   * document column and its discussion column, keyed by the file's
   * project-relative path.
   */
  fileDiscussionRatios?: Record<string, string>;

  /**
   * SNV-FR-08 / CMT-FR-30: whether each file's discussion column is hidden,
   * keyed by the file's project-relative path. A file with no entry shows it.
   */
  fileDiscussionHidden?: Record<string, boolean>;

  /**
   * SNV-FR-08 / PGV-FR-WQTB: whether each file shows in the page view of its
   * Editor tab, keyed by the file's project-relative path. Absent means off.
   */
  filePageView?: Record<string, boolean>;

  /**
   * SNV-FR-08 / EDT-FR-NGCW: whether the legend of the diagram overlays is
   * hidden — the syntax hints of the diagram editor overlay and the CALM
   * details panel share it (EDT-FR-MSCV). Absent means shown.
   */
  diagramLegendHidden?: boolean;

  /**
   * SNV-FR-RKWD / DTV-FR-QOCA: how each Document tab is split between its
   * document column and its discussion column, keyed by document id.
   */
  documentDiscussionRatios?: Record<string, string>;

  /**
   * SNV-FR-RKWD / DTV-FR-QOCA: whether each document's discussion column is
   * hidden, keyed by document id. A document with no entry shows it.
   */
  documentDiscussionHidden?: Record<string, boolean>;

  /**
   * SNV-FR-RKWD / OVW-FR-05: the vertical panel's active surface. Absent means
   * the Project panel.
   */
  verticalPanelSurface?: string | null;

  /** SNV-FR-RKWD / GIT-FR-SLKV: the Git panel section. Absent means Commits. */
  gitSection?: string | null;

  /** SNV-FR-RKWD / RUN-FR-10: the Runs panel section. Absent means graduation. */
  runsSection?: string | null;

  /** SNV-FR-RKWD / SMP-FR-JVCU: the values a new map session starts from. */
  mapView?: MapViewPreferences | null;

  /** SNV-FR-RKWD / DPN-FR-AREM: the Documents panel filter and folders. */
  documentsPanel?: DocumentsPanelPreferences | null;

  /**
   * DSH-FR-LQRT / DSD-FR-ZBAK / PRL-FR-TVLZ: the view of the Dashboard,
   * restored per project.
   */
  factoryView?: FactoryViewPreferences | null;
}

/** The saved view of the Dashboard. An absent field means the default. */
export interface FactoryViewPreferences {
  /** PRL-FR-YHJH: the selected component, or null for Program. */
  component?: string | null;
  /** WQU-FR-ZVNH: the work queue shows the features delivered outside the Factory. */
  showDeliveredOutside?: boolean | null;
  /** DSH-FR-LQRT: the messages up to this instant are behind the cut. */
  conversationCut?: string | null;
  /** DSH-FR-LKHX: the author saw the messages up to this instant. */
  conversationRead?: string | null;
  /** WQU-FR-PBWO: `who` or `order`. */
  queueView?: string | null;
  /** DSD-FR-ZBAK: the thing that the side shows. */
  side?: { kind: string; id: string | null } | null;
  /** DSD-FR-PXZR: the part of the width that the side takes. */
  sideShare?: number | null;
}

/** SMP-FR-JVCU: the saved Map view. An absent field means the map default. */
export interface MapViewPreferences {
  lens?: string | null;
  showDeps?: boolean | null;
  gapsOnly?: boolean | null;
  unplanned?: boolean | null;
  inspectorOpen?: boolean | null;
  discussionHidden?: boolean | null;
  /** MIV-FR-QVSU: the properties column of the issue view is hidden. */
  issuePropertiesHidden?: boolean | null;
  /** MIV-FR-QVSU: the discussion column of the issue view shows. */
  issueDiscussionShown?: boolean | null;
}

/**
 * DPN-FR-AREM: the Documents panel filter text and the folders the user
 * toggled, folder key to expanded. A folder with no entry starts expanded.
 */
export interface DocumentsPanelPreferences {
  filter: string;
  folders: Record<string, boolean>;
}

/** GSS-FR-WKST: one saved tab of the strip (TAB-FR-WQPN). */
export interface PersistedTab {
  id: string;
  kind: string;
  label: string;
  pinned: boolean;
  /** JSON the shell owns and validates on restore (TAB-FR-HRVA). */
  data: string;
  /** Scroll offsets of the tab, keyed by surface. */
  scroll: Record<string, number>;
}

/** GSS-FR-WKST: the saved tab strip of a project. */
export interface WorkspaceState {
  version: number;
  activeTab: string;
  tabs: PersistedTab[];
}

/**
 * Result of the `browse_for_folder` command (FSA-FR-01): either the user
 * cancelled (the bare string) or selected a path.
 */
export type BrowseResult = "cancelled" | { selected: { path: string } };
