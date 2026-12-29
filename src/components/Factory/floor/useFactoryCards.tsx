/**
 * The cards that a comment of a Factory discussion carries
 * (`FFL-factory-floor.md`): a queue proposal (FFL-FR-KHTZ), a focus proposal
 * (FFL-FR-NFED), a start proposal (FFL-FR-MFIK), a pause (FFL-FR-OWSW), and the
 * line of a plan proposal that adds an item (FFL-FR-UJEJ). The column of each
 * Factory tab and the Dashboard conversation draw them in the same way.
 */
import { useCallback, useEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from "react";

import * as api from "../../../api";
import { onFactoryBriefChanged } from "../../../factoryEvents";
import { logWarn } from "../../../logging";
import { factoryErrorCode } from "../../../state/factoryErrors";
import type { FactoryPlan } from "../../../state/factoryPlan";
import type { Comment, FactoryState, FactorySurface } from "../../../types";
import type { FocusProposal } from "../../../types/factoryBrief";
import { useMapPlan } from "../../MapPlanProposal/host";
import { taskLabels } from "../tabs/tabModel";
import { addsPlanItem, pausedBy, planProposalIds, PROPOSED_LINE, reportsPause } from "./floorModel";
import { FocusProposalCard } from "./FocusProposalCard";
import { PauseRow } from "./PauseRow";
import { QueueProposalCard } from "./QueueProposalCard";
import { RunStartCard } from "./RunStartCard";

export function useFactoryCards({
  thread: shownThread,
  surface,
  factory,
  plan: planData,
  onDiscuss: seedComposer,
  onChanged: refreshState,
  proposedLine = true,
}: {
  /** The discussion that shows, or null. */
  thread: string | null;
  surface: FactorySurface;
  factory: FactoryState | null;
  plan: FactoryPlan | null;
  /** A quote for the composer. */
  onDiscuss: (text: string) => void;
  onChanged: () => void;
  /** FFL-FR-UJEJ: false where the card of a proposal says itself what each act does. */
  proposedLine?: boolean;
}): (comment: Comment) => ReactNode {
  // FFL-FR-UJEJ: the plan proposals of the shown thread, as the review of
  // MPV-map-proposal-review.md reads them for their summary rows.
  const { store: reviews } = useMapPlan();
  const reviewSnapshot = useSyncExternalStore(reviews.subscribe, reviews.snapshot, reviews.snapshot);
  const shownProposals = shownThread ? reviewSnapshot.proposals.get(shownThread) : null;
  const adding = useMemo(
    () => new Set((shownProposals ?? []).filter(addsPlanItem).map((p) => p.id)),
    [shownProposals],
  );

  const labels = useMemo(() => (factory ? taskLabels(factory, planData) : new Map<string, string>()), [factory, planData]);
  const label = useCallback(
    (id: string) => {
      const short = labels.get(id);
      const name = planData?.byId.get(id)?.name;
      return short && short !== id ? short : (name ?? id);
    },
    [labels, planData],
  );
  // FFL-FR-NFED: the focus proposal that waits, for the comment that names it.
  const [focusProposal, setFocusProposal] = useState<FocusProposal | null>(null);
  const onFloor = surface === "floor";
  useEffect(() => {
    if (!onFloor) return;
    let live = true;
    const read = () =>
      void Promise.resolve()
        .then(() => api.getFactoryBrief())
        .then(
          (brief) => live && setFocusProposal(brief?.focusProposal ?? null),
          (e: unknown) => logWarn(["frontend"], "focus proposal read failed", { code: factoryErrorCode(e) }),
        );
    read();
    const pending = onFactoryBriefChanged(read);
    return () => {
      live = false;
      void pending.then((un) => un()).catch(() => {});
    };
  }, [onFloor]);

  return useCallback(
    (comment: Comment): ReactNode => {
      const cards = (factory?.queueProposals ?? []).filter((p) => p.commentRef === comment.id);
      const starts = comment.attachments.flatMap((a) => (a.kind === "runStartProposal" ? [a.itemIds] : []));
      const pause = reportsPause(comment);
      const proposes = proposedLine && planProposalIds(comment).some((id) => adding.has(id));
      const focus = focusProposal?.commentRef === comment.id ? focusProposal : null;
      const decidedAt = shownThread ? { discussionId: shownThread, commentId: comment.id } : undefined;
      if (cards.length === 0 && starts.length === 0 && !pause && !proposes && !focus) return null;
      return (
        <>
          {cards.map((proposal) => (
            <QueueProposalCard
              key={proposal.id}
              proposal={proposal}
              planRevision={factory?.planRevision ?? proposal.planRevision}
              plan={planData}
              label={label}
              surface={surface}
              decidedAt={decidedAt}
              onDiscuss={seedComposer}
              onDecided={refreshState}
            />
          ))}
          {focus && <FocusProposalCard key={focus.id} proposal={focus} label={label} decidedAt={decidedAt} onDecided={() => { setFocusProposal(null); refreshState(); }} />}
          {starts.map((itemIds) => (
            <RunStartCard
              key={itemIds.join(" ")}
              itemIds={itemIds}
              factory={factory}
              label={label}
              surface={surface}
              onDiscuss={seedComposer}
            />
          ))}
          {proposes && (
            <p className="fac-floor__proposed" data-testid="floor-proposed-line">
              {PROPOSED_LINE}
            </p>
          )}
          {pause && <PauseRow by={pausedBy(comment)} paused={factory ? (factory.paused ?? null) : undefined} decidedAt={decidedAt} onResumed={refreshState} />}
        </>
      );
    },
    [factory, planData, label, surface, seedComposer, refreshState, adding, focusProposal, shownThread, proposedLine],
  );
}
