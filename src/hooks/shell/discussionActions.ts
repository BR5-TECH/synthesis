/**
 * The shell's half of the discussion route
 * (`CVP-conversation-presentation.md` CVP-FR-06, CVP-FR-54,
 * `TAB-tabs.md` TAB-FR-23, TAB-FR-QXMV).
 *
 * `revealDiscussion` (`../../state/revealDiscussion.ts`) decides where a
 * discussion goes. The closures here do the shell work for each branch: open or
 * focus a conversation tab, open the owner surface of an artifact or a draft,
 * bind a note's tab to the discussion its opening post created, and close the
 * conversation tabs that a deletion makes meaningless.
 *
 * Plain closures rather than a hook, like the other groups under `./`.
 */
import type { Dispatch, MutableRefObject, SetStateAction } from "react";

import { logDebug } from "../../logging";
import { noteOwnerDeleted } from "../../voice/voiceController";
import {
  clearDiscussionSession,
  getDiscussionSession,
} from "../../state/discussionSession";
import type { EditSessionStore } from "../../state/editSessions";
import type { SpecMapSessionStore } from "../../state/specMap/session";
import {
  revealDiscussion as route,
  revealKey,
  type DiscussionReveal,
  type RevealOutcome,
} from "../../state/revealDiscussion";
import {
  discussionTargetKey,
  type Discussion,
  type FactoryDiscussionTarget,
  type FactoryTabTarget,
  type OpenableArtifact,
  type Tab,
} from "../../types";
import { conversationTabId, neverEmpty, fragmentSurfaceFor } from "./tabRecords";
import {
  changeColumn,
  documentColumn,
  fileColumn,
  factoryKindColumn,
  setColumnHidden,
} from "../../state/discussionColumn";
import { openFactoryTab } from "../../state/factoryTabs";
import {
  openCollectionDocumentById,
  requestDocumentDiscussion,
} from "../../state/documentRoutes";
import {
  openOpenSpecChange,
  requestChangeDiscussion,
} from "../../state/openspec/changeRoutes";

export interface DiscussionActionDeps {
  tabsRef: MutableRefObject<Tab[]>;
  setTabs: Dispatch<SetStateAction<Tab[]>>;
  setActiveTab: Dispatch<SetStateAction<string>>;
  activateTab: (id: string) => void;
  openArtifact: (item: OpenableArtifact) => void;
  openDraft: (draft: { id: string; name: string }) => void;
  /** SMP-FR-QHBV: open or focus the Map tab. */
  openMap: () => void;
  /** CMP-FR-SGFN: open or focus the Dashboard. */
  goHome: () => void;
  /** SMP-FR-QHBV: the map session, whose column shows the thread. */
  specMap: SpecMapSessionStore;
  sessions: EditSessionStore;
  setFocusThread: (
    thread: { artifactId: string; threadId: string } | null,
  ) => void;
}

export interface DiscussionActions {
  /** The one route every reveal calls. */
  revealDiscussion: (reveal: DiscussionReveal) => RevealOutcome;
  /** Turn a note's opening tab into the tab of the discussion it created. */
  bindConversationTab: (tabId: string, discussion: Discussion) => void;
  /** NTS-FR-30 / CVP-FR-61: the note is gone, so its tab is too. */
  dropNoteConversationTab: (noteId: string) => void;
}

function basename(path: string): string {
  const cut = path.lastIndexOf("/");
  return cut === -1 ? path : path.slice(cut + 1);
}

/**
 * CVP-FR-57: the one name of a conversation, `Chat: <owner>`. An artifact is
 * named by its file name, as its Editor tab is.
 */
export function chatName(reveal: DiscussionReveal): string {
  const owner =
    reveal.target.kind === "artifact"
      ? basename(reveal.ownerLabel)
      : reveal.ownerLabel;
  return `Chat: ${owner}`;
}

/** Whether a conversation tab is the one showing this discussion. */
export function tabShows(tab: Tab, reveal: DiscussionReveal): boolean {
  if (tab.kind !== "conversation") return false;
  if (reveal.discussionId && tab.threadId === reveal.discussionId) return true;
  return (
    reveal.target.kind === "note" &&
    tab.noteId !== undefined &&
    tab.noteId === reveal.target.noteId
  );
}

