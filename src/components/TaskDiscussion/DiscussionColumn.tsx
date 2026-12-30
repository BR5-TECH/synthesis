/**
 * DDS-FR-KTVW / DDS-FR-HGMB: the right column of the New Artifact tab and of the
 * Editor tab — the conversation between the author and the agents about the
 * task or the file (`CMT-comments.md` CMT-FR-01).
 *
 * A **column, not a rail**. The measure is what decides this: an agent's answer
 * is prose, and prose read at 370 pixels is read one clause at a time. That is
 * why the discussion used to be pulled out into a floating window that covered
 * the task, and why this column exists — so the two are read side by side and
 * neither hides the other.
 *
 * The conversation itself is rendered by the shared `DiscussionSurface`
 * (`owner="column"`) and opened by the shared `DiscussionComposer`
 * (`CVP-conversation-presentation.md` CVP-FR-SDMQ). What this column owns is
 * where the surface sits, the chooser of the task's discussions, and what is
 * said about how far the author has scrolled. The scroll position, the unread
 * state and the follow rule are the surface's, kept in the session store.
 */
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";

import { Icon } from "../icons";
import {
  DiscussionSurface,
  type OpenDiscussionRequest,
  type OwnerAvailability,
} from "../discussion";
import { OpenDiscussion, type HunkOpening, type OpeningCopy } from "./OpenDiscussion";
import { HunkSubject } from "./HunkSubject";
import { useChooserPages } from "./useChooserPages";
import { LoadFailureLine } from "../LoadFailureLine";
import { DISCUSSIONS_LOAD_FAILED } from "../loadFailureText";
import { ContextIndicator } from "./ContextIndicator";
import { useDiscussionContext } from "../../hooks/useDiscussionContext";
import { openingHunkOf } from "./hunkDiscussion";
import { COMPOSER_KEY } from "../../hooks/useDiscussions";
import {
  discussionRailState,
  expandColumnHistory,
  patchDiscussionRail,
  useDiscussionColumn,
  useDiscussionRail,
  type ColumnKey,
} from "../../state/discussionColumn";
import { setDiscussionScroll, useDiscussionSessionPart } from "../../state/discussionSession";
import { shownComments } from "../../text/factoryEvent";
import type { DiscussionSurfaceProps } from "../discussion";
import {
  discussionFragment,
  type AttachmentInput,
  type CommentQuote,
  type Discussion,
  type DiscussionTarget,
  type FragmentTarget,
  type Participant,
  type ProjectAgent,
} from "../../types";

/**
 * DDS-FR-CLBK: how many messages are shown before the head of a long discussion
 * is collapsed into one row.
 *
 * Enough that an ordinary exchange is never collapsed and a month of work is.
 */
export const COLLAPSE_ABOVE = 20;
const KEPT_WHEN_COLLAPSED = 12;

/** What the surface takes from a host that supplies the turns itself. */
export type SurfaceTurns = Pick<
  DiscussionSurfaceProps,
  | "pendingTurns"
  | "failedTurn"
  | "imageNotice"
  | "retryingTurnIds"
  | "onRetryTurn"
  | "onCancelTurn"
  | "turnFailure"
  | "liveTurns"
>;

