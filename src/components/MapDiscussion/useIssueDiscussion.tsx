/**
 * The discussion column of the issue view (`MIV-map-issue-view.md`
 * MIV-FR-ZXWQ .. MIV-FR-TIRM): the shared discussion column with the Map
 * threads of one item. The Map column (`Column.tsx`) holds every thread of the
 * Map; the two never show at the same time.
 *
 * The hook reads the threads while the view is open, also when the column is
 * hidden, because the toggle in the header shows their message count.
 */
import { useCallback, useEffect, useMemo, useRef } from "react";

import { listMapDiscussions, openMapDiscussion } from "../../api";
import { identityBlockFor } from "../../hooks/useComments";
import { useDiscussions, type UseDiscussionsResult } from "../../hooks/useDiscussions";
import { focusDiscussion, requestPendingFocus } from "../../state/discussionFocus";
import {
  patchDiscussionRail,
  useDiscussionRail,
  useRailSelection,
  type ColumnKey,
} from "../../state/discussionColumn";
import { mapThreadKey, sameMapNode } from "../../state/specMap/discussion";
import { changesOnlyItem } from "../../state/mapPlan/derive";
import type { SpecMapSessionStore } from "../../state/specMap/session";
import { shownComments } from "../../text/factoryEvent";
import type { AttachmentInput, Discussion, DiscussionTarget, MapNodeRef, ProposalUpdateCounts } from "../../types";
import { DiscussionColumn, discussionsLoadFailures } from "../TaskDiscussion/DiscussionColumn";
import type { IssueViewDiscussion } from "../Flow";
import { OpenItemContext, useMapPlan, type OpenItem } from "../MapPlanProposal";
import { mapTabLabel, openingCopy } from "./Column";
import { useProposalArrivals } from "./useProposalArrivals";
import { useThreadReveal } from "./useThreadReveal";

const MAP_TARGET: DiscussionTarget = { kind: "map" };

/** MIV-FR-ZXWQ: the key of the column of one item. Its rail is kept for the session. */
export function issueColumn(node: MapNodeRef): ColumnKey {
  return `map:issue:${node.kind}:${node.id}`;
}

/** SMP-FR-VCEU: the column of `node` shows `threadId` when it renders next. */
export function selectIssueThread(node: MapNodeRef, threadId: string): void {
  patchDiscussionRail(issueColumn(node), { selectedThreadId: threadId, composing: false });
}

/** MIV-FR-UQFX: the messages in the open threads. */
export function messageCount(threads: readonly Discussion[]): number {
  return threads.reduce((sum, t) => sum + (t.resolved ? 0 : shownComments(t.comments).length), 0);
}

