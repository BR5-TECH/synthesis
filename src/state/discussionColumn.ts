/**
 * How a tab is split between its document column and its discussion column
 * (`DDS-draft-discussion.md` DDS-FR-PNXR, DDS-FR-XQMF). The New Artifact tab
 * keeps one split per draft, the Editor tab one per file
 * (`CMT-comments.md` CMT-FR-30), and the Document tab one per document
 * (`DTV-document-text-viewer.md` DTV-FR-QOCA).
 *
 * A module-level store rather than tab state: the split is about *the author's
 * place in a draft or a file*, and it must survive the tab being backgrounded,
 * another tab being read, and this tab being returned to. Tab state is thrown
 * away by the first of those.
 *
 * The ratio and the hidden state are persisted. Whether the head of a long
 * discussion was expanded is about this sitting, and is not.
 */
import { useCallback, useSyncExternalStore } from "react";

import {
  DEFAULT_RATIO,
  parseRatio,
  serialiseRatio,
  type SplitRatio,
} from "../components/DraftDiscussion/ratio";
import { logDebug, logWarn } from "../logging";
import type { LayoutPreferences } from "../types";
import {
  loadLayoutPreferences,
  patchLayoutPreferences,
} from "./layoutPreferences";

/** What one column holds that the discussion itself does not. */
export interface DiscussionColumnState {
  ratio: SplitRatio;
  /**
   * DDS-FR-XQMF: the discussion column is hidden, so the document column takes
   * the tab's full width.
   *
   * Separate from the ratio because hiding is not narrowing: the narrowest
   * either column is dragged to is one that can still be read, and a document
   * being read rather than discussed wants the whole window.
   */
  hidden: boolean;
  /** DDS-FR-CLBK: the collapsed head of a long discussion has been expanded. */
  historyExpanded: boolean;
}

/**
 * Which column a state belongs to. A draft and a file are two kinds of key, so
 * the kind is part of the key and a draft id never names a file's column.
 */
export type ColumnKey =
  | `draft:${string}`
  | `file:${string}`
  | `change:${string}`
  | `map:${string}`
  | `document:${string}`
  | `factory:${string}`;

export function draftColumn(draftId: string): ColumnKey {
  return `draft:${draftId}`;
}

/**
 * DDS-FR-POJC: a change workspace's column, keyed by its stream and its change
 * name. Its split is kept for the session alone: the layout record holds the
 * splits of drafts and files only.
 */
export function changeColumn(streamId: string, change: string): ColumnKey {
  return `change:${streamId}:${change}`;
}

/**
 * SMP-FR-WNLR: the Discussion column of the Map tab. The Map session holds its
 * split (SMP-FR-AUFA), so this store keeps only what the shared column reads
 * of its own, and the layout record keeps nothing of it.
 */
export const MAP_COLUMN: ColumnKey = "map:discussion";

/** CMT-FR-30: a file's column is keyed by its project-relative path. */
export function fileColumn(path: string): ColumnKey {
  return `file:${path}`;
}

/**
 * RMP-FR-OHTM: the discussion column of one Factory tab. Its split is kept for
 * the session alone.
 */
export function factoryColumn(tabKey: string): ColumnKey {
  return `factory:${tabKey}`;
}

/**
 * FFL-FR-OOPM / FFL-FR-GXXV / FRG-FR-NAOG: the split and the hidden state of
 * the Factory discussion column of one surface kind. Each surface of a kind
 * shares them, and they are restored per project.
 */
export function factoryKindColumn(surface: string): ColumnKey {
  return `factory:${FACTORY_KIND}${surface}`;
}

/** The part of a Factory key that marks the split of a surface kind. */
const FACTORY_KIND = "kind:";
/** The prefix of a stored Factory entry among the document entries. */
const FACTORY_STORED = `factory:${FACTORY_KIND}`;

/** DTV-FR-JPNW: the discussion column of one Document tab. */
export function documentColumn(documentId: string): ColumnKey {
  return `document:${documentId}`;
}

const INITIAL: DiscussionColumnState = {
  ratio: DEFAULT_RATIO,
  hidden: false,
  historyExpanded: false,
};

