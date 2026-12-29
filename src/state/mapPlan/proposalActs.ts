/**
 * The acts of the author on a plan proposal of the Dashboard
 * (`DPR-dashboard-proposal-review.md` DPR-FR-YBQI to DPR-FR-DQSY). The card and
 * the page show one state of an act, so it is held here, by the proposal. An act
 * that stops keeps what it did, and the same act again goes on from there.
 */
import { useSyncExternalStore } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import type { GoPreview, GoSeen, MapPlanProposal, MapPlanRow } from "../../types";
import type { DecisionContext } from "../../types/conversation";
import { factoryErrorCode, factoryErrorMessage } from "../factoryErrors";
import { rowId } from "./derive";
import { packageScope } from "./packages";
import type { MapPlanReviewStore } from "./reviewStore";

export type ProposalAct = "go" | "plan" | "accept" | "approve" | "reject" | "leave_out" | "take_back" | "retry";

export interface ActState {
  busy: ProposalAct | null;
  /** Why the last act was refused or stopped, in words. */
  error: string | null;
  /** The act that stopped after it did something, which **Try again** continues. */
  stopped: ProposalAct | null;
}

const IDLE: ActState = { busy: null, error: null, stopped: null };
const states = new Map<string, ActState>();
const listeners = new Set<() => void>();

function set(id: string, next: ActState): void {
  states.set(id, next);
  for (const listener of [...listeners]) listener();
}

export function useActState(id: string): ActState {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    () => states.get(id) ?? IDLE,
  );
}

/** Forget every act. Tests only. */
export function resetProposalActsForTest(): void {
  states.clear();
  goOn.clear();
}

/** The call of a Go that stopped, by proposal and package. The same call continues it. */
const goOn = new Map<string, Parameters<typeof api.goFactory>[0]>();

/** The codes after which the same call cannot continue, because the author has to look again. */
const LOOK_AGAIN = new Set(["scope_changed", "stale_plan"]);

/** What an act threw, with whether something was done before it. */
class Stopped extends Error {
  constructor(readonly reason: unknown) {
    super("stopped");
  }
}

/** DPR-FR-DQSY: run one act at a time for `id`. It answers whether the act ended well. */
export async function runAct(id: string, act: ProposalAct, counts: Record<string, number>, work: () => Promise<void>): Promise<boolean> {
  if ((states.get(id) ?? IDLE).busy) return false;
  set(id, { busy: act, error: null, stopped: null });
  logInfo(["frontend"], "proposal act started", { act, ...counts });
  try {
    await work();
    logInfo(["frontend"], "proposal act ended", { act, outcome: "done" });
    set(id, IDLE);
    return true;
  } catch (e) {
    const reason = e instanceof Stopped ? e.reason : e;
    const code = factoryErrorCode(reason);
    logWarn(["frontend"], "proposal act ended", { act, outcome: e instanceof Stopped ? "stopped" : "refused", code });
    const words = LOOK_AGAIN.has(code) ? "The work changed while you read it. Look at it again." : factoryErrorMessage(reason);
    set(id, {
      busy: null,
      error: e instanceof Stopped ? `${words} What is done stays done.` : words,
      stopped: e instanceof Stopped ? act : null,
    });
    return false;
  }
}

/** The parts of a row that the author read. */
const readOf = (rows: readonly MapPlanRow[], key: string): string => JSON.stringify(rows.find((r) => r.key === key)?.fields ?? null);

/** Accept each row that waits. A row that failed stops the act. */
async function acceptRest(store: MapPlanReviewStore, { discussionId, id }: MapPlanProposal): Promise<void> {
  const sent = await store.decideAll(discussionId, id, "accept", true);
  const now = store.proposalOf(discussionId, id);
  const failed = now?.rows.find((r) => sent.includes(r.key) && r.state !== "accepted");
  if (failed) {
    const refusal = store.snapshot().refusals.get(rowId(id, failed.key));
    throw new Stopped(failed.error ?? (refusal ? { message: refusal } : { message: "One part could not be accepted." }));
  }
}

/** The tasks that the accepted rows made, by the feature that they belong to. */
export type TasksOf = (proposal: MapPlanProposal) => Promise<Map<string, string[]>>;

/** DPR-FR-MCWG, DPR-FR-YBQI: add the tasks to the plan, and approve them where `approve` is true. */
async function addTasks(tasks: Map<string, string[]>, approve: boolean): Promise<void> {
  for (const [featureId, taskIds] of tasks) {
    const answer = await api.goFeatureTasks(featureId, taskIds, approve).catch((e: unknown) => {
      throw new Stopped(e);
    });
    if (!answer.complete) throw new Stopped(answer.error);
  }
}

export interface GoPlan {
  store: MapPlanReviewStore;
  proposal: MapPlanProposal;
  /** Each open package with the preview that the author read, in the order of the work. */
  packages: { key: string; preview: GoPreview; seen: GoSeen[] }[];
  /** The part of a preview that a Go names as seen. */
  seenOf: (preview: GoPreview) => GoSeen[];
  tasksOf: TasksOf;
  at: DecisionContext;
}

