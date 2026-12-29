/**
 * What the card and the page of a plan proposal read and do
 * (`DPR-dashboard-proposal-review.md`): the proposal with the edits of the
 * author, the previews of its packages, and its acts.
 */
import { useCallback, useEffect, useMemo, useSyncExternalStore } from "react";

import * as api from "../../../api";
import { orderedTaskRows, openPackageGo, packageScope } from "../../../state/mapPlan/packages";
import * as acts from "../../../state/mapPlan/proposalActs";
import type { FactoryPlan } from "../../../state/factoryPlan";
import type { FactoryState, GoPreview, MapPlanProposal } from "../../../types";
import { withReason, type DecisionContext } from "../../../types/conversation";
import { goFeatures, goRows, seenOf } from "../../Factory/tabs/goModel";
import { useFactoryLoad } from "../../Factory/useFactoryLoad";
import { useMapPlan } from "../../MapPlanProposal";
import { actOf, endsApprovalOf, leaveOutKeys, notInPlan, openFeatures, openPackages, takeBackKeys, type ActKind, type KindOfType } from "./proposalModel";

const NONE: ReadonlySet<string> = new Set();
const NO_PREVIEWS: readonly (GoPreview | null)[] = [];
const noKind: KindOfType = () => null;

/** FOR-FR-LPUN: what the Go of a package names as seen. */
const seenIn = (preview: GoPreview, plan: FactoryPlan | null) => {
  const features = goFeatures(preview, plan);
  return seenOf(preview, goRows(preview, plan, features), NONE, features);
};

/** The tasks of the proposal that are not in the plan now. */
const tasksOf: acts.TasksOf = async (proposal, rows) => {
  const state = await api.getFactoryState();
  const tasks = notInPlan(proposal, state, rows);
  return { tasks, features: openFeatures(proposal, state).filter((id) => tasks.has(id)) };
};

export interface ProposalReview {
  /** Undefined until the first read, and null where the discussion does not hold it. */
  proposal: MapPlanProposal | null | undefined;
  unavailable: boolean;
  /** DCC-FR-KEUL: read the proposals of the discussion again. */
  readAgain: () => void;
  /** The proposal as the agent sent it. */
  held: MapPlanProposal | null;
  kindOf: KindOfType;
  act: ActKind;
  previews: readonly GoPreview[];
  /** The previews are read, or are not needed. */
  ready: boolean;
  /** Why the previews could not be read. */
  readError: string | null;
  /** DPR-FR-PNJU: the package that needs a choice for a row. */
  overlaps: string | null;
  state: acts.ActState;
  go: () => void;
  plan: () => void;
  accept: (approve: boolean) => void;
  /** It answers whether each row is rejected. */
  reject: (reason: string) => Promise<boolean>;
  leaveOut: (key: string) => void;
  takeBack: (key: string) => void;
  tryAgain: () => void;
}

