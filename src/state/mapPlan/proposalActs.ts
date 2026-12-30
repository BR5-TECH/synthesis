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
import { isRetryable, rowId } from "./derive";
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

/** The author looks again, so the words about the last act go. */
export function clearActError(id: string): void {
  if (states.get(id)?.error && !states.get(id)?.busy) set(id, IDLE);
}

/** Forget every act. Tests only. */
export function resetProposalActsForTest(): void {
  states.clear();
  goOn.clear();
  toApprove.clear();
  open.clear();
}

/**
 * The call of a Go that stopped, by proposal and package, with the rows that the
 * author read for it. The same call continues it while those rows are the same.
 */
const goOn = new Map<string, { args: Parameters<typeof api.goFactory>[0]; rows: ReadonlyMap<string, string> }>();

/** The packages of a proposal whose Go stopped, so the same call goes on also where each row is accepted. */
export const stoppedPackages = (proposal: MapPlanProposal): ReadonlySet<string> =>
  new Set(proposal.rows.map((r) => r.key).filter((key) => goOn.has(rowId(proposal.id, key))));

/**
 * What an act that stopped still has to do, by proposal: the rows that it covers,
 * and the tasks of its last call. After a stop, neither the rows nor the plan say it.
 */
const open = new Map<string, { act: "go" | "plan"; rows: Set<string>; tasks: Map<string, string[]> }>();

/** DPR-FR-AZKO: the items that an act which stopped still has to approve, by proposal. */
const toApprove = new Map<string, readonly string[]>();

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
      // DPR-FR-TLXD: after a change the author reads again and gives a new act.
      stopped: e instanceof Stopped && !LOOK_AGAIN.has(code) ? act : null,
    });
    return false;
  }
}

/**
 * DPR-FR-GLLQ: an act of several calls. The answer of the agent waits until the act
 * ends, so it knows all of it. An act that cannot say so runs as it is.
 */
async function runPlanAct(proposal: MapPlanProposal, act: ProposalAct, counts: Record<string, number>, work: () => Promise<void>): Promise<boolean> {
  const { id, discussionId } = proposal;
  if ((states.get(id) ?? IDLE).busy) return false;
  const unheard = (step: string) => (e: unknown) => logWarn(["frontend"], "the follow-up of a proposal was not told of an act", { step, code: factoryErrorCode(e) });
  return runAct(id, act, counts, async () => {
    await api.holdMapPlanFollowUp(id).catch(unheard("hold"));
    try {
      await work();
    } finally {
      await api.releaseMapPlanFollowUp(discussionId, id).catch(unheard("release"));
    }
  });
}

/** The rows of a package that wait, each with the text and the edits that a Go names. */
function rowsOf(scope: ReturnType<typeof packageScope>, proposal: MapPlanProposal): Map<string, string> {
  const own = proposal.rows.filter((r) => r.key === scope.rowKey || (r.kind === "new_draft" && r.fields.parentRow === scope.rowKey));
  return new Map(own.filter((r) => r.state === "waiting").map((r) => [r.key, JSON.stringify([r.fields, scope.edits?.find((e) => e.rowKey === r.key)?.edits ?? null])]));
}

/** The call that continues the Go of a package, or null where there is none or its rows changed. */
function continuing(store: MapPlanReviewStore, proposal: MapPlanProposal, key: string) {
  const kept = goOn.get(rowId(proposal.id, key));
  if (!kept) return null;
  const now = rowsOf(packageScope(store, proposal, key), proposal);
  return [...now].every(([row, text]) => kept.rows.get(row) === text) ? kept : null;
}

/** DPR-FR-DQSY: whether the Go of a package goes on with the call that stopped, so it needs no preview. */
export const goContinues = (store: MapPlanReviewStore, proposal: MapPlanProposal, key: string): boolean => continuing(store, proposal, key) !== null;

const wasRead = (row: MapPlanRow, read: readonly MapPlanRow[]): boolean => {
  const seen = read.find((r) => r.key === row.key);
  return seen !== undefined && JSON.stringify(seen.fields) === JSON.stringify(row.fields);
};

/** DPR-FR-TLXD: refuse where a row waits that the author did not read as it is now. */
function checkRead(now: MapPlanProposal | null, read: readonly MapPlanRow[]): void {
  if (!now || now.rows.some((r) => r.state === "waiting" && !wasRead(r, read))) throw { code: "scope_changed" };
}