/** DPR-FR-YBQI, DPR-FR-TLXD: each package, then each other row with its tasks. */
export const giveGo = ({ store, proposal, packages, seenOf, tasksOf, at }: GoPlan): Promise<boolean> =>
  runAct(proposal.id, "go", { packages: packages.length, rows: proposal.rows.length }, async () => {
    const read = proposal.rows;
    let did = false;
    for (const { key, preview, seen } of packages) {
      const id = rowId(proposal.id, key);
      let args = goOn.get(id);
      if (!args) {
        const scope = packageScope(store, store.proposalOf(proposal.discussionId, proposal.id) ?? proposal, key);
        let now = preview;
        if (did) {
          // The plan moved with the package before, and the text must be the one that the author read.
          await store.read(proposal.discussionId);
          const held = store.proposalOf(proposal.discussionId, proposal.id);
          if (!held || seen.some((s) => readOf(held.rows, s.id) !== readOf(read, s.id))) throw new Stopped({ code: "scope_changed" });
          now = await api.previewFactoryGo(scope, []).catch((e: unknown) => {
            throw new Stopped(e);
          });
        }
        args = { scope, planRevision: now.planRevision, seen: did ? seenOf(now) : seen, order: [], hold: [], mergeRule: null };
      }
      const answer = await api.goFactory(args, at).catch((e: unknown) => {
        if (did || goOn.has(id)) throw new Stopped(e);
        throw e;
      });
      did = true;
      if (!answer.complete) {
        if (LOOK_AGAIN.has(answer.error?.code ?? "")) goOn.delete(id);
        else goOn.set(id, args);
        throw new Stopped(answer.error);
      }
      goOn.delete(id);
    }
    await store.read(proposal.discussionId);
    await acceptRest(store, proposal);
    await addTasks(await tasksOf(store.proposalOf(proposal.discussionId, proposal.id) ?? proposal), true);
  });

/** DPR-FR-MCWG: everything in the plan, and nothing approved. */
export const addToPlan = (store: MapPlanReviewStore, proposal: MapPlanProposal, tasksOf: TasksOf): Promise<boolean> =>
  runAct(proposal.id, "plan", { rows: proposal.rows.length }, async () => {
    await acceptRest(store, proposal);
    await addTasks(await tasksOf(store.proposalOf(proposal.discussionId, proposal.id) ?? proposal), false);
  });

/** DPR-FR-LWFN: the tasks of a decided proposal that are not in the plan. */
export const addDecidedTasks = (proposal: MapPlanProposal, tasksOf: TasksOf, approve: boolean): Promise<boolean> =>
  runAct(proposal.id, approve ? "go" : "plan", {}, async () => addTasks(await tasksOf(proposal), approve));

/** DPR-FR-AZKO: accept each row, and approve again what lost its approval. */
export const acceptAll = (store: MapPlanReviewStore, proposal: MapPlanProposal, approve: readonly string[]): Promise<boolean> =>
  runAct(proposal.id, approve.length > 0 ? "approve" : "accept", { rows: proposal.rows.length }, async () => {
    await acceptRest(store, proposal);
    for (const itemId of approve) {
      const state = await api.getFactoryState();
      await api.approveFactoryItem(itemId, state.planRevision).catch((e: unknown) => {
        throw new Stopped(e);
      });
    }
  });

/** DPR-FR-RVEH: reject each row that waits, and then say why. */
export const rejectAll = (store: MapPlanReviewStore, proposal: MapPlanProposal, say: () => void): Promise<boolean> =>
  runAct(proposal.id, "reject", { rows: proposal.rows.length }, async () => {
    await store.decideAll(proposal.discussionId, proposal.id, "reject", true);
    if (store.proposalOf(proposal.discussionId, proposal.id)?.rows.some((r) => r.state === "waiting")) {
      throw new Stopped({ message: "One part could not be rejected." });
    }
    say();
  });

/** DPR-FR-XRAV: reject or reopen the rows of **Leave out** and **Take it back**. */
export const decideRows = (store: MapPlanReviewStore, proposal: MapPlanProposal, keys: readonly string[], action: "reject" | "reopen"): Promise<boolean> =>
  runAct(proposal.id, action === "reject" ? "leave_out" : "take_back", { rows: keys.length }, async () => {
    // A task goes before its feature, and comes back after it.
    for (const key of action === "reject" ? [...keys].reverse() : keys) {
      if (!(await store.decide(proposal.discussionId, proposal.id, key, action, true))) {
        throw new Stopped({ message: store.snapshot().refusals.get(rowId(proposal.id, key)) ?? "This part could not be changed." });
      }
    }
  });

/** DPR-FR-DQSY: the rows that failed for a cause that can pass. */
export const retryRows = (store: MapPlanReviewStore, proposal: MapPlanProposal, keys: readonly string[]): Promise<boolean> =>
  runAct(proposal.id, "retry", { rows: keys.length }, async () => {
    for (const key of keys) {
      await store.decide(proposal.discussionId, proposal.id, key, "retry", true);
      const row = store.proposalOf(proposal.discussionId, proposal.id)?.rows.find((r) => r.key === key);
      if (row?.state !== "accepted") throw new Stopped(row?.error ?? { message: "This part is not done yet." });
    }
  });