/** The tab that docks a Factory thread, or null for the Dashboard conversation. A batch has no tab. */
export function factoryTabOf(target: FactoryDiscussionTarget, discussionId: string | null): FactoryTabTarget | null {
  const { surface, subject } = target;
  switch (surface) {
    case "reconcile":
      return { kind: "reconcile" };
    case "intake":
      return subject ? { kind: "request", requestId: subject } : null;
    case "roadmap":
      return discussionId ? { kind: "roadmap", discussionId, subject } : null;
    case "feature":
      return subject ? { kind: "plan_feature", itemId: subject } : null;
    case "change_request":
      return subject ? { kind: "change_request", itemId: subject } : null;
    case "run":
    case "failure":
      return subject ? { kind: "run", runId: subject } : null;
    case "merge":
      return subject ? { kind: "merge", itemId: subject } : null;
    default:
      return null;
  }
}

export function createDiscussionActions(
  deps: DiscussionActionDeps,
): DiscussionActions {
  const {
    tabsRef,
    setTabs,
    setActiveTab,
    activateTab,
    openArtifact,
    openDraft,
    openMap,
    goHome,
    specMap,
    sessions,
    setFocusThread,
  } = deps;

  const findConversationTab = (reveal: DiscussionReveal): string | null =>
    tabsRef.current.find((t) => tabShows(t, reveal))?.id ?? null;

  /**
   * TAB-FR-QXMV: open the conversation tab at the end of the strip, or focus the
   * one that already shows the discussion. The test runs inside the updater, so
   * two requests landing before a render leave one tab (TAB-FR-23).
   */
  const openConversationTab = (reveal: DiscussionReveal) => {
    const label = chatName(reveal);
    const fresh: Tab = {
      id: conversationTabId(revealKey(reveal)),
      label,
      tooltip: reveal.subject,
      kind: "conversation",
      threadId: reveal.discussionId,
      noteId: reveal.target.kind === "note" ? reveal.target.noteId : undefined,
      ownerTarget: reveal.target,
      ownerLabel: reveal.ownerLabel,
      subject: reveal.subject,
    };
    setTabs((ts) => {
      const held = ts.find((t) => tabShows(t, reveal));
      if (!held) return [...ts, fresh];
      const next: Tab = {
        ...held,
        label,
        tooltip: reveal.subject,
        threadId: held.threadId ?? reveal.discussionId,
        ownerTarget: reveal.target,
        ownerLabel: reveal.ownerLabel,
        subject: reveal.subject,
      };
      const same =
        next.label === held.label &&
        next.tooltip === held.tooltip &&
        next.threadId === held.threadId &&
        next.ownerLabel === held.ownerLabel &&
        next.subject === held.subject;
      return same ? ts : ts.map((t) => (t === held ? next : t));
    });
    const existing = findConversationTab(reveal);
    activateTab(existing ?? fresh.id);
  };

  /**
   * CMP-FR-10 / CMP-FR-11 / CMT-FR-36: open the owner and land on the
   * discussion. The file's column is shown, and a fragment discussion also puts
   * the tab on a surface that marks its fragment, before the tab opens, so the
   * Editor mounts already showing both. The pending focus the route already
   * holds is what lands focus when the discussion's surface mounts.
   */
  const openOwner = (reveal: DiscussionReveal) => {
    const { target } = reveal;
    if (target.kind === "artifact") {
      const id = target.artifactId;
      sessions.update(id, {
        ...(reveal.fragmentTarget ? fragmentSurfaceFor(id) : {}),
        ...(reveal.resolved ? { resolvedOpen: true } : {}),
      });
      setColumnHidden(fileColumn(id), false);
      openArtifact({ id, name: basename(id) });
      if (reveal.discussionId) {
        setFocusThread({ artifactId: id, threadId: reveal.discussionId });
      }
      return;
    }
    if (target.kind === "draft") {
      openDraft({ id: target.draftId, name: reveal.ownerLabel });
      return;
    }
    // SMP-FR-QHBV / CVP-FR-54: a Map thread opens or focuses the Map tab, shows
    // its Discussion column, and selects the thread.
    if (target.kind === "map") {
      if (reveal.discussionId) {
        specMap.revealThread(reveal.discussionId, reveal.resolved ?? false);
      } else {
        specMap.setDiscussionVisible(true);
      }
      openMap();
      return;
    }
    // CVP-FR-TFRD: a change owner is shown in its change workspace tab on its
    // stream. The tab is opened or focused, and selects the discussion. A
    // fragment discussion selects the file it is about.
    if (target.kind === "change") {
      if (reveal.discussionId) {
        requestChangeDiscussion(discussionTargetKey(target), reveal.discussionId);
      }
      setColumnHidden(changeColumn(target.streamId, target.change), false);
      openOpenSpecChange({ kind: "stream", streamId: target.streamId }, target.change, {
        file: reveal.fragmentTarget?.path ?? null,
      });
      return;
    }
    // CMP-FR-SGFN / FFL-FR-JDKN: the Dashboard conversation is on the Dashboard,
    // and the thread of each other Factory surface is in the column of its tab.
    if (target.kind === "factory") {
      const tab = factoryTabOf(target, reveal.discussionId ?? null);
      if (tab === null) {
        goHome();
        return;
      }
      setColumnHidden(factoryKindColumn(target.surface === "failure" ? "run" : target.surface), false);
      openFactoryTab(tab);
      return;
    }
    // CVP-FR-YITW: a document owner is shown in the discussion column of its
    // Document tab. The tab is opened or focused, and selects the discussion.
    if (target.kind === "document") {
      if (reveal.discussionId) {
        requestDocumentDiscussion(target.documentId, reveal.discussionId);
      }
      setColumnHidden(documentColumn(target.documentId), false);
      openCollectionDocumentById(target.documentId);
    }
  };

  const revealDiscussion = (reveal: DiscussionReveal): RevealOutcome =>
    route(reveal, { findConversationTab, openConversationTab, openOwner });

  /**
   * CVP-FR-60: the opening post succeeded. The same tab now shows the discussion
   * the backend returned, in place: its id stays, so the tab does not remount.
   */
  const bindConversationTab = (tabId: string, discussion: Discussion) => {
    setTabs((ts) =>
      ts.map((t) =>
        t.id === tabId && t.threadId !== discussion.id
          ? { ...t, threadId: discussion.id }
          : t,
      ),
    );
  };

  const closeWhere = (matches: (t: Tab) => boolean) => {
    let remaining: Tab[] = [];
    setTabs((ts) => {
      remaining = neverEmpty(ts.filter((t) => !matches(t)));
      tabsRef.current = remaining;
      return remaining;
    });
    // SNV-FR-65: a removal, not an activation.
    setActiveTab((current) =>
      remaining.some((t) => t.id === current)
        ? current
        : remaining[remaining.length - 1].id,
    );
  };

  /**
   * NTS-FR-30 / CVP-FR-61: the backend reported the note and its discussion
   * deleted. The tab goes, and so does what the session store held for it. The
   * caller runs this on success alone.
   */
  const dropNoteConversationTab = (noteId: string) => {
    // CVP-FR-61, VOM-FR-LSBQ: voice mode ends with its owner.
    noteOwnerDeleted({ kind: "note", noteId });
    const doomed = tabsRef.current.filter(
      (t) => t.kind === "conversation" && t.noteId === noteId,
    );
    for (const tab of doomed) {
      if (tab.threadId) clearDiscussionSession(tab.threadId);
    }
    clearDiscussionSession(discussionTargetKey({ kind: "note", noteId }));
    logDebug(["frontend"], "a deleted note's conversation tab was closed", {
      noteId,
      tabs: doomed.length,
    });
    closeWhere((t) => t.kind === "conversation" && t.noteId === noteId);
  };

  return {
    revealDiscussion,
    bindConversationTab,
    dropNoteConversationTab,
  };
}

/**
 * TAB-FR-25 / CVP-FR-60: what closing a conversation tab discards. A tab of an
 * existing discussion discards nothing: the session store keeps the text, the
 * attachments, the scroll position, and the unread state. A note's opening tab
 * has no discussion, so its unsent text and attachments go with it.
 */
export function forgetClosedConversationTab(tab: Tab | undefined): void {
  if (!tab || tab.kind !== "conversation" || tab.threadId || !tab.noteId) return;
  const key = discussionTargetKey({ kind: "note", noteId: tab.noteId });
  if (getDiscussionSession(key).body !== "" || getDiscussionSession(key).attachments.length > 0) {
    logDebug(["frontend"], "an unposted opening message was discarded", {
      noteId: tab.noteId,
    });
  }
  clearDiscussionSession(key);
}
