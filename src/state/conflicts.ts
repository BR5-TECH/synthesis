/**
 * The conflicts of the project (`CFP-conflict-panel.md`), outside React, because
 * the side of the Dashboard, the tab, the card in the conversation, and the status
 * control show one list (CFP-FR-GDMT).
 */
import { useSyncExternalStore } from "react";

import {
  closeSynthesisConflicts,
  decideSynthesisConflicts,
  listSynthesisConflicts,
  undoSynthesisConflict,
} from "../api";
import { onSynthesisConflictsChanged } from "../events";
import { logInfo, logWarn } from "../logging";
import type { Conflict, ConflictDecision, ConflictList, ConflictOutcome } from "../types";

export interface ConflictsView {
  /** Null until the first read answers. */
  list: ConflictList | null;
  failed: boolean;
  /** The one open row, or null where the author closed it. */
  openId: string | null;
  /** The conflicts whose answer is on its way. */
  busy: ReadonlySet<string>;
  /** CFP-FR-UFXZ: rows whose value changed in the meantime. */
  renewed: ReadonlySet<string>;
  /** CFP-FR-JMXC: why an answer was refused, by row. */
  refused: ReadonlyMap<string, string>;
  /** What the last answer did, for the live region. */
  said: string;
  /** Counts the moves to another row, so the panel can move the focus. */
  moved: number;
}

const EMPTY: ConflictsView = {
  list: null,
  failed: false,
  openId: null,
  busy: new Set(),
  renewed: new Set(),
  refused: new Map(),
  said: "",
  moved: 0,
};

let view: ConflictsView = EMPTY;
/** The author closed the open row, so no row opens on its own. */
let isLeftClosed = false;
const listeners = new Set<() => void>();
let stop: (() => void) | null = null;
let reads = 0;
/** The author opened the panel, and it has not taken the focus yet. */
let isFocusAsked = false;
/** Counts the events of the backend, so that an act sees one that came while it ran. */
let events = 0;
/** Counts the projects of this window: an answer about the last project is dropped. */
let project = 0;

function set(next: Partial<ConflictsView>): void {
  view = { ...view, ...next };
  listeners.forEach((listener) => listener());
}

export const isOpen = (conflict: Conflict): boolean => !conflict.decision;

const firstOpen = (list: ConflictList | null) => list?.conflicts.find(isOpen)?.id ?? null;

/** Take a list. The open row stays while its conflict is open. */
function take(list: ConflictList): void {
  const still = list.conflicts.some((c) => c.id === view.openId && isOpen(c));
  set({ list, failed: false, openId: still ? view.openId : isLeftClosed ? null : firstOpen(list) });
}

/** Read the list again. An answer that a newer read or an act overtook is dropped. */
export async function refreshConflicts(): Promise<void> {
  const at = ++reads;
  try {
    const list = await listSynthesisConflicts();
    if (at === reads) take(list);
  } catch {
    if (at !== reads) return;
    set({ failed: true });
    logWarn(["frontend", "backend"], "the conflicts could not be read", {});
  }
}

function start(): void {
  let live = true;
  const unlisten = onSynthesisConflictsChanged(() => {
    events += 1;
    void refreshConflicts();
  });
  void refreshConflicts();
  stop = () => {
    if (!live) return;
    live = false;
    void unlisten.then((fn) => fn()).catch(() => undefined);
  };
}

function subscribe(listener: () => void): () => void {
  if (listeners.size === 0) start();
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0) {
      stop?.();
      stop = null;
    }
  };
}

const read = () => view;

export function useConflicts(): ConflictsView {
  return useSyncExternalStore(subscribe, read, read);
}

/** Show one row, or none. */
export function openConflict(id: string | null): void {
  isLeftClosed = id === null;
  set({ openId: id, moved: view.moved + 1 });
}

/** CFP-FR-OJZC: the author opens the panel, so the focus goes into it. */
export function askConflictFocus(): void {
  isFocusAsked = true;
  isLeftClosed = false;
  set({ moved: view.moved + 1, openId: view.openId ?? firstOpen(view.list) });
}

export const isConflictFocusAsked = (): boolean => isFocusAsked;

export function endConflictFocus(): void {
  isFocusAsked = false;
}

const without = (all: ReadonlySet<string>, ids: string[]) => new Set([...all].filter((id) => !ids.includes(id)));