function IssueDiscussionColumn({
  store,
  node,
  discussions,
  threads,
  planTool,
}: {
  store: SpecMapSessionStore;
  node: MapNodeRef;
  discussions: UseDiscussionsResult;
  /** The threads of the item. */
  threads: readonly Discussion[];
  planTool: boolean;
}) {
  const column = issueColumn(node);
  const [selected, select] = useRailSelection(column);
  const rail = useDiscussionRail(column);
  const open = threads.filter((t) => !t.resolved);
  const offered = rail.showResolved ? threads : open;
  const shown = rail.composing ? undefined : (offered.find((t) => t.id === selected) ?? open[0] ?? offered[0]);

  // MPV-FR-UWQL / MIV-FR-ITSA: a proposal that arrives in the shown thread
  // opens its sheet, which closes the view. The Map column then shows the thread.
  const { store: planReview } = useMapPlan();
  const shownId = shown?.id ?? null;
  useEffect(() => {
    planReview.setActiveDiscussion(shownId);
  }, [planReview, shownId]);
  const toMapColumn = useCallback(() => {
    if (shownId === null) return;
    store.selectDiscussionThread(shownId);
    store.setDiscussionVisible(true);
  }, [store, shownId]);
  useProposalArrivals(shown, planReview, toMapColumn, (proposal) => changesOnlyItem(proposal, node.id));

  // MPV-FR-KHDK: the comment that carries each proposal last shows its card.
  const comments = shown?.comments;
  const openItem = useMemo<OpenItem>(() => {
    const newest = new Map<string, ProposalUpdateCounts | undefined>();
    for (const a of (comments ?? []).flatMap((c) => c.attachments)) {
      if (a.kind === "mapPlanProposal") newest.set(a.proposalId, a.update);
    }
    return { itemId: node.id, newest, beforeReview: toMapColumn };
  }, [comments, node.id, toMapColumn]);

  // MIV-FR-ZXWQ: each message has the item as its focus.
  const attachments = useMemo<AttachmentInput[]>(() => [{ kind: "mapNode", node }], [node]);
  // Every message here is about the item, so the words name no other focus.
  const opening = useMemo(() => {
    const copy = openingCopy(node, planTool);
    return {
      ...copy,
      ariaLabel: "Discuss this item",
      placeholder: "Ask @Gerald about this item…",
      statement: () => ({
        lead: `This begins a discussion about ${node.label}.`,
        hint: "The agent gets this item with each message.",
      }),
    };
  }, [node, planTool]);
  const block = identityBlockFor(discussions.identityError);
  return (
    <OpenItemContext.Provider value={openItem}>
    <DiscussionColumn
      column={column}
      target={MAP_TARGET}
      noun="item"
      material="item"
      testId="issue-discussion-column"
      discussions={threads}
      selectedThreadId={selected}
      onSelectThread={select}
      identity={discussions.identity}
      identityBlock={block ? { message: block.message, route: block.route } : null}
      agents={discussions.agents}
      onReply={discussions.reply}
      onSetResolved={discussions.setResolved}
      errors={discussions.errors}
      blocked={false}
      anchor={null}
      onOpenDiscussion={(request) => discussions.open(request.body, request.attachments, null)}
      onOpened={(created) => {
        select(created.id);
        // The surface of the new thread can stand already. It then takes the focus now.
        if (focusDiscussion(created.id, "composer") === "closed") requestPendingFocus(created.id, "composer");
      }}
      ownerLabel={node.label}
      tabLabel={(thread) => threadLabel(thread)}
      composerAttachments={attachments}
      opening={opening}
      loadFailures={discussionsLoadFailures(discussions)}
    />
    </OpenItemContext.Provider>
  );
}

/**
 * What a tab reads. Every thread here is about the same item, so the name of
 * the item tells them apart no more: a tab reads the start of the first message.
 */
function threadLabel(thread: Discussion): string {
  const first = thread.comments[0]?.body.replace(/\s+/g, " ").trim();
  return first ? first : mapTabLabel(thread);
}

/** MIV-FR-ZXWQ: the discussion of the item `node`, or undefined with no item. */
export function useIssueDiscussion(
  store: SpecMapSessionStore,
  node: MapNodeRef | null,
  planTool: boolean,
): IssueViewDiscussion | undefined {
  const nodeRef = useRef(node);
  nodeRef.current = node;
  const overrides = useMemo(
    () => ({
      list: listMapDiscussions,
      // SMP-FR-KHKC: each opening composer begins a new thread about the item.
      open: ({
        body,
        attachments,
        spokenOriginal,
      }: {
        body: string;
        attachments: AttachmentInput[];
        spokenOriginal?: string;
      }) => openMapDiscussion({ mapNode: nodeRef.current, body, attachments, spokenOriginal }),
    }),
    [],
  );
  const discussions = useDiscussions(MAP_TARGET, node !== null, undefined, overrides);
  const all = useMemo(() => discussions.discussions.map((d) => d.thread), [discussions.discussions]);
  useThreadReveal(store, all);
  const threads = useMemo(() => all.filter((t) => node !== null && sameMapNode(t.mapNode, node)), [all, node]);
  if (node === null) return undefined;
  return {
    itemId: node.id,
    count: messageCount(threads),
    column: (
      <IssueDiscussionColumn
        key={mapThreadKey(node)}
        store={store}
        node={node}
        discussions={discussions}
        threads={threads}
        planTool={planTool}
      />
    ),
  };
}