export interface DiscussionColumnProps {
  /** DDS-FR-PNXR / CMT-FR-30: whose column this is — a task's or a file's. */
  column: ColumnKey;
  /** What a new discussion of the column is about. */
  target: DiscussionTarget;
  /**
   * What the column calls the item in its statements and names: `draft`,
   * `file`, or `specification`.
   */
  noun: string;
  /** What the item's text is called: the task's `prompt`, or the file. */
  material: string;
  /** The test id the column carries in its host tab. */
  testId?: string;
  /**
   * CMT-FR-53: the task's discussions, in the order they were opened. The
   * whole-target ones and the fragment ones are listed together (DDS-FR-VHZN).
   */
  discussions: readonly Discussion[];
  /** Which of them the column is reading, where the task holds more than one. */
  selectedThreadId: string | null;
  onSelectThread: (threadId: string) => void;
  identity: Participant | null;
  identityBlock: {
    message: string;
    route?: string | null;
    /** CMT-FR-25: the one refusal the author can clear from here. */
    action?: { label: string; onActivate: () => void };
  } | null;
  agents: readonly ProjectAgent[];
  onReply: (
    threadId: string,
    body: string,
    quotes: CommentQuote[],
    attachments: AttachmentInput[],
  ) => Promise<unknown>;
  onSetResolved: (threadId: string, resolved: boolean) => Promise<void>;
  errors: Record<string, string>;
  blocked: boolean;
  /**
   * DDS-FR-SVBL: the standing proposal, for the anchor bar. Absent while the
   * task holds none.
   */
  anchor: {
    label: string;
    /** What the return leads to, named for the author. */
    action: string;
    onActivate: () => void;
  } | null;
  /**
   * DDS-FR-XQMF: the column is hidden, so the document column has the tab.
   *
   * Hidden rather than unmounted: an author part way through a reply who hides
   * the column to read the task finds that reply where they left it.
   */
  hidden?: boolean;
  /**
   * NAW-FR-32 / DDS-FR-VHZN: begin a discussion of the task from the column's
   * opening composer — a whole-target one, or a fragment one where the request
   * carries the passage.
   */
  onOpenDiscussion: (request: OpenDiscussionRequest) => Promise<Discussion>;
  /** Called with the discussion the backend returned, once the composer cleared. */
  onOpened?: (discussion: Discussion) => void;
  /**
   * DDS-FR-QMBC: the passage of the prompt the author is about to comment on.
   * While it is set the column shows the opening composer for it.
   */
  openingFragment?: FragmentTarget | null;
  /** DDS-FR-QMBC: the author discarded the opening composer of a fragment. */
  onCancelFragment?: () => void;
  /**
   * DDS-FR-RHKW: the change a new hunk discussion is about. While it is set the
   * column shows the opening composer for it.
   */
  openingHunk?: HunkOpening | null;
  /** DDS-FR-RHKW: the author discarded the composer of a hunk discussion. */
  onCancelHunk?: () => void;
  /**
   * CMT-FR-19 / DDS-FR-QMBC: whether a fragment discussion's passage can still be
   * found in the prompt. Absent, every discussion is available.
   */
  availabilityOf?: (discussion: Discussion) => OwnerAvailability;
  /** The fragment quote of a discussion was activated. */
  onFocusFragment?: (fragment: FragmentTarget, discussion: Discussion) => void;
  /** The task's name, for the unavailable state of a fragment. */
  ownerLabel?: string;
  /**
   * ACT-FR-QWNP: raised by the action control's **Discuss**, which opens no
   * composer of its own and moves focus here instead.
   *
   * A counter rather than a boolean, because two presses of Discuss must both
   * put the caret in the composer — and a boolean that is already `true` is a
   * second press nothing happens for.
   */
  focusSignal?: number;
  /**
   * The turns of a discussion, for a host whose own hooks hold them. Absent,
   * the surface reads them for itself.
   */
  turnsFor?: (discussionId: string) => SurfaceTurns;
  /**
   * CMT-FR-17 / CMT-FR-30: whether the resolved disclosure is expanded, for a
   * host that keeps it. Absent, the column keeps it for this sitting.
   */
  showResolved?: boolean;
  onShowResolved?: (shown: boolean) => void;
  /**
   * DDS-FR-HJMF: the document under discussion has changes not yet written.
   * The moment it clears is a save, which refreshes the context indicator.
   */
  documentDirty?: boolean;
  /**
   * SMP-FR-EIUP: what a tab reads, for a host whose discussions have names.
   * Absent, a tab reads its place in the list.
   */
  tabLabel?: (discussion: Discussion) => string;
  /**
   * SMP-FR-KHKC / SMP-FR-IHFM: whether the column holds the opening composer of
   * a new discussion, for a host that keeps it. Absent, the column keeps it for
   * this sitting.
   */
  composing?: boolean;
  onComposingChange?: (composing: boolean) => void;
  /**
   * SMP-FR-HZIG / SMP-FR-YLRJ: the host has its own way back from the opening
   * composer that is not about a passage or a change. While it is set, that
   * composer always shows Cancel, Escape with no text cancels, and Cancel calls
   * this in place of `onComposingChange(false)`.
   */
  onCancelOpening?: () => void;
  /** SMP-FR-EIUP: what the header shows after its title. */
  headerAccessory?: ReactNode;
  /** SMP-FR-DUUU: a control that each composer of the column carries. */
  composerAccessory?: ReactNode;
  /** SMP-FR-DUUU: the attachments that each post of the column carries. */
  composerAttachments?: AttachmentInput[];
  /** What the opening composer says and is called, for a host of its own words. */
  opening?: OpeningCopy;
  /**
   * CMT-FR-ESNG / CMT-FR-ZZSU: the reads of the column that failed, each with
   * its line and its Retry. A failure stands where the empty-state statement
   * would, and that statement never shows while one stands.
   */
  loadFailures?: readonly ColumnLoadFailure[];
}

