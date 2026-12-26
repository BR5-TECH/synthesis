/**
 * What the cards of the conversation read and call
 * (`DCC-decision-cards.md`), from the loaders of the Dashboard. The Dashboard,
 * the **Project** view of a document tab, and the small window of the agent
 * build it in the same way.
 */
import { useMemo } from "react";

import type { SideThing } from "../../state/dashboardView";
import type { EditSessionStore } from "../../state/editSessions";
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
  onShow,
  onLimit,
  onDiscuss,
}: {
  conversation: Conversation;
  data: DashboardData;
  sessions: EditSessionStore;
  agents: readonly ProjectAgent[];
  here?: string | null;
  onShow: (thing: SideThing) => void;
  onLimit: () => void;
  onDiscuss: (text: string) => void;
}): CardHost {
  const discussionId = conversation.thread?.id ?? "";
  const { entries } = conversation;
  const inbox = data.inbox.state.data;
  const state = data.state.state.data;
  const plan = data.plan.state.data;
  const brief = data.brief.state.data;
  const index = data.index.state.data;
  const { refreshAll } = data;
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
      onShow,
      onLimit,
      onDiscuss,
      onChanged: refreshAll,
    }),
    [discussionId, inbox, entries, state, plan, brief, index, sessions, agents, here, onShow, onLimit, onDiscuss, refreshAll],
  );
}