/** Accept each row that waits, and the ones that failed for a cause that can pass. `read` is what the author read. */
async function acceptRest(store: MapPlanReviewStore, proposal: MapPlanProposal): Promise<void> {
  const { discussionId, id, rows: read } = proposal;
  const before = store.proposalOf(discussionId, id);
  checkRead(before, read);
  const again = before?.rows.filter(isRetryable).map((r) => r.key) ?? [];
  for (const key of again) await store.decide(discussionId, id, key, "retry", true);
  const sent = [...again, ...(await store.decideAll(discussionId, id, "accept", true, (row) => wasRead(row, read)))];
  const now = store.proposalOf(discussionId, id);
  const failed = now?.rows.find((r) => sent.includes(r.key) && r.state !== "accepted");
  if (failed) {
    const refusal = store.snapshot().refusals.get(rowId(id, failed.key));
    throw new Stopped(failed.error ?? (refusal ? { message: refusal } : { message: "One part could not be accepted." }));
  }
  try {
    checkRead(now, read);
  } catch (e) {
    throw new Stopped(e);
  }
}

export interface NewTasks {
  /** The tasks that the accepted rows made and that are not in the plan, by their feature. */
  tasks: Map<string, string[]>;
  /** The features of `tasks` that this proposal made and that are not approved. */
  features: string[];
}
/** `rows` limits the answer to some rows of the proposal. */
export type TasksOf = (proposal: MapPlanProposal, rows: ReadonlySet<string> | null) => Promise<NewTasks>;

/** The rows that `act` covers: the ones that wait or can be retried now, and the ones of the same act that stopped. */
function covered(proposal: MapPlanProposal, act: "go" | "plan"): { act: "go" | "plan"; rows: Set<string>; tasks: Map<string, string[]> } {
  const before = open.get(proposal.id);
  const own = before?.act === act ? before : { act, rows: new Set<string>(), tasks: new Map<string, string[]>() };
  for (const row of proposal.rows) if (row.state === "waiting" || isRetryable(row)) own.rows.add(row.key);
  open.set(proposal.id, own);
  return own;
}

/** DPR-FR-MCWG, DPR-FR-YBQI: add the new tasks to the plan, and approve them where the act is a Go. */
async function addTasks(proposal: MapPlanProposal, tasksOf: TasksOf, own: { act: "go" | "plan"; rows: ReadonlySet<string> | null; tasks: Map<string, string[]> }): Promise<void> {
  const step = <T>(work: Promise<T>) =>
    work.catch((e: unknown) => {
      throw new Stopped(e);
    });
  const found = await step(tasksOf(proposal, own.rows));
  const all = new Map([...own.tasks, ...found.tasks].map(([id]) => [id, [...new Set([...(own.tasks.get(id) ?? []), ...(found.tasks.get(id) ?? [])])]]));
  for (const [featureId, taskIds] of all) {
    // A call that stops can have the plan item and no approval, so it is made again.
    own.tasks.set(featureId, taskIds);
    if (own.act === "go" && found.features.includes(featureId)) {
      const { planRevision } = await step(api.getFactoryState());
      await step(api.approveFactoryItem(featureId, planRevision));
    }
    const answer = await step(api.goFeatureTasks(featureId, taskIds, own.act === "go"));
    if (!answer.complete) throw new Stopped(answer.error);
    own.tasks.delete(featureId);
  }
  open.delete(proposal.id);
}

export interface GoPlan {
  store: MapPlanReviewStore;
  /** The proposal as the author read it. */
  proposal: MapPlanProposal;
  /** Each open package in the order of the work, with the preview that the author read, or null where its Go goes on. */
  packages: { key: string; preview: GoPreview | null }[];
  /** The part of a preview that a Go names as seen. */
  seenOf: (preview: GoPreview) => GoSeen[];
  tasksOf: TasksOf;
  at: DecisionContext;
}

/** DPR-FR-YBQI, DPR-FR-TLXD: each package, then each other row with its tasks. */
export const giveGo = ({ store, proposal, packages, seenOf, tasksOf, at }: GoPlan): Promise<boolean> =>
  runPlanAct(proposal, "go", { packages: packages.length, rows: proposal.rows.length }, async () => {
    const { discussionId, rows: read } = proposal;
    const own = covered(proposal, "go");
    const held = () => store.proposalOf(discussionId, proposal.id);
    let did = false;
    /** After the first package something is done, so a refusal stops the act. */
    const step = async <T>(work: () => T | Promise<T>): Promise<T> => {
      try {
        return await work();
      } catch (e) {
        throw did && !(e instanceof Stopped) ? new Stopped(e) : e;
      }
    };
    for (const { key, preview } of packages) {
      const id = rowId(proposal.id, key);
      if (did) {
        // The plan moved with the package before, and the text must be the one that the author read.
        await store.read(discussionId);
        await step(() => checkRead(held(), read));
      }
      const now = held() ?? proposal;
      const kept = continuing(store, now, key);
      let call = kept;
      if (!call) {
        goOn.delete(id);
        const scope = packageScope(store, now, key);
        const shown = did || !preview ? await step(() => api.previewFactoryGo(scope, [])) : preview;
        call = {
          args: { scope, planRevision: shown.planRevision, seen: seenOf(shown), order: [], hold: [], mergeRule: null },
          rows: rowsOf(scope, now),
        };
      }
      did ||= kept !== null;
      const { args } = call;
      const answer = await step(() => api.goFactory(args, at)).catch((e: unknown) => {
        // The plan moved since the call that stopped, so it cannot go on.
        if (LOOK_AGAIN.has(factoryErrorCode(e instanceof Stopped ? e.reason : e))) goOn.delete(id);
        throw e;
      });
      did = true;
      if (!answer.complete) {
        if (LOOK_AGAIN.has(answer.error?.code ?? "")) goOn.delete(id);
        else goOn.set(id, call);
        throw new Stopped(answer.error);
      }
      goOn.delete(id);
    }
    if (did) await store.read(discussionId);
    await step(() => acceptRest(store, proposal));
    await addTasks(held() ?? proposal, tasksOf, own);
  });

