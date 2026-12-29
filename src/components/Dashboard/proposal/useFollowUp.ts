/**
 * A follow-up of a run and its one decision (`DPR-dashboard-proposal-review.md`
 * DPR-FR-OZTN to DPR-FR-SVAH, `RNF-run-notes-and-follow-ups.md` RNF-FR-DWOT).
 */
import { useCallback } from "react";

import * as api from "../../../api";
import type { FactoryPlan } from "../../../state/factoryPlan";
import { factoryErrorMessage } from "../../../state/factoryErrors";
import { originIsKnown, originOf, waitsForOrigin } from "../../../state/graduation/followUpOrigin";
import { splitTyped } from "../../../state/graduation/messages";
import { useActState, runAct, type ActState } from "../../../state/mapPlan/proposalActs";
import type { FactoryItem, FactoryState, FollowUp, FollowUpDecision, GraduationRun } from "../../../types";
import type { DecisionContext } from "../../../types/conversation";
import { useFactoryLoad } from "../../Factory/useFactoryLoad";
import { notesRefusal } from "../../GraduationRuns/runNotes";

/** The words of a refusal: a code of the run notes, or a typed error of the Factory. */
export function followUpRefusal(reason: unknown): string {
  if (typeof reason === "string") {
    const [code, message] = splitTyped(reason);
    if (code === "no_feature") return "This run belongs to no feature, so its follow-up has no place in the plan.";
    if (code === "follow_up_changed") return "The text of the follow-up changed while you read it. Read it again.";
    if (["unknown_follow_up", "follow_up_decided", "run_not_found"].includes(code)) return notesRefusal(reason);
    return message || factoryErrorMessage(reason);
  }
  return factoryErrorMessage(reason);
}

export interface FollowUpReview {
  run: GraduationRun | null;
  entry: FollowUp | null;
  error: string | null;
  refresh: () => void;
  /** The item that proposed it, where it has a place under a feature. */
  origin: FactoryItem | null;
  /** The origin is read. Before that, no act shows. */
  known: boolean;
  /** What it waits for. */
  after: FactoryItem | null;
  /** RNF-FR-CZLT: it is accepted, and its task is not in the plan, or not approved. */
  unfinished: boolean;
  /** The plan item of its task, once it exists. */
  item: FactoryItem | null;
  state: ActState;
  decide: (decision: FollowUpDecision) => void;
}

export function useFollowUp({
  runId,
  followUpId,
  factory,
  plan,
  at,
  onDecided,
}: {
  runId: string;
  followUpId: string;
  factory: FactoryState | null;
  plan: FactoryPlan | null;
  at: DecisionContext;
  onDecided: () => void;
}): FollowUpReview {
  const load = useCallback(() => api.getGraduationRun(runId), [runId]);
  const read = useFactoryLoad<GraduationRun | null>("follow_up_run", load, { enabled: true, key: runId, events: ["run", "factory"] });
  const entry = read.data?.followUps?.find((f) => f.id === followUpId) ?? null;
  const origin = originOf(runId, factory, plan);
  const id = `${runId} ${followUpId}`;
  const state = useActState(id);
  const taskId = entry?.draftId ?? null;
  const item = factory?.items.find((i) => taskId !== null && i.taskText?.kind === "task" && i.taskText.taskId === taskId) ?? null;
  return {
    run: read.data,
    entry,
    error: read.error,
    refresh: read.refresh,
    origin,
    known: originIsKnown(runId, factory, plan),
    after: waitsForOrigin(origin),
    unfinished: entry?.state === "accepted" && (item ? item.status === "not_approved" : (factory?.unpublished.some((u) => u.taskId === taskId) ?? false)),
    item,
    state,
    decide: (decision) =>
      void runAct(id, decision === "dismiss" ? "reject" : decision === "plan" ? "plan" : "go", {}, () =>
        api.decideFollowUp(runId, followUpId, decision, at, entry?.revision ?? 0).then(
          () => undefined,
          (e: unknown) => {
            // The words are ready, so the shared state shows them as they are.
            throw { code: typeof e === "string" ? splitTyped(e)[0] : (e as { code?: string })?.code, message: followUpRefusal(e) };
          },
        ),
      ).then((ok) => {
        // A refusal can say that the follow-up is not the one that shows.
        read.refresh();
        if (ok) onDecided();
      }),
  };
}
