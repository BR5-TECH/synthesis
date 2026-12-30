/**
 * The backend of the Dashboard tests: fixed answers for each command that the
 * page and its cards send, and the calls that they made. A command that no test
 * expects is refused. Tests only.
 */
import { act } from "@testing-library/react";
import type { Mock } from "vitest";

import { resetAgentRegistry } from "../state/agentRegistry";
import { resetBatchDecisionForTest } from "../state/batchDecision";
import { resetConflictsForTest } from "../state/conflicts";
import { resetDriftChecksForTest } from "../state/driftChecks";
import { resetDashboardRequestsForTest } from "../state/dashboardRequests";
import { resetDashboardViewForTest } from "../state/dashboardView";
import { resetDiscussionFocus } from "../state/discussionFocus";
import { clearAllDiscussionSessions } from "../state/discussionSession";
import { resetEditorViews } from "../state/editorViews";
import { resetEditDestinationsForTest } from "../state/editDestinations";
import { resetFactoryTabsForTest } from "../state/factoryTabs";
import { setMessageSubject } from "../state/messageSubject";
import { resetPromptProposals } from "../state/promptProposals";
import { resetProposalHunks } from "../state/proposalHunks";
import { clearQuestionSets } from "../state/questionSets";
import { resetProposalActsForTest } from "../state/mapPlan/proposalActs";
import { resetReadTextsForTest } from "../state/mapPlan/readTexts";
import { resetToasts } from "../state/toasts";
import { resetMapPlanFallbackForTest } from "../components/MapPlanProposal";
import { resetLogBufferForTest } from "../logging";
import type { Comment, Discussion, FactoryState, InboxItem } from "../types";
import type { DecisionEntry, DueReminder, TimelineDay, Topic } from "../types/conversation";
import type { FactoryBrief } from "../types/factoryBrief";
import { projectAgent } from "./editorAgentsFixtures";
import { factoryState, gaps, hldIndex, PLAN_DOC, settings, spend } from "./factoryFixtures";

export type Listeners = Record<string, ((event: { payload: unknown }) => void)[]>;

/** The time of the page in each test: Saturday 26 December 2026, 13:00 local time. */
export const NOW = new Date(2026, 11, 26, 13, 0);
export const ago = (minutes: number) => new Date(NOW.getTime() - minutes * 60_000).toISOString();

export const THREAD_ID = "floor-1";
const GERALD = { kind: "agent" as const, agentId: "g", handle: "Gerald", title: "" };

let count = 0;
export function said(who: "me" | "gerald", body: string, minutes: number, extra: Partial<Comment> = {}): Comment {
  count += 1;
  return {
    id: `c${count}`,
    author: who === "me" ? { kind: "human", login: "me" } : GERALD,
    body,
    quotes: [],
    attachments: [],
    createdAt: ago(minutes),
    ...extra,
  } as Comment;
}

export interface DashboardBackend {
  comments: Comment[];
  entries: DecisionEntry[];
  topics: Topic[];
  timeline: TimelineDay[];
  inbox: InboxItem[];
  state: FactoryState;
  brief: Partial<FactoryBrief>;
  reminders: DueReminder[];
  layout: Record<string, unknown>;
  /** The count of the comments before the newest part. */
  earlier: number;
  /** An answer of one command: a value, or a function of its arguments. */
  answers: Record<string, unknown>;
  calls: (cmd: string) => Record<string, unknown>[];
  emit: (name: string, payload?: unknown) => void;
  thread: () => Discussion;
}

/** A refusal of a command, for `answers`. */
export const refuse = (code: string, message = code) => () => Promise.reject({ code, message });