/** DPR-FR-MCWG: everything in the plan, and nothing approved. */
export const addToPlan = (store: MapPlanReviewStore, proposal: MapPlanProposal, tasksOf: TasksOf): Promise<boolean> =>
  runPlanAct(proposal, "plan", { rows: proposal.rows.length }, async () => {
    const own = covered(proposal, "plan");
    await acceptRest(store, proposal);
    await addTasks(store.proposalOf(proposal.discussionId, proposal.id) ?? proposal, tasksOf, own);
  });

/** DPR-FR-LWFN: the tasks of a decided proposal that are not in the plan. */
export const addDecidedTasks = (proposal: MapPlanProposal, tasksOf: TasksOf, approve: boolean): Promise<boolean> =>
  runPlanAct(proposal, approve ? "go" : "plan", {}, () => {
    const own = covered(proposal, approve ? "go" : "plan");
    return addTasks(proposal, tasksOf, { ...own, rows: null });
  });

/** DPR-FR-AZKO: accept each row, and approve again what lost its approval. */
export const acceptAll = (store: MapPlanReviewStore, proposal: MapPlanProposal, approve: readonly string[]): Promise<boolean> =>
  runPlanAct(proposal, approve.length > 0 ? "approve" : "accept", { rows: proposal.rows.length }, async () => {
    await acceptRest(store, proposal);
    // After the accept the rows do not say any more which items need the approval, so the act remembers them.
    for (let left = approve; left.length > 0; left = left.slice(1)) {
      toApprove.set(proposal.id, left);
      const state = await api.getFactoryState().catch((e: unknown) => {
        throw new Stopped(e);
      });
      await api.approveFactoryItem(left[0], state.planRevision).catch((e: unknown) => {
        throw new Stopped(e);
      });
    }
    toApprove.delete(proposal.id);
  });

/** The items that an **Accept and approve** which stopped still has to approve. */
export const stillToApprove = (proposalId: string): readonly string[] => toApprove.get(proposalId) ?? [];

/** DPR-FR-RVEH: reject each row that waits, with the reason in `at`, and then say why. */
export const rejectAll = (store: MapPlanReviewStore, proposal: MapPlanProposal, at: DecisionContext | undefined, say: () => void): Promise<boolean> =>
  runPlanAct(proposal, "reject", { rows: proposal.rows.length }, async () => {
    await store.rejectWaiting(proposal.discussionId, proposal.id, at);
    say();
  });

/** DPR-FR-XRAV: reject or reopen the rows of **Leave out** and **Take it back**. */
export const decideRows = (store: MapPlanReviewStore, proposal: MapPlanProposal, keys: readonly string[], action: "reject" | "reopen"): Promise<boolean> =>
  runPlanAct(proposal, action === "reject" ? "leave_out" : "take_back", { rows: keys.length }, async () => {
    // A task goes before its feature, and comes back after it.
    for (const key of action === "reject" ? [...keys].reverse() : keys) {
      if (!(await store.decide(proposal.discussionId, proposal.id, key, action, true))) {
        throw { message: store.snapshot().refusals.get(rowId(proposal.id, key)) ?? "This part could not be changed." };
      }
    }
  });

/** DPR-FR-DQSY: the rows that failed for a cause that can pass. */
export const retryRows = (store: MapPlanReviewStore, proposal: MapPlanProposal, keys: readonly string[]): Promise<boolean> =>
  runPlanAct(proposal, "retry", { rows: keys.length }, async () => {
    for (const key of keys) {
      await store.decide(proposal.discussionId, proposal.id, key, "retry", true);
      const row = store.proposalOf(proposal.discussionId, proposal.id)?.rows.find((r) => r.key === key);
      if (row?.state !== "accepted") throw row?.error ?? { message: "This part is not done yet." };
    }
  });
