/**
 * The Dashboard conversation, as every surface that shows it reads it
 * (`DSH-dashboard.md` DSH-FR-QPZM, DSH-FR-QJEY, DSH-FR-IIZX): the one discussion
 * of the surface `floor`, in parts, with the decisions of the author between
 * its messages.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import * as api from "../../../api";
import { listenProject } from "../../../projectEvents";
import { useDiscussions, type UseDiscussionsResult } from "../../../hooks/useDiscussions";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { useMessageSubject } from "../../../state/messageSubject";
import { isForAgentAlone } from "../../../text/factoryEvent";
import type { Discussion, FactoryDiscussionTarget } from "../../../types";
import type { DecisionEntry } from "../../../types/conversation";
import { noteConversation } from "./focusComposer";
import { mergeEarlier, mergeLater, mergeNewest, type Held } from "./talkModel";

export const CONVERSATION_TARGET: FactoryDiscussionTarget = { kind: "factory", surface: "floor", subject: null };

export const TIMELINE_CHANGED = "conversation-timeline-changed";

const PART = 100;

export interface Conversation {
  /** The discussion with the comments that are held, or null until it is read. */
  thread: Discussion | null;
  discussions: UseDiscussionsResult;
  earlier: number;
  later: number;
  entries: DecisionEntry[];
  /** The conversation could not be opened. */
  error: string | null;
  retry: () => void;
  loadEarlier: () => Promise<void>;
  loadLater: () => Promise<void>;
  /** DSH-FR-IIZX: hold the part around one comment. It answers whether the comment is there. */
  reach: (commentId: string) => Promise<boolean>;
  /** Hold the newest part again. */
  toNewest: () => void;
}

export function useConversation(): Conversation {
  const subject = useMessageSubject();
  const selection = subject?.selection;
  const discussions = useDiscussions(CONVERSATION_TARGET, true, undefined, { selection });
  const [id, setId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [held, setHeld] = useState<Held | null>(null);
  const [entries, setEntries] = useState<DecisionEntry[]>([]);
  const { retryLoad } = discussions;

  // FDS-FR-ZIGT: the discussion exists for each project. The core opens it where it does not.
  useEffect(() => {
    let live = true;
    api.openFactoryDiscussion(CONVERSATION_TARGET).then(
      (discussion) => {
        if (!live) return;
        logInfo(["frontend"], "dashboard conversation opened", { comments: discussion.comments.length });
        noteConversation(discussion.id);
        setId(discussion.id);
        setError(null);
        retryLoad();
      },
      (e: unknown) => {
        logWarn(["frontend"], "dashboard conversation not opened", { code: factoryErrorCode(e) });
        if (live) setError(factoryErrorCode(e));
      },
    );
    return () => {
      live = false;
    };
  }, [attempt, retryLoad]);

  const newest = discussions.discussions.find((d) => d.thread.id === id)?.thread ?? null;
  useEffect(() => {
    if (newest) setHeld((now) => mergeNewest(now, { comments: newest.comments, earlier: newest.earlierComments ?? 0 }));
  }, [newest]);

  /** The read that runs now, or null. A scroll starts no second one, and a request of the author waits for it. */
  const reading = useRef<Promise<unknown> | null>(null);
  const page = useCallback(
    async (at: { before?: string; around?: string }, waits = false) => {
      while (waits && reading.current) await reading.current;
      if (!id || reading.current) return null;
      const read = api.readDiscussionPage(id, at, PART).catch((e: unknown) => {
        logWarn(["frontend"], "a part of the conversation could not be read", { code: factoryErrorCode(e) });
        return null;
      });
      reading.current = read;
      const answer = await read;
      if (reading.current === read) reading.current = null;
      return answer;
    },
    [id],
  );
  const heldRef = useRef(held);
  heldRef.current = held;

  const loadEarlier = useCallback(async () => {
    const first = heldRef.current?.comments[0];
    if (!first || heldRef.current?.earlier === 0) return;
    const read = await page({ before: first.id });
    if (read) setHeld((now) => (now ? mergeEarlier(now, read) : now));
  }, [page]);
  const loadLater = useCallback(async () => {
    const comments = heldRef.current?.comments ?? [];
    const last = comments[comments.length - 1];
    if (!last || heldRef.current?.later === 0) return;
    const read = await page({ around: last.id });
    if (read) setHeld((now) => (now ? mergeLater(now, read) : now));
  }, [page]);
  const reach = useCallback(
    async (commentId: string) => {
      if (heldRef.current?.comments.some((c) => c.id === commentId)) return true;
      const read = await page({ around: commentId }, true);
      if (!read) return false;
      setHeld({ comments: read.comments, earlier: read.earlier, later: read.later });
      return read.comments.some((c) => c.id === commentId);
    },
    [page],
  );
  const toNewest = useCallback(() => {
    if (newest) setHeld({ comments: newest.comments, earlier: newest.earlierComments ?? 0, later: 0 });
  }, [newest]);

  // DSH-FR-SFTB: the decisions since the first message that is held.
  const from = held?.comments[0]?.createdAt ?? null;
  const ready = held !== null;
  useEffect(() => {
    if (!ready) return;
    let live = true;
    const read = () =>
      void api.listDecisions(from ?? new Date(Date.now() - 7 * 86_400_000).toISOString()).then(
        (list) => live && setEntries(list ?? []),
        (e: unknown) => logWarn(["frontend"], "the decisions could not be read", { code: factoryErrorCode(e) }),
      );
    read();
    const pending = listenProject(TIMELINE_CHANGED, read);
    return () => {
      live = false;
      void pending.then((un) => un()).catch(() => {});
    };
  }, [from, ready]);

  // DSH-FR-CCGI, DCC-FR-BFIX: a line for the agent alone is no message.
  const thread = useMemo(
    () => (newest && held ? { ...newest, comments: held.comments.filter((c) => !isForAgentAlone(c)), earlierComments: held.earlier } : null),
    [newest, held],
  );
  return {
    thread,
    discussions,
    earlier: held?.earlier ?? 0,
    later: held?.later ?? 0,
    entries,
    error,
    retry: useCallback(() => setAttempt((n) => n + 1), []),
    loadEarlier,
    loadLater,
    reach,
    toNewest,
  };
}