/** CMT-FR-ESNG / CMT-FR-ZZSU: one failed read of the column. */
export interface ColumnLoadFailure {
  key: string;
  line: string;
  onRetry: () => void;
}

/** CMT-FR-ESNG: the failure of a `useDiscussions` read, as the column shows it. */
export function discussionsLoadFailures(read: {
  loadFailed: boolean;
  retryLoad: () => void;
}): ColumnLoadFailure[] {
  return read.loadFailed
    ? [{ key: "discussions", line: DISCUSSIONS_LOAD_FAILED, onRetry: read.retryLoad }]
    : [];
}

export function DiscussionColumn(props: DiscussionColumnProps) {
  const { column, discussions, noun } = props;
  const view = useDiscussionColumn(column);

  /**
   * NAW-FR-32: the author is writing the first message of a **new** discussion
   * rather than replying in the one on screen.
   *
   * DDS-FR-WTNQ: held in the column store, so a tab the author returns to
   * shows the composer they left open. A host that holds it itself wins.
   */
  const rail = useDiscussionRail(column);
  const composingOther = props.composing ?? rail.composing;
  const onComposingChange = props.onComposingChange;
  const setComposingNew = (composing: boolean) => {
    patchDiscussionRail(column, { composing });
    onComposingChange?.(composing);
  };
  /**
   * CMT-FR-17, DDS-FR-WTNQ: whether the resolved discussions are being shown
   * with the rest.
   */
  const showResolved = props.showResolved ?? rail.showResolved;
  const setShowResolved = (shown: boolean) => {
    patchDiscussionRail(column, { showResolved: shown });
    props.onShowResolved?.(shown);
  };

  // DDS-FR-QMBC: a passage chosen in the prompt puts the column on the opening
  // composer that will carry it.
  const fragment = props.openingFragment ?? null;
  // DDS-FR-RHKW: Discuss on a change puts the column on the composer of a new
  // discussion about it, whichever discussion the column was reading.
  const hunk = props.openingHunk ?? null;
  const composingNew = composingOther || fragment !== null || hunk !== null;

  // DDS-FR-QMBC: a discussion focused from outside — the mark of a fragment in
  // the prompt, or a new discussion just opened — is the one the column reads,
  // and a resolved one is reached through its disclosure.
  const { selectedThreadId } = props;
  // On the first render the column shows what its host holds: a host that
  // keeps the opening composer open (SMP-FR-IHFM) keeps it. Only a later change
  // of the focused discussion leaves the composer.
  const focusedBefore = useRef(selectedThreadId);
  // DDS-FR-WTNQ: a selection kept from before a tab switch can name a
  // discussion that arrives only when the list loads. The disclosure opens for
  // it when it first arrives, and not again: a discussion the author resolves
  // while reading it leaves the chooser (CMT-FR-17).
  const selected = discussions.find((d) => d.id === selectedThreadId);
  const present = selected !== undefined;
  const presentBefore = useRef(false);
  useEffect(() => {
    const changed = focusedBefore.current !== selectedThreadId;
    focusedBefore.current = selectedThreadId;
    const arrived = present && !presentBefore.current;
    presentBefore.current = present;
    if (selectedThreadId === null) return;
    if (changed) setComposingNew(false);
    if ((changed || arrived) && selected?.resolved) setShowResolved(true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedThreadId, present]);

  /**
   * CMT-FR-56: a resolved discussion is not one of the task's open
   * conversations. It leaves the chooser and is reached through the disclosure,
   * so what the column offers is what is still being talked about.
   */
  const open = useMemo(() => discussions.filter((d) => !d.resolved), [discussions]);
  const resolved = useMemo(() => discussions.filter((d) => d.resolved), [discussions]);
  const offered = showResolved ? [...open, ...resolved] : open;

  const entry =
    offered.find((d) => d.id === props.selectedThreadId) ?? offered[0];
  // CMT-FR-QEVB: the count and the fold of the column know only what it shows.
  const seen = useMemo(() => entry && { ...entry, comments: shownComments(entry.comments) }, [entry]);
  const thread = composingNew ? undefined : seen;

  // CMT-FR-DOWZ: the chooser shows its tabs in pages where they do not fit,
  // and the page that shows holds the selected discussion.
  const threadsRef = useRef<HTMLDivElement>(null);
  const offeredIds = useMemo(() => offered.map((d) => d.id), [offered]);
  const chooser = useChooserPages(threadsRef, offeredIds, thread?.id ?? null);
  const openState =
    hunk !== null
      ? "hunk"
      : fragment !== null
        ? "fragment"
        : discussions.length === 0
          ? "unspoken"
          : open.length === 0
            ? "resolved"
            : "another";

  // CMT-FR-ESNG / CMT-FR-ZZSU: a failed read takes the place of the statement
  // of an item nobody spoke about. In every other state it stands at the head
  // of the body, above what the column holds.
  const failures = props.loadFailures ?? [];
  const failureLines =
    failures.length === 0 ? null : (
      <div className="dds-discussion__failures" data-testid="discussion-load-failures">
        {failures.map((f) => (
          <LoadFailureLine key={f.key} line={f.line} onRetry={f.onRetry} />
        ))}
      </div>
    );
  const failureInStatement = !thread && openState === "unspoken";

  /**
   * DDS-FR-DPRJ / DDS-FR-GKMT: whether a transcript is on screen at all.
   *
   * A column showing none — a task nobody has spoken about yet, a task whose
   * discussions are all resolved, or an author writing the first message of
   * another — follows nothing. Saying it is paused would describe a transcript
   * the author cannot see.
   */
  const transcript = thread !== undefined;
  // DDS-FR-WKTQ: the change the column is about, while it reads a hunk
  // discussion or holds the composer of a new one.
  // DCR-FR-AMLR: a proposed task is no change, so it has no subject strip.
  const subject =
    hunk !== null
      ? hunk.reference.kind === "proposalHunk"
        ? hunk.reference
        : undefined
      : thread
        ? openingHunkOf(thread)
        : undefined;
  // The surface keeps the reading position in the session store; the column
  // only says what it holds.
  const { atTail } = useDiscussionSessionPart(thread?.id ?? "", "atTail");
  // DDS-FR-KXWQ / DDS-FR-TSPL: the context use of the discussion on screen.
  const context = useDiscussionContext({
    target: props.target,
    discussionId: thread?.id ?? null,
    firstAgentId: props.agents[0]?.agent.id ?? null,
    documentDirty: props.documentDirty ?? false,
  });

  // ACT-FR-QWNP: put the caret where the author is about to write. The composer
  // is the column's last text field whichever of the two the column is showing —
  // the opener before a discussion exists and the reply after.
  const columnRef = useRef<HTMLElement>(null);
  // DDS-FR-MZQJ: the header holds the discussion's own menu, so the menu is
  // reachable whatever part of the transcript the column shows. State rather
  // than a ref, so the surface renders into it once it is mounted.
  const [actionsHost, setActionsHost] = useState<HTMLSpanElement | null>(null);
  const signal = props.focusSignal ?? 0;
  const focusComposer = () => {
    const fields = columnRef.current?.querySelectorAll("textarea");
    const field = fields?.[fields.length - 1];
    if (!field) return;
    field.focus();
    // DDS-FR-RHKW: the caret goes after the text the composer holds, so what
    // the author types follows the agent's tag rather than going before it.
    const end = field.value.length;
    field.setSelectionRange(end, end);
  };
  useEffect(() => {
    if (signal !== 0) focusComposer();
  }, [signal]);
  // DDS-FR-QMBC: Comment on a passage puts the caret in the composer that
  // carries it.
  useEffect(() => {
    if (fragment !== null) focusComposer();
  }, [fragment]);
  // DDS-FR-RHKW: and so does Discuss on a change.
  useEffect(() => {
    if (hunk !== null) focusComposer();
  }, [hunk]);

  // DDS-FR-CLBK: the head of a long discussion, as one row that expands in
  // place. Counted rather than measured, because a count is stable.
  const count = thread?.comments.length ?? 0;
  const hidden =
    view.historyExpanded || count <= COLLAPSE_ABOVE ? 0 : count - KEPT_WHEN_COLLAPSED;
  const firstShownId = hidden > 0 ? (thread?.comments[hidden]?.id ?? null) : null;

  /**
   * DDS-FR-WTNQ: a discussion the author resolves leaves the chooser (CMT-FR-17).
   * The selection the column keeps for a tab switch leaves it too, unless the
   * disclosure is expanded and still shows it. A kept selection of a resolved
   * discussion would otherwise open the disclosure on the next mount, and the
   * column would show a resolved discussion instead of the empty panel.
   */
  const setResolved = async (threadId: string, resolvedNow: boolean) => {
    await props.onSetResolved(threadId, resolvedNow);
    if (resolvedNow && !showResolved && discussionRailState(column).selectedThreadId === threadId) {
      patchDiscussionRail(column, { selectedThreadId: null });
    }
  };

  /**
   * DDS-FR-YLRM: a tab leaves whichever opening composer stands — of a passage
   * or of a change — and shows the discussion chosen. The typed text stays in
   * the task's composer.
   */
  const choose = (id: string) => {
    setComposingNew(false);
    props.onCancelFragment?.();
    if (hunk !== null) props.onCancelHunk?.();
    props.onSelectThread(id);
  };

  return (
    <section
      ref={columnRef}
      className="dds-discussion"
      aria-label="Discussion"
      hidden={props.hidden}
      data-testid={props.testId ?? "task-discussion-column"}
    >
      {/* DDS-FR-DPRJ / DDS-FR-GKMT: the column's own state, in words. The badge
          says which of the two things the column is doing, so an author who has
          scrolled up is never left wondering why nothing is moving. It stands
          only while there is a transcript for it to be about. */}
      <header className="dds-discussion__head">
        <span className="dds-discussion__title t-eyebrow">Discussion</span>
        {props.headerAccessory}
        {transcript && (
          <span
            className={
              atTail
                ? "dds-discussion__state dds-discussion__state--following"
                : "badge badge--warn dds-discussion__state"
            }
            role="status"
            data-testid="discussion-follow-state"
          >
            {atTail ? "following" : "paused · reading history"}
          </span>
        )}
        {/* DDS-FR-MZQJ / DDS-FR-YSNB: a resolved discussion says so in one
            lowercase word beside its dot. */}
        {thread?.resolved && (
          <span
            className="dds-discussion__state dds-discussion__state--resolved"
            data-testid="discussion-resolved-state"
          >
            <span className="dds-discussion__dot" aria-hidden="true" />
            resolved
          </span>
        )}
        {/* DDS-FR-CTXI: before the menu, after the column's state. */}
        <ContextIndicator shown={context} />
        {transcript && (
          <span
            ref={setActionsHost}
            className="dds-discussion__actions"
            data-testid="discussion-header-actions"
          />
        )}
      </header>

      {/* DDS-FR-WKTQ: what a hunk discussion is about, above it and outside
          the scroller, so it stays in view however far the author reads. */}
      {subject !== undefined && (
        <HunkSubject
          // A different change is a different subject, which starts cut.
          key={`${subject.proposalId}:${subject.hunkId}`}
          reference={subject}
          place={hunk !== null ? hunk : null}
        />
      )}

      {/* DDS-FR-SVBL: while a proposal stands and the author is reading back,
          the way to the change under review — the one thing they came here from
          and the one thing scrolling has taken off screen. */}
      {props.anchor !== null && transcript && !atTail && (
        <div className="dds-anchor" data-testid="discussion-anchor-bar">
          <span className="dds-anchor__label t-meta">anchor</span>
          <span className="dds-anchor__name t-ui-xs" title={props.anchor.label}>
            {props.anchor.label}
          </span>
          <button
            type="button"
            className="dds-anchor__action t-ui-xs"
            onClick={() => {
              props.anchor?.onActivate();
              // The way back is to the tail of the reading, which is where the
              // arrivals the author scrolled away from are.
              const list = columnRef.current?.querySelector<HTMLElement>(
                ".comment-card__messages",
              );
              if (list && thread) {
                list.scrollTop = list.scrollHeight;
                setDiscussionScroll(thread.id, list.scrollTop, true);
              }
            }}
          >
            {props.anchor.action}
          </button>
        </div>
      )}

      {/* NAW-FR-32 / CMT-FR-53: which of the task's discussions is being read,
          and the way to begin another. A task with none renders no row at all —
          the column below is the composer that opens the first. */}
      {discussions.length > 0 && (
        <div
          ref={threadsRef}
          className="dds-discussion__threads"
          data-cramped={chooser.cramped || undefined}
          role="tablist"
          aria-label="Discussions"
        >
          {offered.slice(chooser.start, chooser.end).map((d, onPage) => {
            const at = chooser.start + onPage;
            const quoted = discussionFragment(d);
            const change = quoted ? undefined : openingHunkOf(d);
            return (
              <button
                key={d.id}
                type="button"
                role="tab"
                data-discussion-id={d.id}
                className="dds-discussion__thread t-ui-xs"
                aria-selected={!composingNew && d.id === thread?.id}
                data-active={!composingNew && d.id === thread?.id}
                data-target={quoted ? "fragment" : "whole"}
                title={
                  props.tabLabel
                    ? props.tabLabel(d)
                    : quoted
                      ? `Discussion ${at + 1}: ${quoted.quote}`
                      : change
                        ? `Discussion ${at + 1}: an edit to ${change.path}`
                        : `Discussion ${at + 1}`
                }
                onClick={() => choose(d.id)}
              >
                <Icon.Comment size={11} />{" "}
                {props.tabLabel ? (
                  <span className="dds-discussion__thread-label">{props.tabLabel(d)}</span>
                ) : (
                  at + 1
                )}
              </button>
            );
          })}
          {/* CMT-FR-DOWZ: the way to the other pages. A page change selects
              the discussion next to the page that showed, so the page that
              shows always holds the selected discussion. */}
          {chooser.pages > 1 && (
            <span className="dds-discussion__pager" data-chooser-pager="" data-testid="discussion-pager">
              <button
                type="button"
                className="dds-discussion__page t-ui-xs"
                aria-label="Earlier discussions"
                title="Earlier discussions"
                disabled={chooser.start === 0}
                onClick={() => {
                  const before = offered[chooser.start - 1];
                  if (before) choose(before.id);
                }}
              >
                <Icon.CaretLeft size={11} />
              </button>
              <span className="dds-discussion__page-count t-meta" data-testid="discussion-page">
                {chooser.page + 1}/{chooser.pages}
              </span>
              <button
                type="button"
                className="dds-discussion__page t-ui-xs"
                aria-label="Later discussions"
                title="Later discussions"
                disabled={chooser.end >= offered.length}
                onClick={() => {
                  const after = offered[chooser.end];
                  if (after) choose(after.id);
                }}
              >
                <Icon.CaretRight size={11} />
              </button>
            </span>
          )}
          <button
            type="button"
            className="dds-discussion__thread t-ui-xs"
            data-chooser-fixed="new"
            data-active={composingNew}
            data-testid="discussion-new"
            aria-label={`Begin another discussion about this ${noun}`}
            title={`Begin another discussion about this ${noun}`}
            onClick={() => {
              // DDS-FR-YLRM: another discussion of the task, not the one about
              // a passage or a change that was being opened.
              props.onCancelFragment?.();
              if (hunk !== null) props.onCancelHunk?.();
              setComposingNew(true);
            }}
          >
            <Icon.Plus size={11} />
          </button>
          {/* CMT-FR-17 / CMT-FR-56: the resolved discussions, behind a
              disclosure rather than gone — a conversation that was settled is
              still the record of how it was settled. */}
          {resolved.length > 0 && (
            <button
              type="button"
              className="dds-discussion__thread dds-discussion__resolved t-ui-xs"
              data-chooser-fixed="resolved"
              aria-expanded={showResolved}
              data-active={showResolved}
              onClick={() => setShowResolved(!showResolved)}
            >
              <span className="dds-discussion__resolved-label">{resolved.length} resolved</span>
            </button>
          )}
        </div>
      )}

      <div className="dds-discussion__body">
        {!failureInStatement && failureLines}
        {!thread && props.identityBlock && (
          <div className="comment-rail__blocked" role="status">
            {props.identityBlock.message}
            {props.identityBlock.route && (
              <div className="comment-rail__route">{props.identityBlock.route}</div>
            )}
            {props.identityBlock.action && (
              <button
                type="button"
                className="btn btn--ghost btn--sm"
                onClick={props.identityBlock.action.onActivate}
              >
                {props.identityBlock.action.label}
              </button>
            )}
          </div>
        )}

        {thread ? (
          /* DDS-FR-ZMXQ: this column draws the conversation in its own forms —
             one centred content column, cards only where an exchange carries
             state (DDS-FR-BRHN), and a rail rather than a fill on the author's
             own message (DDS-FR-VTKD). The markup is the shared surface's; the
             `stream` variant sets only its measure. */
          <DiscussionSurface
            // One surface per discussion: a menu left open on one discussion
            // does not stand over the next one the chooser shows. The text,
            // the scroll position and the unread state are in the session
            // store, keyed by discussion, so nothing the author holds is lost.
            key={thread.id}
            discussion={thread}
            owner="column"
            variant="stream"
            agents={props.agents}
            identity={props.identity}
            identityBlock={props.identityBlock}
            disabled={props.identityBlock !== null}
            blocked={props.blocked}
            focused
            availability={props.availabilityOf?.(thread)}
            ownerLabel={props.ownerLabel}
            onFocusFragment={props.onFocusFragment}
            visibleFrom={hidden}
            beforeComment={(commentId) => {
              // DDS-FR-CLBK: everything above the fold, as one row, drawn at the
              // first message that IS shown so it reads as the head of what is
              // on screen rather than as a gap in it.
              if (commentId !== firstShownId) return null;
              return (
                <button
                  type="button"
                  className="dds-earlier t-ui-xs"
                  data-testid="discussion-earlier"
                  onClick={() => expandColumnHistory(column)}
                >
                  <span className="dds-earlier__rule" aria-hidden="true" />
                  {hidden} earlier {hidden === 1 ? "message" : "messages"}
                  <span className="dds-earlier__rule" aria-hidden="true" />
                </button>
              );
            }}
            error={props.errors[thread.id]}
            onReply={props.onReply}
            onSetResolved={setResolved}
            actionsHost={actionsHost}
            composerAccessory={props.composerAccessory}
            composerAttachments={props.composerAttachments}
            {...props.turnsFor?.(thread.id)}
          />
        ) : (
          /* A task nobody has spoken about yet. The column carries the
             composer that begins the conversation rather than an empty
             transcript, which would read as one that failed to load. */
          <OpenDiscussion
            state={openState}
            failure={failureInStatement ? failureLines : null}
            fragment={fragment}
            hunk={hunk}
            resolved={resolved.length}
            target={props.target}
            noun={noun}
            material={props.material}
            copy={props.opening}
            accessory={props.composerAccessory}
            attachments={props.composerAttachments}
            agents={props.agents}
            disabled={props.blocked || props.identityBlock !== null}
            error={props.errors[COMPOSER_KEY]}
            onOpen={props.onOpenDiscussion}
            onOpened={(created) => {
              setComposingNew(false);
              props.onOpened?.(created);
            }}
            cancellable={props.onCancelOpening !== undefined && hunk === null && fragment === null}
            onCancel={() => {
              if (props.onCancelOpening && hunk === null && fragment === null) {
                patchDiscussionRail(column, { composing: false });
                props.onCancelOpening();
                return;
              }
              setComposingNew(false);
              if (hunk !== null) props.onCancelHunk?.();
              else props.onCancelFragment?.();
            }}
          />
        )}
      </div>
    </section>
  );
}
