/**
 * A follow-up of a run and its one decision (`DPR-dashboard-proposal-review.md`
 * DPR-FR-OZTN to DPR-FR-SVAH, `RNF-run-notes-and-follow-ups.md` RNF-FR-DWOT).
 */
import { useCallback, useEffect } from "react";

import * as api from "../../../api";
import type { FactoryPlan } from "../../../state/factoryPlan";
import { factoryErrorMessage } from "../../../state/factoryErrors";
import { originIsKnown, originOf, waitsForOrigin } from "../../../state/graduation/followUpOrigin";
import { noteFollowUpRead, useFollowUpRead, type ReadText } from "../../../state/graduation/followUpRead";
import { splitTyped } from "../../../state/graduation/messages";
import { clearActError, useActState, runAct, type ActState } from "../../../state/mapPlan/proposalActs";
import type { FactoryItem, FactoryState, FollowUp, FollowUpDecision, GraduationRun } from "../../../types";
import { withReason, type DecisionContext } from "../../../types/conversation";
import { useFactoryLoad } from "../../Factory/useFactoryLoad";
import { notesRefusal } from "../../GraduationRuns/runNotes";

/** The words of a refusal: a code of the run notes, or a typed error of the Factory. */
export function followUpRefusal(reason: unknown): string {
  if (typeof reason === "string") {
    const [code, message] = splitTyped(reason);
    if (code === "no_feature") return "This run belongs to no feature, so its follow-up has no place in the plan.";
    if (["unknown_follow_up", "follow_up_decided", "follow_up_changed", "run_not_found"].includes(code)) return notesRefusal(reason);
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
  /** DPR-FR-OZTN: the text that showed before the agent changed it, or null where it is the same. */
  before: ReadText | null;
  /** Show the text without marks. */
  noteRead: () => void;
  /** The plan item of its task, once it exists. */
  item: FactoryItem | null;
  state: ActState;
  /** The reason is the one of a dismissal, and can be empty. */
  decide: (decision: FollowUpDecision, reason?: string) => void;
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
  const seen = useFollowUpRead(id);
  const noteRead = () => {
    clearActError(id);
    if (entry) noteFollowUpRead(id, { revision: entry.revision ?? 0, title: entry.title, text: entry.description });
  };
  const first = entry !== null && seen === null;
  // The first text that shows is the one that a change is compared with.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => (first ? noteRead() : undefined), [first]);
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
    unfinished: entry?.state === "accepted" && taskId !== null && origin !== null && (item === null || item.status === "not_approved"),
    before: entry && seen && seen.revision !== (entry.revision ?? 0) ? seen : null,
    noteRead,
    item,
    state,
    decide: (decision, reason = "") =>
      void runAct(id, decision === "dismiss" ? "reject" : decision === "plan" ? "plan" : "go", {}, () =>
        api.decideFollowUp(runId, followUpId, decision, withReason(at, reason), entry?.revision ?? 0).then(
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
