/**
 * The discussion column of a Document tab
 * (`../../../specifications/ui/DTV-document-text-viewer.md` DTV-FR-JPNW,
 * DTV-FR-GAEL, DTV-FR-ELRU, DTV-FR-RFEC; `DDS-draft-discussion.md`
 * DDS-FR-PCJN; `CMT-comments.md` CMT-FR-XHBO; `CVP-conversation-presentation.md`
 * CVP-FR-YITW).
 *
 * The column is the one every draft discussion has: the shared
 * `DiscussionColumn` beside the document, with the splitter. Its owner is the
 * document of the collection, and it holds the whole-document discussion and
 * the fragment discussions of the document (CMS-FR-LHUM).
 */
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type ReactNode,
} from "react";

import * as api from "../../api";
import { useDiscussionControl } from "../../hooks/useDiscussionControl";
import { identityBlockFor } from "../../hooks/useComments";
import { useOwnerFragments } from "../../hooks/useOwnerFragments";
import { logDebug, logWarn } from "../../logging";
import { findNearest } from "../../state/commentAnchors";
import {
  documentColumn,
  setColumnHidden,
  useRailSelection,
} from "../../state/discussionColumn";
import { requestPendingFocus } from "../../state/discussionFocus";
import {
  documentRequestsVersion,
  subscribeDocumentRequests,
  takeDocumentDiscussion,
} from "../../state/documentRoutes";
import {
  DiscussionColumn,
  discussionsLoadFailures,
  gridTemplate,
  Splitter,
  useDiscussionSplit,
} from "../DraftDiscussion";
import type { HostSplitControls } from "../Editor/props";
import {
  discussionFragment,
  type Discussion,
  type DiscussionTarget,
} from "../../types";

/**
 * DTV-FR-RFEC: the fragment discussions whose passage moved in `source`, with
 * the range the passage has now. A passage found nowhere is orphaned and is
 * not moved.
 */
export function movedFragments(
  discussions: readonly Discussion[],
  documentId: string,
  source: string,
): { discussion: Discussion; start: number; end: number }[] {
  const out: { discussion: Discussion; start: number; end: number }[] = [];
  for (const d of discussions) {
    const f = discussionFragment(d);
    if (f === null || f.path !== documentId || f.quote === "") continue;
    const at = findNearest(source, f.quote, f.start);
    if (at === -1) continue;
    const end = at + f.quote.length;
    if (at !== f.start || end !== f.end) out.push({ discussion: d, start: at, end });
  }
  return out;
}

