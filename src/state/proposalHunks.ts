/**
 * The changes one proposal holds, and where each lands in the prompt as it
 * stands (`DCR-draft-change-review.md` DCR-FR-05, DCR-FR-08).
 *
 * A module-level store rather than component state, for the reason DCR-FR-08
 * gives: the hunks are read when the tab opens on a draft that holds a proposal
 * and re-read when the backend reports one changed — never on a render. A store
 * is what lets both of those be one read that every reader shares.
 *
 * What is held here is the proposal's *text*, which is why it is separate from
 * `draftProposals.ts`: that store lists records and never reads a document, so a
 * draft carrying a long history of proposals costs a tab nothing on open.
 */
import { useSyncExternalStore } from "react";

import {
  loadChangeEditProposalHunks,
  loadDraftChangeProposalHunks,
  loadPromptChangeProposalHunks,
} from "../api";
import { logDebug, logWarn } from "../logging";
import type { ProposalHunks } from "../types";

/** DCR-FR-05: one proposal's changes, or how far the reading of them has got. */
export type HunkReading =
  | { status: "reading" }
  | { status: "read"; hunks: ProposalHunks }
  | { status: "failed"; reason: string };

/**
 * DCR-FR-GNRL / PCR-FR-QHZN: which kind of proposal an id names, and so which
 * command reads its changes. A draft proposal and a prompt or DOC proposal hold
 * their changes in one shape (PCP-FR-LDHK), so one store holds both.
 */
export type HunkSource = "draft" | "prompt" | "change";

const LOADERS: Record<HunkSource, (proposalId: string) => Promise<ProposalHunks>> = {
  draft: loadDraftChangeProposalHunks,
  prompt: loadPromptChangeProposalHunks,
  // OCW-FR-COLR / CEP-FR-HUFE: a change edit proposal holds its hunks in the
  // same shape, with a path on each hunk. No change proposal is legacy.
  change: (proposalId) =>
    loadChangeEditProposalHunks(proposalId).then((read) => ({ ...read, legacy: false })),
};

let readings: ReadonlyMap<string, HunkReading> = new Map();
/** The source each proposal id was first read from. */
const sources = new Map<string, HunkSource>();
const listeners = new Set<() => void>();
/**
 * DCR-FR-33: which content root the readings belong to.
 *
 * A promise cannot be cancelled, so this is what stops one issued against the
 * outgoing tree from answering for the incoming one.
 */
let generation = 0;
/**
 * DCR-FR-QMTZ: the proposals whose changes are being read, each with the
 * generation the read was issued in. One read runs per proposal at a time.
 */
const inFlight = new Map<string, number>();
/** DCR-FR-QMTZ: the proposals asked to be read again while a read of them runs. */
const queued = new Set<string>();
/**
 * DCR-FR-WBJL: the proposals whose re-reads are held while a bulk decision
 * runs. A request for one of them is held as a request in `queued`.
 */
const holds = new Set<string>();

