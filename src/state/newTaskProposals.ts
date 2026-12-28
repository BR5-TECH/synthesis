/**
 * The new-task proposals of each task's decomposition
 * (`DCR-task-change-review.md` DCR-FR-RDLK, DCR-FR-KNDA).
 *
 * A module-level store, for the reason `taskProposals.ts` is one: the shell
 * hears `"new task proposals changed"` for every task (DCR-FR-QQLE), and the
 * cards in a discussion column read from here. One reading per task, kept
 * current from the event.
 */
import { useEffect, useSyncExternalStore } from "react";

import { listNewTaskProposals } from "../api";
import { logWarn } from "../logging";
import type { NewTaskProposal, NewTaskProposalsChangedPayload } from "../types";

type Reading = "unread" | "asking" | "read" | "failed";

let byTask: ReadonlyMap<string, readonly NewTaskProposal[]> = new Map();
const status = new Map<string, Reading>();
/** Tasks whose decomposition the author confirmed in this session. */
const confirmed = new Set<string>();
/** Proposals an event changed while a reading was in flight; the event wins. */
const touched = new Map<string, Set<string>>();
let generation = 0;
const listeners = new Set<() => void>();

let version = 0;

function notify(): void {
  version += 1;
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Newest first, as the backend lists them (DCP-FR-ZDSP). */
function sorted(list: readonly NewTaskProposal[]): NewTaskProposal[] {
  return [...list].sort((a, b) =>
    b.createdAt === a.createdAt ? b.id.localeCompare(a.id) : b.createdAt.localeCompare(a.createdAt),
  );
}

/** DCR-FR-RDLK: take the task's one reading, where none is taken or one failed. */
export function ensureNewTasksLoaded(taskId: string): void {
  const now = status.get(taskId) ?? "unread";
  if (now === "asking" || now === "read") return;
  status.set(taskId, "asking");
  touched.set(taskId, new Set());
  const asked = generation;
  void listNewTaskProposals(taskId).then(
    (list) => {
      if (asked !== generation) return;
      // An event newer than the reading keeps its proposal.
      const newer = touched.get(taskId) ?? new Set<string>();
      const held = (byTask.get(taskId) ?? []).filter((p) => newer.has(p.id));
      const merged = [...list.filter((p) => !newer.has(p.id)), ...held];
      touched.delete(taskId);
      const next = new Map(byTask);
      next.set(taskId, sorted(merged));
      byTask = next;
      status.set(taskId, "read");
      notify();
    },
    (error: unknown) => {
      if (asked !== generation) return;
      status.set(taskId, "failed");
      logWarn(["frontend"], "new task proposals could not be read", {
        taskId,
        error: String(error),
      });
      notify();
    },
  );
}

/** DCR-FR-RDLK: fold one event into the reading. */
export function noteNewTaskChanged(payload: NewTaskProposalsChangedPayload): void {
  if (payload.cause === "confirmed") {
    confirmed.add(payload.taskId);
    notify();
    return;
  }
  const proposal = payload.proposal;
  if (!proposal) return;
  touched.get(payload.taskId)?.add(proposal.id);
  const current = byTask.get(payload.taskId) ?? [];
  const next = new Map(byTask);
  next.set(payload.taskId, sorted([...current.filter((p) => p.id !== proposal.id), proposal]));
  byTask = next;
  notify();
}

/** One proposal as the store holds it, wherever its task is. */
export function newTaskProposalById(proposalId: string): NewTaskProposal | undefined {
  for (const list of byTask.values()) {
    const found = list.find((p) => p.id === proposalId);
    if (found) return found;
  }
  return undefined;
}

/** Whether the author confirmed this task's decomposition in this session. */
export function decompositionConfirmed(taskId: string): boolean {
  return confirmed.has(taskId);
}

/** Tests and the content-root reset (DCR-FR-33 terms). */
export function resetNewTaskProposals(): void {
  byTask = new Map();
  status.clear();
  confirmed.clear();
  touched.clear();
  generation += 1;
  notify();
}

/** The task's proposals, newest first, and whether its reading answered. */
export function useNewTaskProposals(taskId: string | null): {
  proposals: readonly NewTaskProposal[];
  read: boolean;
} {
  useEffect(() => {
    if (taskId) ensureNewTasksLoaded(taskId);
  }, [taskId]);
  const proposals = useSyncExternalStore(subscribe, () =>
    taskId ? (byTask.get(taskId) ?? EMPTY) : EMPTY,
  );
  const read = useSyncExternalStore(subscribe, () =>
    taskId ? status.get(taskId) === "read" : false,
  );
  return { proposals, read };
}

/** Re-render on any change, for a component that reads by proposal id. */
export function useNewTaskStore(): number {
  return useSyncExternalStore(subscribe, () => version);
}

const EMPTY: readonly NewTaskProposal[] = [];