export function dashboardBackend(invokeMock: Mock, listeners: Listeners): DashboardBackend {
  count = 0;
  for (const name of Object.keys(listeners)) delete listeners[name];
  resetLogBufferForTest();
  resetAgentRegistry();
  resetBatchDecisionForTest();
  resetConflictsForTest();
  resetDriftChecksForTest();
  resetDashboardRequestsForTest();
  resetDashboardViewForTest();
  resetDiscussionFocus();
  clearAllDiscussionSessions();
  resetEditorViews();
  resetEditDestinationsForTest();
  resetFactoryTabsForTest();
  setMessageSubject(null);
  resetPromptProposals();
  resetProposalHunks();
  clearQuestionSets();
  resetToasts();
  resetMapPlanFallbackForTest();
  resetProposalActsForTest();
  resetReadTextsForTest();

  const backend: DashboardBackend = {
    comments: [],
    entries: [],
    topics: [],
    timeline: [],
    inbox: [],
    state: factoryState(),
    brief: {},
    reminders: [],
    layout: {},
    earlier: 0,
    answers: {},
    calls: (cmd) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>),
    emit: (name, payload = {}) => act(() => (listeners[name] ?? []).forEach((h) => h({ payload }))),
    thread: () =>
      ({
        id: THREAD_ID,
        target: { kind: "factory", surface: "floor", subject: null },
        fragmentTarget: null,
        comments: backend.comments,
        earlierComments: backend.earlier,
        resolved: false,
        createdAt: ago(60 * 24 * 30),
        updatedAt: ago(0),
      }) as Discussion,
  };
  const standard: Record<string, (args: Record<string, unknown>) => unknown> = {
    append_log_records: () => null,
    open_factory_discussion: () => backend.thread(),
    read_discussion: () => backend.thread(),
    list_discussions: () => [backend.thread()],
    read_discussion_page: () => ({ discussion: { ...backend.thread(), comments: [] }, comments: backend.comments, earlier: 0, later: 0 }),
    read_discussion_question_set: () => null,
    list_decisions: ({ from, to }) => {
      const at = (value: unknown) => Math.floor(Date.parse(String(value)) / 1000);
      return backend.entries.filter((e) => at(e.at) >= at(from) && (!to || at(e.at) <= at(to)));
    },
    list_open_topics: () => backend.topics,
    load_conversation_timeline: () => backend.timeline,
    list_due_reminders: () => backend.reminders,
    list_factory_inbox: () => backend.inbox,
    get_factory_state: () => backend.state,
    get_factory_brief: () => ({ since: ago(60 * 19), changed: [], maintainer: [], outside: [], focus: null, focusProposal: null, ...backend.brief }),
    mark_factory_brief_seen: () => null,
    get_factory_settings: () => settings(),
    load_factory_spend: (args) => spend({ scope: args.scope as never }),
    load_task_coverage: () => [],
    load_hld_index: () => hldIndex(),
    load_hld_gaps: () => ({ ...gaps(), unplanned: [], changedSincePlanned: [] }),
    load_delivery_milestones: () => ({
      source: { kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" },
      planName: "Plan",
      milestones: [
        { itemId: "m1", name: "Beta", due: "2027-03-31", release: "R1", current: true },
        { itemId: "m2", name: "GA", due: null, release: null, current: false },
      ],
      readAt: null,
      stale: false,
    }),
    get_delivery_source: () => ({ kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" }),
    load_artifact_contents_by_id: () => ({ body: JSON.stringify(PLAN_DOC), checksum: "c" }),
    load_layout_preferences: () => backend.layout,
    save_layout_preferences: () => null,
    list_project_agents: () => [projectAgent("Gerald", "g")],
    resolve_comment_author_identity: () => ({ kind: "human", login: "me" }),
    list_agent_turns: () => [],
    list_recoverable_agent_turn_failures: () => [],
    list_agent_turn_image_notices: () => [],
    list_map_plan_proposals: () => [],
    list_synthesis_conflicts: () => ({ conflicts: [], notices: [], joined: 0, plan: [] }),
    get_graduation_capacity: () => ({ limit: 2, inUse: 0, waitingForSlot: [] }),
    add_comment: (args) => {
      backend.comments = [...backend.comments, said("me", String(args.body), 0)];
      return backend.thread();
    },
  };
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    const answer = cmd in backend.answers ? backend.answers[cmd] : standard[cmd];
    if (answer === undefined) return Promise.reject(new Error(`unexpected ${cmd}`));
    const value = typeof answer === "function" ? (answer as (a: unknown) => unknown)(args) : answer;
    return Promise.resolve(value).then((v) => (v && typeof v === "object" ? structuredClone(v) : v));
  });
  return backend;
}
