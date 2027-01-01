// Two versions of one thing (CFR-synthesis-conflicts.md)
//
// The shapes of the conflicts of the `synthesis` branch, as the backend
// serializes them (`src-tauri/src/synthesis_store/conflicts/`).
// Re-exported from `./index`, so `from "../types"` resolves them.

export type ConflictUnitKind = "plan" | "task" | "setting" | "agent" | "note" | "file_type" | "hld" | "other";

export type ConflictPieceKind = "value" | "text" | "place" | "presence" | "links" | "image" | "edits" | "file";

export interface ConflictUnit {
  kind: ConflictUnitKind;
  /** The id of a task, a note, or an agent. */
  id?: string;
  /** The name for a person. Empty where the thing has none. */
  name: string;
  path: string;
}

export interface ConflictPiece {
  kind: ConflictPieceKind;
  key: string[];
  /** A passage: the whole text, and its lines there. */
  passage?: { text: string; span: { start: number; len: number } };
}

export interface ConflictVersion {
  /** Null for a side that does not have the thing. */
  value: unknown;
  by: string;
  you: boolean;
  /** RFC 3339 UTC. */
  at: string;
  commit?: string;
}

export type ConflictUse = "in_use" | "waiting" | "text";

export interface ConflictSuggestion {
  use?: ConflictUse;
  text?: string;
  question?: string;
  reason: string;
}

export interface Conflict {
  id: string;
  unit: ConflictUnit;
  piece: ConflictPiece;
  before: unknown;
  inUse: ConflictVersion;
  waiting: ConflictVersion;
  /** False while the value in use is on this computer alone. */
  shared: boolean;
  /** CFR-FR-SEBT: the task has other edits that are not shared, so a decision stays here. */
  held?: boolean;
  suggestion?: ConflictSuggestion;
  decision?: { use: ConflictUse; text?: string; at: string; value: unknown };
}

export interface ConflictNotice {
  id: string;
  unit: ConflictUnit;
  piece: ConflictPiece;
  was: ConflictVersion;
  now: ConflictVersion;
}

export interface ConflictPlanEntry {
  id: string;
  kind: "milestone" | "epic" | "feature" | "task" | "defect";
  name: string;
  parentId?: string;
  due?: string;
}

export interface ConflictList {
  conflicts: Conflict[];
  notices: ConflictNotice[];
  /** Changes of the last join that fitted. */
  joined: number;
  plan: ConflictPlanEntry[];
}

export interface ConflictDecision {
  id: string;
  use: ConflictUse;
  text?: string;
  /** CFR-FR-IERM: the value in use that the author saw. */
  seen: unknown;
}

export interface ConflictOutcome {
  list: ConflictList;
  renewed: string[];
  refused: { id: string; reason: string }[];
}