async function act(ids: string[], kind: string, call: () => Promise<ConflictOutcome>, done: string): Promise<boolean> {
  if (ids.length === 0 || ids.some((id) => view.busy.has(id))) return false;
  const at = project;
  // CFP-FR-DBKE: kinds alone, with no name and no value.
  const kinds = [...new Set((view.list?.conflicts ?? []).filter((c) => ids.includes(c.id)).map((c) => `${c.unit.kind}/${c.piece.kind}`))].join(" ");
  const eventsBefore = events;
  // Another answer can end while this one runs, so each read is of the present view.
  const others = () => new Map([...view.refused].filter(([id]) => !ids.includes(id)));
  set({ busy: new Set([...view.busy, ...ids]), renewed: without(view.renewed, ids), refused: others() });
  try {
    const outcome = await call();
    if (at !== project) return true;
    reads += 1;
    const refused = others();
    outcome.refused.forEach(({ id, reason }) => refused.set(id, reason));
    const { conflicts } = outcome.list;
    const decided = conflicts.filter((c) => c.decision).length;
    const stays = [...outcome.renewed, ...outcome.refused.map((r) => r.id)];
    isLeftClosed = false;
    set({
      busy: without(view.busy, ids),
      renewed: new Set([...view.renewed, ...outcome.renewed]),
      refused,
      openId: stays[0] ?? (kind === "undo" ? ids[0] : null),
      said: stays.length > 0 ? "The answer was not saved. The row says why." : `${done} ${decided} of ${conflicts.length} decided.`,
      moved: view.moved + 1,
    });
    take(outcome.list);
    // The list of the answer can be older than the change that the event told.
    if (events !== eventsBefore) void refreshConflicts();
    logInfo(["frontend"], "conflicts answered", {
      act: kind,
      kinds,
      count: ids.length,
      renewed: outcome.renewed.length,
      refused: outcome.refused.length,
    });
    return stays.length === 0;
  } catch (e) {
    if (at !== project) return false;
    const reason = typeof e === "string" ? e : "conflict_write_failed";
    const refused = others();
    ids.forEach((id) => refused.set(id, reason));
    set({ busy: without(view.busy, ids), refused, said: "The answer was not saved. The row says why." });
    logWarn(["frontend", "backend"], "a conflict was not answered", { act: kind, kinds });
    return false;
  }
}

/** CFR-FR-QECI: save answers. Each one names the value that the author sees. */
export function decideConflicts(answers: { conflict: Conflict; use: ConflictDecision["use"]; text?: string }[]): Promise<boolean> {
  const decisions = answers.map(({ conflict, use, text }) => ({ id: conflict.id, use, text, seen: conflict.inUse.value }));
  const done = answers.length === 1 ? "Saved." : `${answers.length} answers saved.`;
  return act(answers.map((a) => a.conflict.id), "decide", () => decideSynthesisConflicts(decisions), done);
}

export function undoConflict(id: string): Promise<boolean> {
  return act([id], "undo", () => undoSynthesisConflict(id), "The answer was taken back.");
}

/** CFR-FR-CNKG: remove the decided rows and the notices. */
export async function closeConflicts(): Promise<void> {
  const at = project;
  try {
    const list = await closeSynthesisConflicts();
    if (at !== project) return;
    reads += 1;
    take(list);
  } catch {
    logWarn(["frontend", "backend"], "the decided conflicts could not be closed", {});
  }
}

/** CFP-FR-PUSD: the open conflicts that have an answer of the agent which one click can
 * save. The edits of an implemented task become a task of their own, by their own button. */
export const answered = (list: ConflictList | null): Conflict[] =>
  (list?.conflicts ?? []).filter(
    (c) => isOpen(c) && c.suggestion?.use !== undefined && (c.piece.kind !== "edits" || c.suggestion.use === "in_use"),
  );

/** Save every answer of the agent. */
export function takeAnswersOfAgent(): Promise<boolean> {
  return decideConflicts(
    answered(view.list).map((conflict) => ({
      conflict,
      use: conflict.suggestion?.use ?? "in_use",
      text: conflict.suggestion?.text,
    })),
  );
}

/** Another project opened in this window: its list is not the one of the last project. */
export function forgetConflicts(): void {
  project += 1;
  reads += 1;
  isLeftClosed = false;
  set({ ...EMPTY, moved: view.moved });
  if (listeners.size > 0) void refreshConflicts();
}

/** Forget everything. Tests only. */
export function resetConflictsForTest(): void {
  stop?.();
  stop = null;
  listeners.clear();
  view = EMPTY;
  isLeftClosed = false;
  isFocusAsked = false;
  events = 0;
  reads += 1;
}