function emit(): void {
  listeners.forEach((l) => l());
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function put(proposalId: string, reading: HunkReading): void {
  const next = new Map(readings);
  next.set(proposalId, reading);
  readings = next;
  emit();
}

/** How far the reading of one proposal's changes has got. */
export function hunksOf(proposalId: string): HunkReading | undefined {
  return readings.get(proposalId);
}

/**
 * DCR-FR-08: read this proposal's changes, once.
 *
 * A reading already taken is not repeated — the way a proposal's changes move
 * on is the backend reporting it, which calls `rereadHunks`.
 */
export function ensureHunks(proposalId: string, source: HunkSource = "draft"): void {
  if (readings.has(proposalId)) return;
  sources.set(proposalId, source);
  void read(proposalId);
}

/** DCR-FR-08 / DCR-FR-21: the proposal changed, so what it holds is read again. */
export function rereadHunks(proposalId: string, source?: HunkSource): void {
  if (source !== undefined) sources.set(proposalId, source);
  void read(proposalId);
}

/**
 * DCR-FR-NRHK: a structural comparison, so an answer equal to what the review
 * holds keeps the reading it has and redraws nothing.
 */
function sameHunks(a: ProposalHunks, b: ProposalHunks): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/**
 * DCR-FR-QMTZ: one read runs per proposal. A request that arrives while it runs
 * is held and answered by one further read when the running one ends.
 */
async function read(proposalId: string): Promise<void> {
  if (inFlight.has(proposalId) || (holds.has(proposalId) && readings.has(proposalId))) {
    queued.add(proposalId);
    return;
  }
  const issued = generation;
  inFlight.set(proposalId, issued);
  // DCR-FR-NRHK: what was read last stays until the new read answers. Only a
  // proposal that was never read shows the reading state.
  const held = readings.get(proposalId);
  if (held === undefined) put(proposalId, { status: "reading" });
  try {
    const source = sources.get(proposalId) ?? "draft";
    const hunks = await LOADERS[source](proposalId);
    if (issued !== generation) return;
    // The proposal was dropped while the read ran, so nobody wants the answer.
    if (!readings.has(proposalId)) return;
    const current = readings.get(proposalId);
    if (current?.status === "read" && sameHunks(current.hunks, hunks)) {
      logDebug(["frontend"], "the changes a proposal holds are as they were", {
        proposalId,
        source,
      });
    } else {
      put(proposalId, { status: "read", hunks });
      logDebug(["frontend"], "read the changes a proposal holds", {
        proposalId,
        source,
        changes: hunks.hunks.length,
        // DCP-FR-BMLX: how many name text the prompt no longer holds, which is
        // what decides whether Accept stands for them.
        lost: hunks.resolutions.filter((r) => r.kind === "lost").length,
      });
    }
  } catch (e) {
    if (issued !== generation) return;
    const reason = String(e);
    // DCR-FR-NRHK: a failed re-read leaves the changes of the last read.
    if (held?.status !== "read") put(proposalId, { status: "failed", reason });
    logWarn(["frontend"], "a proposal's changes could not be read", {
      proposalId,
      reason,
      kept: held?.status === "read",
    });
  } finally {
    if (inFlight.get(proposalId) === issued) {
      inFlight.delete(proposalId);
      if (queued.delete(proposalId) && issued === generation && readings.has(proposalId)) {
        void read(proposalId);
      }
    }
  }
}

/**
 * DCR-FR-WBJL: hold the re-reads of one proposal while a bulk decision runs, so
 * a decision and its event start none of them. The returned function ends the
 * hold. It makes one read when a re-read was asked for during the hold, or when
 * `reread` is true.
 */
export function holdHunkReads(proposalId: string): (reread: boolean) => void {
  holds.add(proposalId);
  return (reread) => {
    if (!holds.delete(proposalId)) return;
    if (reread) queued.add(proposalId);
    // A running read picks the held request up when it ends.
    if (queued.has(proposalId) && !inFlight.has(proposalId)) {
      queued.delete(proposalId);
      void read(proposalId);
    }
  };
}

/** The reading is no longer wanted — the proposal was decided or is gone. */
export function dropHunks(proposalId: string): void {
  queued.delete(proposalId);
  if (!readings.has(proposalId)) return;
  const next = new Map(readings);
  next.delete(proposalId);
  readings = next;
  emit();
}

/** DCR-FR-33: discard every reading. The project closed or the worktree changed. */
export function resetProposalHunks(): void {
  generation += 1;
  readings = new Map();
  sources.clear();
  inFlight.clear();
  queued.clear();
  holds.clear();
  emit();
}

/**
 * One proposal's changes, reading them on first use.
 *
 * The read is kicked off from the subscribe callback rather than from an effect,
 * so a caller gets it by subscribing at all — every consumer of this store wants
 * the changes, and an effect in each of them would be a place to forget it.
 */
export function useProposalHunks(
  proposalId: string | null,
  source: HunkSource = "draft",
): HunkReading | undefined {
  return useSyncExternalStore(
    (listener) => {
      const unsubscribe = subscribe(listener);
      if (proposalId !== null) ensureHunks(proposalId, source);
      return unsubscribe;
    },
    () => (proposalId === null ? undefined : readings.get(proposalId)),
    () => (proposalId === null ? undefined : readings.get(proposalId)),
  );
}
