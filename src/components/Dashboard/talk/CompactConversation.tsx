/**
 * The Dashboard conversation outside the Dashboard: the **Project** view of a
 * document tab (`DDS-task-discussion.md` DDS-FR-DKNF) and the small window of
 * the agent (`GPR-gerald-presence.md` GPR-FR-IADA). It has the messages, the
 * cards, and the composer with its unsent text. It has no timeline, no project
 * line, and no rest view.
 */
import { useCallback, useEffect, useState } from "react";

import { useDefaultAgentName } from "../../../state/defaultAgentName";
import type { SideThing } from "../../../state/dashboardView";
import { focusDiscussion } from "../../../state/discussionFocus";
import { getDiscussionSession, setComposerBody } from "../../../state/discussionSession";
import type { EditSessionStore } from "../../../state/editSessions";
import { useReadMark } from "../../../state/newMessages";
import { readMessageSubject, setMessageSubject, type MessageSubject } from "../../../state/messageSubject";
import type { DecisionContext, DecisionEntry } from "../../../types/conversation";
import { SpendDialog } from "../line/SpendDialog";
import { useCardHost } from "../useCardHost";
import { useDashboardData, useOpenTopics } from "../useDashboardData";
import { useDropTopic } from "./useDropTopic";
import { useSayIn } from "./useSayIn";
import { ConversationView } from "./ConversationView";
import { useConversation } from "./useConversation";

/** The newest messages that show at first. The way to the others is the Dashboard. */
const SHOWN = 30;

export function CompactConversation({
  owner,
  sessions,
  subject,
  here,
  onShow,
}: {
  owner: string;
  sessions: EditSessionStore;
  /** DDS-FR-DKNF, GPR-FR-AAVO: what the next message is about, unless the author chose another subject. */
  subject: MessageSubject | null;
  /** The document of the tab, in a document tab. */
  here?: string;
  /** Open a thing. The host has no side of its own, so it opens a tab. */
  onShow: (thing: SideThing) => void;
}) {
  const agent = useDefaultAgentName();
  const data = useDashboardData();
  const conversation = useConversation();
  const { topics, refresh: refreshTopics } = useOpenTopics();
  const dropTopic = useDropTopic(refreshTopics);
  const [limitAt, setLimitAt] = useState<DecisionContext | null>(null);
  const id = conversation.thread?.id ?? null;
  useReadMark(conversation.thread?.comments[conversation.thread.comments.length - 1] ?? null);

  const label = subject?.label ?? null;
  useEffect(() => {
    if (!subject || readMessageSubject() !== null) return;
    setMessageSubject(subject);
    return () => {
      if (readMessageSubject() === subject) setMessageSubject(null);
    };
    // The label names the subject.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [label]);

  const quote = useCallback(
    (text: string) => {
      if (!id) return;
      const typed = getDiscussionSession(id).body.trim();
      setComposerBody(id, typed ? `${typed}\n\n${text}` : text);
      focusDiscussion(id, "composer");
    },
    [id],
  );
  const { discussions } = conversation;
  const say = useCallback(
    (text: string) => {
      if (!id) return;
      // The text is not lost: it waits in the composer.
      void discussions.reply(id, text, [], []).catch(() => setComposerBody(id, text));
    },
    [id, discussions],
  );
  const sayIn = useSayIn(agent, discussions.agents);
  const host = useCardHost({
    conversation,
    data,
    sessions,
    agents: conversation.discussions.agents,
    here,
    onShow,
    onLimit: setLimitAt,
    onDiscuss: quote,
    onSay: (text, discussionId) => (discussionId === id ? say(text) : void sayIn(discussionId, text)),
    onDecided: useCallback(() => {
      if (id) focusDiscussion(id, "composer");
    }, [id]),
  });
  const openEntry = useCallback(
    ({ subject: { kind, ref } }: DecisionEntry) => {
      if (!ref) return;
      if (kind === "file") onShow({ kind: "document", path: ref });
      else if (kind === "run") onShow({ kind: "run", runId: ref, view: "run" });
      else if (kind === "item") onShow({ kind: "change_request", itemId: ref });
      else if (kind === "milestone") onShow({ kind: "milestone", itemId: ref });
    },
    [onShow],
  );

  if (!conversation.thread) {
    return (
      <div className="dash-failed" role={conversation.error ? "alert" : "status"}>
        <p>{conversation.error ? "The conversation could not be opened." : "Reading the conversation…"}</p>
        {conversation.error && (
          <button type="button" className="btn btn--default btn--sm" onClick={conversation.retry}>
            Try again
          </button>
        )}
      </div>
    );
  }
  const current = data.milestones.state.data?.milestones.find((m) => m.current) ?? null;
  return (
    <div className="dash-talk dash-talk--compact">
      <ConversationView
        conversation={conversation}
        host={host}
        owner={owner}
        placeholder={`Message ${agent}`}
        visibleFrom={Math.max(0, conversation.thread.comments.length - SHOWN)}
        topics={topics}
        onDropTopic={dropTopic}
        onOpenEntry={openEntry}
      />
      {limitAt && (
        <SpendDialog
          milestone={current ? { itemId: current.itemId, name: current.name, release: current.release ?? null } : null}
          decidedAt={limitAt}
          onClose={() => setLimitAt(null)}
          onSaved={data.refreshAll}
        />
      )}
    </div>
  );
}
