/**
 * The shapes of the brief (`FBR-factory-brief.md`), as the backend serializes
 * them. A part whose source could not be read is null (FBR-FR-UENR).
 */
import type { ExternalWait, FactoryItemStatus, FactoryLatestRun, FactoryRoleSlot, InboxItem, ShelfEntry } from "./factory";
import type { MaintainerAction } from "./maintainer";

/** FBR-FR-UPPV: what an item waits for in the end. */
export type RootBlocker =
  | { kind: "item"; itemId: string; status: FactoryItemStatus }
  | ({ kind: "external" } & ExternalWait)
  | { kind: "tracker_status"; itemId: string };

export interface BriefChange {
  itemId: string;
  /** Null for an item that entered the plan. */
  before: FactoryItemStatus | null;
  after: FactoryItemStatus;
  at: string;
}

/** FBR-FR-PBHB. */
export interface BriefNext {
  itemId: string;
  reason: "start" | "go" | "plan";
  inFocus: boolean;
}

/** FBR-FR-RGAH: a commit of the default branch that no task made. */
export interface OutsideMerge {
  commit: string;
  title: string;
  at: string;
  pullRequest: number | null;
  featureIds: string[];
}

export interface BriefReminders {
  unplanned: number;
  changedSincePlanned: number;
  offHldSpecifications: number;
  changeSets: { itemId: string; count: number }[];
  notes: { runId: string; noteId: string; itemId: string }[];
  shelfDue: ShelfEntry[];
  /** FBR-FR-MWKJ: the delivered features whose ticket is open. Absent from an older backend. */
  featuresToClose?: string[];
}

export interface FocusProposal {
  id: string;
  text: string;
  itemIds: string[];
  agentId: string;
  commentRef: string;
  at: string;
}

/** FBR-FR-BJEJ: what `set_factory_focus` takes. */
export interface FactoryFocus {
  text: string;
  itemIds: string[];
}

export interface FactoryBrief {
  since: string;
  focus: { text: string; items: { itemId: string; finished: boolean }[] } | null;
  focusProposal: FocusProposal | null;
  changed: BriefChange[] | null;
  running: { itemId: string; latestRun: FactoryLatestRun | null }[];
  waits: { counts: { blocks_work: number; approvals: number; merges: number }; first: InboxItem[] };
  stuck: { itemId: string; root: RootBlocker }[];
  next: BriefNext[];
  outside: OutsideMerge[] | null;
  /** FBR-FR-VNVS: newest first. Absent from an older backend's answer. */
  maintainer?: MaintainerAction[] | null;
  reminders: BriefReminders | null;
  /** FBR-FR-KWYU: the unset role slots, each with the agent that answers now. */
  setup: { slot: FactoryRoleSlot; agentId: string | null }[];
}