export function useDocumentDiscussion(input: {
  documentId: string;
  name: string;
  /** The text on show, which a fragment is a range in. */
  source: string;
  revision: string;
}) {
  const { documentId, name, source, revision } = input;
  const target = useMemo<DiscussionTarget>(
    () => ({ kind: "document", documentId }),
    [documentId],
  );
  const control = useDiscussionControl(target, true);
  const discussions = control.discussions;
  const column = documentColumn(documentId);
  // DDS-FR-WTNQ: the column's discussion survives a tab switch.
  const [focusedThreadId, setFocusedThreadId] = useRailSelection(column);
  const [focusSignal, setFocusSignal] = useState(0);
  const split = useDiscussionSplit(column);

  /**
   * CVP-FR-YITW: `revealDiscussion` of a document owner selects the
   * discussion in this column, on mount and while the tab is open.
   */
  const requests = useSyncExternalStore(
    subscribeDocumentRequests,
    documentRequestsVersion,
    documentRequestsVersion,
  );
  useEffect(() => {
    const wanted = takeDocumentDiscussion(documentId);
    if (wanted === null) return;
    logDebug(["frontend"], "a Document tab selects a revealed discussion", {
      documentId,
      discussionId: wanted,
    });
    setFocusedThreadId(wanted);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [requests, documentId]);

  const columnDiscussions = useMemo(
    () => discussions.discussions.map((d) => d.thread),
    [discussions.discussions],
  );

  const showColumn = useCallback(() => setColumnHidden(column, false), [column]);
  const startOpening = useCallback(() => setFocusSignal((n) => n + 1), []);

  // DTV-FR-GAEL / DTV-FR-ELRU / CMT-FR-XHBO: the marks, the Comment affordance,
  // and the move between a mark and its discussion.
  const fragments = useOwnerFragments({
    owner: target,
    path: documentId,
    source,
    discussions: columnDiscussions,
    selectedThreadId: focusedThreadId,
    setSelectedThreadId: setFocusedThreadId,
    onOpeningStarted: startOpening,
    showColumn,
  });

  /**
   * DTV-FR-RFEC / CMS-FR-NDGE: a fragment whose passage moved in the text on
   * show is recorded at its new range, one time for each revision.
   */
  const recorded = useRef(new Set<string>());
  useEffect(() => {
    for (const moved of movedFragments(columnDiscussions, documentId, source)) {
      const key = `${moved.discussion.id}@${revision}`;
      if (recorded.current.has(key)) continue;
      recorded.current.add(key);
      const stored = discussionFragment(moved.discussion);
      if (stored === null) continue;
      void api
        .reanchorDiscussionFragment({
          discussionId: moved.discussion.id,
          fragmentTarget: { ...stored, start: moved.start, end: moved.end },
        })
        .then(() => {
          logDebug(["frontend"], "a document fragment was re-anchored", {
            documentId,
            discussionId: moved.discussion.id,
          });
        })
        .catch((e: unknown) => {
          logWarn(["frontend"], "a document fragment could not be re-anchored", {
            documentId,
            discussionId: moved.discussion.id,
            error: e instanceof Error ? e.name : typeof e,
          });
        });
    }
  }, [columnDiscussions, documentId, source, revision]);

  /** DTV-FR-JPNW: the split and hide controls, for the Editor's action cluster. */
  const hostSplit = useMemo<HostSplitControls>(
    () => ({
      ratio: split.view.ratio,
      hidden: split.view.hidden,
      onRatioChange: split.setRatio,
      onToggle: split.toggleDiscussion,
    }),
    [split.view.ratio, split.view.hidden, split.setRatio, split.toggleDiscussion],
  );

  return {
    target,
    name,
    discussions,
    columnDiscussions,
    focusedThreadId,
    setFocusedThreadId,
    focusSignal,
    column,
    split,
    fragments,
    hostSplit,
  };
}

export type DocumentDiscussion = ReturnType<typeof useDocumentDiscussion>;

/**
 * DDS-FR-PCJN / DTV-FR-JPNW: the document column, the splitter, and the
 * discussion column, as one grid.
 */
export function DocumentDiscussionSplit({
  discussion,
  children,
}: {
  discussion: DocumentDiscussion;
  children: ReactNode;
}) {
  const { split, discussions, fragments } = discussion;
  const identityBlock = identityBlockFor(discussions.identityError);
  return (
    <div
      className="dds-split document-viewer__split"
      ref={split.splitRef}
      style={{
        gridTemplateColumns: split.view.hidden ? "1fr" : gridTemplate(split.view.ratio),
      }}
      data-discussion={split.view.hidden ? "hidden" : "shown"}
      data-testid="document-discussion-split"
    >
      <div className="document-viewer__doc">{children}</div>
      <Splitter
        ratio={split.view.ratio}
        onChange={split.setRatio}
        boundsRef={split.splitRef}
        hidden={split.view.hidden}
      />
      <DiscussionColumn
        hidden={split.view.hidden}
        column={discussion.column}
        target={discussion.target}
        noun="document"
        material="document"
        testId="document-discussion"
        discussions={discussion.columnDiscussions}
        selectedThreadId={discussion.focusedThreadId}
        onSelectThread={discussion.setFocusedThreadId}
        identity={discussions.identity}
        identityBlock={
          identityBlock ? { message: identityBlock.message, route: identityBlock.route } : null
        }
        agents={discussions.agents}
        onReply={discussions.reply}
        onSetResolved={discussions.setResolved}
        errors={discussions.errors}
        blocked={false}
        anchor={null}
        onOpenDiscussion={(request) =>
          discussions.open(request.body, request.attachments, request.fragmentTarget)
        }
        onOpened={(created) => {
          fragments.opened(created);
          requestPendingFocus(created.id, "composer");
          discussion.setFocusedThreadId(created.id);
        }}
        openingFragment={fragments.openingFragment}
        onCancelFragment={fragments.cancelOpening}
        availabilityOf={fragments.availabilityOf}
        onFocusFragment={fragments.focusFragment}
        ownerLabel={discussion.name}
        focusSignal={discussion.focusSignal}
        loadFailures={discussionsLoadFailures(discussions)}
      />
    </div>
  );
}
