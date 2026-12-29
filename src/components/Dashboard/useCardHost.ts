/**
 * What the cards of the conversation read and call
 * (`DCC-decision-cards.md`), from the loaders of the Dashboard. The Dashboard,
 * the **Project** view of a document tab, and the small window of the agent
 * build it in the same way.
 */
import { useCallback, useMemo } from "react";

import type { SideThing } from "../../state/dashboardView";
import type { EditSessionStore } from "../../state/editSessions";
import type { DecisionContext } from "../../types/conversation";
import type { ProjectAgent } from "../../types";
import type { CardHost } from "./cards/DecisionCard";
import type { Conversation } from "./talk/useConversation";
import type { DashboardData } from "./useDashboardData";

export function useCardHost({
  conversation,
  data,
  sessions,
  agents,
  here = null,
  shown = here,
  shownProposal = null,
  shownDrift = null,
  onShow,
  onLimit,
  onDiscuss,
  onSay,
  onDecided,
}: {
  conversation: Conversation;
  data: DashboardData;
  sessions: EditSessionStore;
  agents: readonly ProjectAgent[];
  here?: string | null;
  shown?: string | null;
  shownProposal?: string | null;
  shownDrift?: string | null;
  onShow: (thing: SideThing) => void;
  onLimit: (at: DecisionContext) => void;
  onDiscuss: (text: string) => void;
  onSay: (text: string, discussionId: string) => unknown;
  /** Called after the core took a decision of a card. */
  onDecided?: () => void;
}): CardHost {
  const discussionId = conversation.thread?.id ?? "";
  const { entries } = conversation;
  const inbox = data.inbox.state.data;
  const state = data.state.state.data;
  const plan = data.plan.state.data;
  const brief = data.brief.state.data;
  const index = data.index.state.data;
  const { refreshAll } = data;
  const onChanged = useCallback(() => {
    refreshAll();
    onDecided?.();
  }, [refreshAll, onDecided]);
  return useMemo(
    () => ({
      discussionId,
      inbox,
      entries,
      state,
      plan,
      brief,
      index,
      sessions,
      agents,
      here,
      shown,
      shownProposal,
      shownDrift,
      onShow,
      onLimit,
      onDiscuss,
      onSay,
      onChanged,
    }),
    [discussionId, inbox, entries, state, plan, brief, index, sessions, agents, here, shown, shownProposal, shownDrift, onShow, onLimit, onDiscuss, onSay, onChanged],
  );
}
