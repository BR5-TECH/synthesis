// Search (SCC-search.md / SCH-search.md)
//
// Split out of one `types.ts` that had grown past four thousand lines.
// Every name is re-exported from `./index`, so `from "../types"` still
// resolves to the same set and no import site moved.

import { ArtifactType } from "./core";

// ---------------------------------------------------------------------------
// Search (SCC-search.md / SCH-search.md)
// ---------------------------------------------------------------------------

/**
 * SCC-FR-05: the three literal modes, which match the text of every file. The
 * Editor's Find panel offers these and no other (EFR-FR-CLZF).
 */
export type LiteralSearchMode = "literal_insensitive" | "smart_case" | "regex";

/**
 * SCC-FR-05 / SCC-FR-UYZW: what the query text means. Persisted user-global as
 * the search bar's active toggle (GSS-FR-21 / SCH-FR-13), and sent verbatim as
 * the dispatched search's `mode`. `semantic` ranks specifications, documents,
 * and tasks through the indexes.
 */
export type SearchMode = "semantic" | LiteralSearchMode;

/**
 * SCC-FR-11 / SCH-FR-18: how far the sweep runs. The overlay dispatches
 * `capped` so typing stays cheap; the Search results tab dispatches `full`.
 */
export type SearchScope = "capped" | "full";

/** SCC-FR-07: whether the file matched on its content or only on its path. */
export type SearchMatchKind = "content" | "name";

/**
 * SCC-FR-08 / SCC-FR-09: which group a hit renders under. `run` and `history`
 * are part of the contract and are never populated in v1, so the UI renders
 * them from the same shape without either ever arriving.
 */
export type SearchGroup =
  | "conversation"
  | "artifact"
  | "document"
  | "task"
  | "ticket"
  | "playbook"
  | "workstream"
  | "role"
  | "run"
  | "history"
  | "file";

/** Where an artifact is edited — what SCH-FR-09 routes a click by. */
export type SearchEditContext = "standalone" | "flow";

/** One matching file (SCC contract surface). At most one hit per file. */
export interface SearchHit {
  /** The ASC node id (ASC-FR-13) — the identity TAB-FR-04 compares. */
  id: string;
  name: string;
  path: string;
  /** Enumeration position; the ordering key SCH-FR-16 renders by (SCC-FR-10). */
  ordinal: number;
  group: SearchGroup;
  matchKind: SearchMatchKind;
  /** Artifact group only. */
  subtype?: ArtifactType;
  /** Artifact group only. */
  editContext?: SearchEditContext;
  /** Content matches only: 1-based line number of the first match. */
  line?: number;
  /**
   * Content matches only: the text of that line (SCC-FR-07), or the chunk text
   * of a semantic hit (SCC-FR-VXJL).
   */
  snippet?: string;
  /** Document group only: the document id (SCC-FR-UEDP). */
  documentId?: string;
  /** Task group only: the task id (SCC-FR-UDOH). */
  taskId?: string;
  /** Conversation group only (SCC-FR-YRGR): the message, who wrote it, when, and its topic. */
  commentId?: string;
  author?: string;
  at?: string;
  topic?: string;
}

/** Payload of the backend `"search results"` event (SCC-FR-19). */
export interface SearchResultsPayload {
  searchId: string;
  hits: SearchHit[];
}

/** Why a search ended (SCC contract surface). */
export type SearchEndReason =
  | "completed"
  | "capped"
  | "cancelled"
  | "superseded"
  | "failed";

/**
 * SCC-FR-WQTR: the state of a ticket index that cannot answer for all tickets.
 * The sync is not complete, or the last update failed.
 */
export interface TicketIndexGap {
  complete: boolean;
  failed: boolean;
  lastSuccessAt: string | null;
}

/** Payload of the backend `"search ended"` event (SCC-FR-13). */
export interface SearchEndedPayload {
  searchId: string;
  reason: SearchEndReason;
  /** SCC-FR-WQTR: present only when the ticket index has a gap. */
  ticketIndex?: TicketIndexGap;
}

/** The ticket search of the open project (TIX-ticket-index.md). */
export interface TicketSearchState {
  enabled: boolean;
  ticketCount: number;
  lastSuccessAt: string | null;
  complete: boolean;
  lastError: { code: string; message: string } | null;
  updating: boolean;
}

/**
 * DRS-FR-42: payload of `"task prompt changed"` — the content of one task's
 * prompt file changed on disk, whoever wrote it.
 */
export interface TaskPromptChangedPayload {
  taskId: string;
  /** RFC 3339 UTC — the prompt file's new modification time. */
  promptActivityAt: string;
}

