/**
 * The operations of the Dashboard conversation: the topics
 * (`TPL-conversation-topics.md`), the timeline with the decision record
 * (`CTL-conversation-timeline.md`), and the facts of a run for a card
 * (`FOR-factory-orchestrator.md` FOR-FR-OHEK).
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import type {
  DecisionEntry,
  DiscussionPage,
  DueReminder,
  RunChangeFacts,
  TimelineDay,
  Topic,
} from "../types/conversation";

/** TPL-FR-UYFW: `"list open topics"`. */
export const listOpenTopics = () => invoke<Topic[]>("list_open_topics");

/** TPL-FR-QHKG: `"drop conversation topic (topic_id)"`. */
export const dropConversationTopic = (topicId: string) =>
  invoke<Topic>("drop_conversation_topic", { topicId });

/** CTL-FR-XVQH: `"load conversation timeline"`. */
export const loadConversationTimeline = () => invoke<TimelineDay[]>("load_conversation_timeline");

/** CTL-FR-TXES: `"read discussion page (discussion_id, before, around, limit)"`. */
export const readDiscussionPage = (
  discussionId: string,
  at: { before?: string; around?: string },
  limit: number,
) =>
  invoke<DiscussionPage>("read_discussion_page", {
    discussionId,
    before: at.before ?? null,
    around: at.around ?? null,
    limit,
  });

/** CTL-FR-EMMK: `"list decisions (from, to)"`. */
export const listDecisions = (from: string, to?: string) =>
  invoke<DecisionEntry[]>("list_decisions", { from, to: to ?? null });

/** PST-FR-12: `"list due reminders"`. */
export const listDueReminders = () => invoke<DueReminder[]>("list_due_reminders");

/** FOR-FR-OHEK: `"get run change facts (run_id)"`. */
export const getRunChangeFacts = (runId: string) =>
  invoke<RunChangeFacts>("get_run_change_facts", { runId });