let states: ReadonlyMap<ColumnKey, DiscussionColumnState> = new Map();
const listeners = new Set<() => void>();
/** The project the persisted splits belong to, so a switch cannot reuse them. */
let projectKey: string | null = null;

function emit(): void {
  listeners.forEach((l) => l());
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** One column's state, defaulted until something has been set on it. */
export function discussionColumnState(key: ColumnKey): DiscussionColumnState {
  return states.get(key) ?? INITIAL;
}

/** Write the change, and say whether it changed anything. */
function update(key: ColumnKey, change: Partial<DiscussionColumnState>): boolean {
  const held = discussionColumnState(key);
  const next = { ...held, ...change };
  // A no-op write would still notify, and every subscriber would re-render for
  // nothing.
  if (
    next.ratio === held.ratio &&
    next.hidden === held.hidden &&
    next.historyExpanded === held.historyExpanded
  ) {
    return false;
  }
  const map = new Map(states);
  map.set(key, next);
  states = map;
  emit();
  return true;
}

/** DDS-FR-PNXR: how this column's tab is split, restored per draft and per file. */
export function setColumnRatio(key: ColumnKey, ratio: SplitRatio): void {
  // A write that changes nothing is not stored: a reveal that finds the column
  // already shown must not touch the layout record.
  if (!update(key, { ratio })) return;
  persist(key, { ratio: serialiseRatio(ratio) });
  logDebug(["frontend"], "the split of a discussion column changed", {
    column: key,
    ratio: serialiseRatio(ratio),
  });
}

/** DDS-FR-XQMF: whether this discussion column is hidden. */
export function setColumnHidden(key: ColumnKey, hidden: boolean): void {
  if (!update(key, { hidden })) return;
  persist(key, { hidden });
  logDebug(["frontend"], "a discussion column was hidden or shown", {
    column: key,
    hidden,
  });
}

/** DDS-FR-CLBK: show the messages above the viewport, in place. */
export function expandColumnHistory(key: ColumnKey): void {
  update(key, { historyExpanded: true });
}

/** Where a key's entries are stored, and the id they are stored under. */
function storedAs(key: ColumnKey): {
  id: string;
  ratios: "draftDiscussionRatios" | "fileDiscussionRatios" | "documentDiscussionRatios";
  hidden: "draftDiscussionHidden" | "fileDiscussionHidden" | "documentDiscussionHidden";
} {
  if (key.startsWith("draft:")) {
    return {
      id: key.slice("draft:".length),
      ratios: "draftDiscussionRatios",
      hidden: "draftDiscussionHidden",
    };
  }
  // FFL-FR-OOPM: the split of a Factory surface kind is stored beside the
  // documents, under its whole key, so no document id is read as one.
  if (key.startsWith(FACTORY_STORED)) {
    return {
      id: key,
      ratios: "documentDiscussionRatios",
      hidden: "documentDiscussionHidden",
    };
  }
  // DTV-FR-QOCA: a Document tab's column is stored by document id, apart from
  // the files.
  if (key.startsWith("document:")) {
    return {
      id: key.slice("document:".length),
      ratios: "documentDiscussionRatios",
      hidden: "documentDiscussionHidden",
    };
  }
  return {
    id: key.slice("file:".length),
    ratios: "fileDiscussionRatios",
    hidden: "fileDiscussionHidden",
  };
}

/**
 * An earlier build stored a Document tab's column in the file fields, under
 * the id `ent:<document id>`. No restore reads those entries, so they are
 * removed.
 */
const STALE_DOCUMENT_PREFIX = "ent:";

function withoutStale<T>(entries: Record<string, T> | undefined): Record<string, T> | undefined {
  if (!entries) return entries;
  return Object.fromEntries(
    Object.entries(entries).filter(([id]) => !id.startsWith(STALE_DOCUMENT_PREFIX)),
  );
}

function hasStale(entries: Record<string, unknown> | undefined): boolean {
  return Object.keys(entries ?? {}).some((id) => id.startsWith(STALE_DOCUMENT_PREFIX));
}

/** Remove the stale entries of DTV-FR-QOCA from the file fields, in one patch. */
function dropStaleDocumentEntries(project: string): void {
  void patchLayoutPreferences(project, (base) => {
    const patch: Partial<LayoutPreferences> = {};
    if (hasStale(base.fileDiscussionRatios)) {
      patch.fileDiscussionRatios = withoutStale(base.fileDiscussionRatios);
    }
    if (hasStale(base.fileDiscussionHidden)) {
      patch.fileDiscussionHidden = withoutStale(base.fileDiscussionHidden);
    }
    return patch;
  }).then(
    () => {
      logDebug(["frontend"], "removed stale document entries from the file column fields");
    },
    (error: unknown) => {
      logWarn(["frontend"], "stale document entries of the file column fields were not removed", {
        error: error instanceof Error ? error.name : typeof error,
      });
    },
  );
}

/**
 * Write one column's entry into the record, keeping every other column's.
 *
 * The entry is folded in **inside** the patch rather than before it, against
 * the record as it stands at that moment. A map built here from a copy read
 * earlier would replace the stored map wholesale, so hiding one column would
 * drop the split another column was left at — the two writes are separate but
 * the field they share is one.
 */
function persist(key: ColumnKey, entry: { ratio?: string; hidden?: boolean }): void {
  if (projectKey === null || key.startsWith("change:") || key.startsWith("map:")) return;
  // FFL-FR-OOPM: a Factory column is kept per surface kind. The column of one
  // Factory tab keeps its rail alone, which is never stored.
  if (key.startsWith("factory:") && !key.startsWith(FACTORY_STORED)) return;
  const project = projectKey;
  const at = storedAs(key);
  void patchLayoutPreferences(project, (base) => {
    const patch: Partial<LayoutPreferences> = {};
    if (entry.ratio !== undefined) {
      patch[at.ratios] = { ...(base[at.ratios] ?? {}), [at.id]: entry.ratio };
    }
    if (entry.hidden !== undefined) {
      patch[at.hidden] = { ...(base[at.hidden] ?? {}), [at.id]: entry.hidden };
    }
    return patch;
  }).catch((error: unknown) => {
    // A preference that could not be persisted is still the arrangement on
    // screen. The author is not told, because there is nothing they would do
    // about it and what they just chose is exactly what they are looking at.
    logWarn(["frontend"], "the split of a discussion column was not stored", {
      column: key,
      error: String(error),
    });
  });
}

/**
 * DDS-FR-PNXR / DDS-FR-XQMF / CMT-FR-30 / DTV-FR-QOCA: restore one project's
 * per-draft, per-file, and per-document column preferences.
 *
 * Called when a project opens. A column with nothing stored keeps the
 * defaults, and a stored value this build does not recognise is ignored rather
 * than refused — a preset added later must not break a session that reads it.
 */
export async function restoreDiscussionColumns(key: string): Promise<void> {
  projectKey = key;
  const prefs = await loadLayoutPreferences(key);
  // Another project opened while this one read its record: what was read is
  // not this session's any more.
  if (projectKey !== key) return;
  const map = new Map(states);
  let restored = 0;
  const restore = (
    ratios: Record<string, string> | undefined,
    hidden: Record<string, boolean> | undefined,
    keyOf: (id: string) => ColumnKey,
  ) => {
    // A column the author arranged while the record was read keeps what they
    // chose: the stored value is older than that choice.
    for (const [id, raw] of Object.entries(ratios ?? {})) {
      const ratio = parseRatio(raw);
      if (ratio === null || states.has(keyOf(id))) continue;
      map.set(keyOf(id), { ...(map.get(keyOf(id)) ?? INITIAL), ratio });
      restored += 1;
    }
    for (const [id, value] of Object.entries(hidden ?? {})) {
      if (typeof value !== "boolean" || states.has(keyOf(id))) continue;
      map.set(keyOf(id), { ...(map.get(keyOf(id)) ?? INITIAL), hidden: value });
      restored += 1;
    }
  };
  restore(prefs.draftDiscussionRatios, prefs.draftDiscussionHidden, draftColumn);
  restore(
    withoutStale(prefs.fileDiscussionRatios),
    withoutStale(prefs.fileDiscussionHidden),
    fileColumn,
  );
  const documents = splitFactoryEntries(prefs.documentDiscussionRatios);
  const documentsHidden = splitFactoryEntries(prefs.documentDiscussionHidden);
  restore(documents.own, documentsHidden.own, documentColumn);
  // FFL-FR-OOPM / FRG-FR-NAOG: the Factory entries hold their whole key.
  restore(documents.factory, documentsHidden.factory, (id) => id as ColumnKey);
  if (hasStale(prefs.fileDiscussionRatios) || hasStale(prefs.fileDiscussionHidden)) {
    dropStaleDocumentEntries(key);
  }
  if (restored === 0) return;
  states = map;
  logDebug(["frontend"], "restored the discussion column splits of a project", {
    entries: restored,
  });
  emit();
}

/** FFL-FR-OOPM: the stored entries of the documents and of the Factory kinds, apart. */
function splitFactoryEntries<T>(entries: Record<string, T> | undefined): {
  own: Record<string, T>;
  factory: Record<string, T>;
} {
  const own: Record<string, T> = {};
  const factory: Record<string, T> = {};
  for (const [id, value] of Object.entries(entries ?? {})) {
    if (id.startsWith(FACTORY_STORED)) factory[id] = value;
    else own[id] = value;
  }
  return { own, factory };
}

/**
 * DDS-FR-WTNQ: what the author chose in one column's rail. It is held in
 * memory alone, apart from the split and the hidden state, so the layout
 * record never holds it and a restore of that record never treats it as an
 * arrangement of the author.
 */
export interface DiscussionRailState {
  /** The discussion the column shows, or `null` for its default. */
  selectedThreadId: string | null;
  /** The opening composer of a new discussion is open. */
  composing: boolean;
  /** CMT-FR-17: the resolved disclosure is expanded. */
  showResolved: boolean;
}

const RAIL_INITIAL: DiscussionRailState = {
  selectedThreadId: null,
  composing: false,
  showResolved: false,
};

let rails: ReadonlyMap<ColumnKey, DiscussionRailState> = new Map();

/** DDS-FR-WTNQ: one column's rail state, defaulted until something is set. */
export function discussionRailState(key: ColumnKey): DiscussionRailState {
  return rails.get(key) ?? RAIL_INITIAL;
}

/** DDS-FR-WTNQ: keep what the author chose in one column's rail. */
export function patchDiscussionRail(key: ColumnKey, change: Partial<DiscussionRailState>): void {
  const held = discussionRailState(key);
  const next = { ...held, ...change };
  if (
    next.selectedThreadId === held.selectedThreadId &&
    next.composing === held.composing &&
    next.showResolved === held.showResolved
  ) {
    return;
  }
  const map = new Map(rails);
  map.set(key, next);
  rails = map;
  // Ids and flags alone: no text of a discussion.
  logDebug(["frontend"], "the rail of a discussion column changed", {
    column: key,
    selectedThreadId: next.selectedThreadId ?? "",
    composing: next.composing,
    showResolved: next.showResolved,
  });
  emit();
}

/** DDS-FR-WTNQ: one column's rail state, in React. */
export function useDiscussionRail(key: ColumnKey): DiscussionRailState {
  return useSyncExternalStore(
    subscribe,
    () => discussionRailState(key),
    () => discussionRailState(key),
  );
}

/**
 * DDS-FR-WTNQ: the discussion a host's column shows, and a stable setter for
 * it. A host that remounts on a tab switch finds the discussion it showed.
 */
export function useRailSelection(
  key: ColumnKey,
): [string | null, (threadId: string | null) => void] {
  const selected = useDiscussionRail(key).selectedThreadId;
  const select = useCallback(
    (threadId: string | null) => patchDiscussionRail(key, { selectedThreadId: threadId }),
    [key],
  );
  return [selected, select];
}

/** One column's state, in React. */
export function useDiscussionColumn(key: ColumnKey): DiscussionColumnState {
  return useSyncExternalStore(
    subscribe,
    () => discussionColumnState(key),
    () => discussionColumnState(key),
  );
}

/**
 * DCR-FR-33, DDS-FR-WTNQ: everything here belongs to the project it was read in, and is
 * discarded when the project closes or the active worktree changes.
 */
export function resetDiscussionColumns(): void {
  states = new Map();
  rails = new Map();
  projectKey = null;
  emit();
}
