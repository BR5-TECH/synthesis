/**
 * The data and the decisions of the roadmap proposal tab
 * (`RMP-roadmap-proposal.md`): the proposals of the roadmap discussion through
 * the review store of the tab (MPV-FR-CZDO), the Factory state, the HLD gaps,
 * the plan, and the delivery state of each milestone.
 *
 * Each decision of a row is one call of the review store. **Accept feature**
 * accepts the row and then approves the new plan item (RMP-FR-AZRJ): the author
 * makes one decision.
 */
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { factoryErrorCode } from "../../state/factoryErrors";
import { loadFactoryPlan, type FactoryPlan } from "../../state/factoryPlan";
import { showFactoryDone, showFactoryRefusal, showStatusNotSet } from "../../state/factoryToasts";
import { useHldIndex } from "../../state/hldIndex";
import type { DeliveryMilestones, FactoryState, HldGaps, HldIndex, MapPlanProposal } from "../../types";
import { useMapPlan } from "../MapPlanProposal";
import { rowId } from "../../state/mapPlan/derive";
import { useFactoryLoad, type FactoryLoad } from "../Factory/useFactoryLoad";
import { acceptedItemId, featureCards, sourceOf, type FeatureCard } from "./roadmapModel";

export interface Roadmap {
  discussionId: string;
  /** Null until the first read lands. */
  proposals: MapPlanProposal[] | null;
  unavailable: boolean;
  cards: FeatureCard[];
  state: FactoryLoad<FactoryState>;
  gaps: FactoryLoad<HldGaps>;
  plan: FactoryLoad<FactoryPlan | null>;
  milestones: FactoryLoad<DeliveryMilestones>;
  index: HldIndex;
  busy: (card: FeatureCard) => boolean;
  refusal: (card: FeatureCard) => string | null;
  /** RMP-FR-VIBD: the items whose approval was refused after the accept. */
  notApproved: ReadonlySet<string>;
  /** The items whose approval or revoke is in flight: a second press sends nothing. */
  approving: ReadonlySet<string>;
  accept: (card: FeatureCard) => Promise<void>;
  reject: (card: FeatureCard) => Promise<void>;
  reopen: (card: FeatureCard) => Promise<void>;
  approve: (itemId: string) => Promise<void>;
  revoke: (itemId: string) => Promise<void>;
}

/** RMP-FR-AZRJ / RMP-FR-VIBD: approve a plan item with the plan revision of now. */
async function approveNow(itemId: string) {
  const state = await api.getFactoryState();
  return api.approveFactoryItem(itemId, state.planRevision);
}

export function useRoadmap(discussionId: string): Roadmap {
  const { store } = useMapPlan();
  useSyncExternalStore(store.subscribe, store.getVersion);
  // RMP-FR-RBLK: the store reads the proposals and follows
  // `"map plan proposals changed"` for the discussion.
  useEffect(() => {
    const release = store.retain();
    store.want(discussionId);
    return release;
  }, [store, discussionId]);
  const snap = store.snapshot();
  const held = snap.proposals.get(discussionId) ?? null;
  const proposals = useMemo(() => (held ? held.map((p) => store.viewOf(p)) : null), [held, store, snap]);
  const cards = useMemo(() => featureCards(proposals ?? []), [proposals]);

  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: true, events: ["factory"] });
  const gaps = useFactoryLoad("hld_gaps", api.loadHldGaps, { enabled: true, events: ["hld", "factory"] });
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: true, events: ["factory"] });
  const loadMilestones = useCallback(() => api.loadDeliveryMilestones(false), []);
  const milestones = useFactoryLoad("delivery_milestones", loadMilestones, { enabled: true, events: ["factory"] });
  const index = useHldIndex(true);
  const [notApproved, setNotApproved] = useState<ReadonlySet<string>>(new Set());
  const [approving, setApproving] = useState<ReadonlySet<string>>(new Set());
  // The guard reads the set of now, not the set of the render that made the callback.
  const inFlight = useRef(new Set<string>());
  const hold = useCallback((itemId: string): boolean => {
    if (inFlight.current.has(itemId)) return false;
    inFlight.current.add(itemId);
    setApproving(new Set(inFlight.current));
    return true;
  }, []);
  const release = useCallback((itemId: string) => {
    inFlight.current.delete(itemId);
    setApproving(new Set(inFlight.current));
  }, []);

  const decideRow = useCallback(
    (card: FeatureCard, action: "accept" | "reject" | "reopen") =>
      store.decide(card.discussionId, card.proposalId, card.row.key, action),
    [store],
  );

  const approve = useCallback(async (itemId: string) => {
    if (!hold(itemId)) return;
    try {
      const answer = await approveNow(itemId);
      setNotApproved((s) => {
        const next = new Set(s);
        next.delete(itemId);
        return next;
      });
      if (!showStatusNotSet(answer, () => void approve(itemId))) showFactoryDone("Feature approved");
      logInfo(["frontend"], "roadmap feature approved", {});
    } catch (e) {
      setNotApproved((s) => new Set(s).add(itemId));
      logWarn(["frontend"], "roadmap feature approval refused", { code: factoryErrorCode(e) });
      showFactoryRefusal("Added to the plan, not approved", e);
    } finally {
      release(itemId);
    }
  }, [hold, release]);

  const accept = useCallback(
    async (card: FeatureCard) => {
      logInfo(["frontend"], "roadmap feature accept started", { rowKind: card.row.kind });
      const ok = await decideRow(card, "accept");
      if (!ok) return;
      const proposal = store.proposalOf(card.discussionId, card.proposalId);
      const row = proposal?.rows.find((r) => r.key === card.row.key);
      const itemId = row && proposal ? acceptedItemId(row, sourceOf(proposal)) : null;
      // A failed row shows its own failure: there is nothing to approve.
      if (!itemId) return;
      await approve(itemId);
    },
    [decideRow, store, approve],
  );

  const revoke = useCallback(async (itemId: string) => {
    if (!hold(itemId)) return;
    try {
      const answer = await api.revokeFactoryApproval(itemId);
      if (showStatusNotSet(answer, () => void revoke(itemId))) return;
      showFactoryDone("Approval revoked", "The feature stays in the plan.");
    } catch (e) {
      logWarn(["frontend"], "roadmap approval revoke refused", { code: factoryErrorCode(e) });
      showFactoryRefusal("Approval not revoked", e);
    } finally {
      release(itemId);
    }
  }, [hold, release]);

  return {
    discussionId,
    proposals,
    unavailable: snap.unavailable.has(discussionId),
    cards,
    state,
    gaps,
    plan,
    milestones,
    index,
    busy: (card) => snap.busy.has(rowId(card.proposalId, card.row.key)),
    refusal: (card) => snap.refusals.get(rowId(card.proposalId, card.row.key)) ?? null,
    notApproved,
    approving,
    accept,
    reject: async (card) => void (await decideRow(card, "reject")),
    reopen: async (card) => void (await decideRow(card, "reopen")),
    approve,
    revoke,
  };
}