export function useProposalReview({
  discussionId,
  proposalId,
  factory,
  plan,
  onDecided,
  onSay,
}: {
  discussionId: string;
  proposalId: string;
  factory: FactoryState | null;
  plan: FactoryPlan | null;
  onDecided: () => void;
  /** Post a message of the author in the conversation. */
  onSay: (text: string) => void;
}): ProposalReview {
  const { store, host } = useMapPlan();
  useSyncExternalStore(store.subscribe, store.getVersion);
  const snap = store.snapshot();
  useEffect(() => store.want(discussionId), [store, discussionId]);
  const list = snap.proposals.get(discussionId);
  const held = list?.find((p) => p.id === proposalId) ?? null;
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const proposal = useMemo(() => (held ? store.viewOf(held) : null), [store, held, snap.drafts, snap.bases]);
  const state = acts.useActState(proposalId);

  // DPR-FR-DQSY: a package whose Go stopped goes on, also where each of its rows is accepted.
  const packages = proposal ? openPackages(proposal, acts.stoppedPackages(proposal)) : [];
  const scopes = held ? packages.map((p) => packageScope(store, held, p.key)) : [];
  // The text of a row is a part of what the author reads, so an update reads the previews again.
  const key = JSON.stringify([scopes, packages.map((p) => [p.fields, orderedTaskRows(proposal!, p.key).map((t) => [t.fields, t.state])])]);
  const read = useFactoryLoad<(GoPreview | null)[]>(
    "proposal_go",
    () => Promise.all(scopes.map((scope) => (held && acts.goContinues(store, held, scope.rowKey) ? null : api.previewFactoryGo(scope, [])))),
    { enabled: packages.length > 0 && state.busy === null, key, events: ["factory"] },
  );
  const answers = packages.length > 0 ? (read.data ?? NO_PREVIEWS) : NO_PREVIEWS;
  const ready = packages.length === 0 || answers.length === packages.length;
  const previews = useMemo(() => answers.filter((p): p is GoPreview => p !== null), [answers]);
  const act = proposal ? actOf(proposal, factory) : "none";
  const overlapAt = answers.findIndex((p) => (p?.overlaps.length ?? 0) > 0);

  const at = useMemo<DecisionContext>(() => ({ discussionId, commentId: held?.commentId ?? null }), [discussionId, held?.commentId]);
  const after = useCallback(
    async (done: Promise<boolean>) => {
      const ok = await done;
      if (ok) onDecided();
      return ok;
    },
    [onDecided],
  );
  const failed = proposal?.rows.filter((r) => r.state === "failed" && r.error?.retryable).map((r) => r.key) ?? [];
  const go = () => {
    // DPR-FR-TLXD: with no preview the author read no effect, so there is no Go.
    if (!held || !ready) return;
    if (overlapAt >= 0) return void openPackageGo(store, discussionId, proposalId, packages[overlapAt].key);
    if (act === "unpublished" && packages.length === 0) return void after(acts.addDecidedTasks(held, tasksOf, true));
    void after(
      acts.giveGo({
        store,
        proposal: held,
        packages: packages.map((p, i) => ({ key: p.key, preview: answers[i] })),
        seenOf: (preview) => seenIn(preview, plan),
        tasksOf,
        at,
      }),
    );
  };
  const toPlan = () => held && void after(act === "unpublished" ? acts.addDecidedTasks(held, tasksOf, false) : acts.addToPlan(store, held, tasksOf));
  const accept = (approve: boolean) => held && void after(acts.acceptAll(store, held, approve ? [...new Set([...acts.stillToApprove(held.id), ...endsApprovalOf(held, factory)])] : []));

  return {
    proposal: list === null || list === undefined ? undefined : proposal,
    unavailable: snap.unavailable.has(discussionId),
    readAgain: () => void store.read(discussionId),
    held,
    kindOf: host?.kindOfType ?? noKind,
    act,
    previews,
    ready,
    readError: packages.length > 0 ? read.error : null,
    overlaps: overlapAt >= 0 ? packages[overlapAt].key : null,
    state,
    go,
    plan: toPlan,
    accept,
    reject: (reason) => {
      const text = reason.trim();
      return held ? after(acts.rejectAll(store, held, withReason(at, text), () => text !== "" && onSay(text))) : Promise.resolve(false);
    },
    leaveOut: (rowKey) => held && void acts.decideRows(store, held, leaveOutKeys(held, rowKey), "reject"),
    takeBack: (rowKey) => held && void acts.decideRows(store, held, takeBackKeys(held, rowKey), "reopen"),
    // DPR-FR-DQSY: it continues the act that stopped, and no other one.
    tryAgain: () => {
      if (!held) return;
      if (state.stopped === "go") return go();
      if (state.stopped === "plan") return toPlan();
      if (state.stopped === "accept" || state.stopped === "approve") return accept(state.stopped === "approve");
      if (failed.length > 0) void after(acts.retryRows(store, held, failed));
    },
  };
}
