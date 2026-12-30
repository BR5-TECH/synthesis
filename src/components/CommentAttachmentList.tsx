/**
 * What a posted comment renders for its attachments (`CMT-comments.md`
 * CMT-FR-48 … CMT-FR-50): an image as a thumbnail, anything else as a named
 * chip, and a proposal reference as a control.
 *
 * A stored attachment's bytes are fetched only when the card holding them is on
 * screen (CMT-FR-49), which is why the fetch is a hook on the leaf rather than a
 * preload on the rail: a review carrying dozens of screenshots costs nothing for
 * the threads the author is not looking at.
 */
import { useContext, useEffect, useState } from "react";
import { formatByteSize, isDocumentMediaType } from "./commentDocuments";
import { downloadDataUrl, inlineDataUrl, safeUrl } from "./attachmentInput";
import { AdvisorsListView } from "./discussion/GroupMarks";
import { ExportRequestCard } from "./ExportDialog/ExportRequestCard";
import { AgentSurfacePanel } from "./AgentSurface";
import { MapNodeChip, MapPlanEntry, PlanCardContext } from "./MapPlanProposal";
import { readCommentAttachment } from "../api";
import { Icon } from "./icons";
import { ProposalHunkControl } from "./ProposalHunkControl";
import { ChangeProposalAttachmentView } from "./ChangeProposalAttachment";
import { NewTaskReferenceControl } from "./NewTaskReferenceControl";
import { NewChangeReferenceControl } from "./NewChangeReferenceControl";
import { ChangeActionReferenceControl } from "./OpenSpecChange/ChangeActionCard";
import {
  openReview,
  reviewedHunkTotal,
  undecidedHunks,
  useProposalReference,
} from "../state/taskProposals";
import { changeCountSummary, updateSummary } from "./proposalSummary";
import { setFocusedHunk } from "../state/taskDiscussion";
import { requestDashboardThing } from "../state/dashboardRequests";
import {
  showPromptProposal,
  usePromptProposalReference,
} from "../state/promptProposals";
import {
  attachmentName,
  isImageAttachment,
  undecidedCount,
  type Attachment,
  type Participant,
  type ProposalUpdateCounts,
} from "../types";

/**
 * CMT-FR-49: a stored attachment's bytes, fetched when the card renders it.
 *
 * `null` while loading and `"error"` when the read was refused — the two are
 * distinguished so the chip can say it could not be loaded rather than sitting
 * blank forever (CMT-FR-49).
 */
type BlobSource =
  /** Still being read. */
  | { state: "loading" }
  /** Read, and safe to inline — a thumbnail's `src`. */
  | { state: "inline"; url: string }
  /** Read, but not something to render — a chip that saves the file. */
  | { state: "download"; url: string }
  /** Not read, and not worth reading until the reader asks for it. */
  | { state: "deferred" }
  /** The read was refused, so there is nothing to show or to save. */
  | { state: "error" };

function useBlobSource(
  threadId: string,
  taskId: string | undefined,
  attachment: Attachment,
): readonly [BlobSource, () => Promise<string | null>] {
  // Only a thumbnail needs the bytes. A chip renders a filename and a media
  // type, both of which the log line already carries, so reading the file would
  // decode a whole PDF into memory to draw two words — and would turn a refused
  // read into "could not be loaded" for content the card was never going to
  // show. `wanted` is what keeps the read to what is actually rendered.
  const wanted = attachment.kind === "blob" && isImageAttachment(attachment);
  const [src, setSrc] = useState<BlobSource>(
    wanted ? { state: "loading" } : { state: "deferred" },
  );
  const digest = attachment.kind === "blob" ? attachment.digest : "";

  useEffect(() => {
    if (!wanted) return;
    let cancelled = false;
    void readCommentAttachment({ discussionId: threadId, digest, taskId })
      .then((content) => {
        if (cancelled) return;
        // "We will not inline this" is not "this failed": a PDF is a perfectly
        // good attachment that renders as a named chip (CMT-FR-48) and saves on
        // activation, rather than one that could not be loaded (CMT-FR-49).
        const inline = inlineDataUrl(content.mediaType, content.data);
        setSrc(
          inline !== null
            ? { state: "inline", url: inline }
            : { state: "download", url: downloadDataUrl(content.data) },
        );
      })
      .catch(() => {
        if (!cancelled) setSrc({ state: "error" });
      });
    return () => {
      cancelled = true;
    };
  }, [threadId, taskId, digest, wanted]);

  /**
   * Fetch a deferred attachment because the reader activated its chip.
   *
   * The bytes were not worth reading to draw a filename; they are worth reading
   * the moment someone asks to open the thing (CMT-FR-48). Returns the URL to
   * open, or null when the read was refused — at which point the chip flips to
   * saying so, exactly as a thumbnail's failed read does.
   */
  const load = async (): Promise<string | null> => {
    try {
      const content = await readCommentAttachment({ discussionId: threadId, digest, taskId });
      const url =
        inlineDataUrl(content.mediaType, content.data) ??
        downloadDataUrl(content.data);
      setSrc({ state: "download", url });
      return url;
    } catch {
      setSrc({ state: "error" });
      return null;
    }
  };

  return [src, load] as const;
}

/**
 * CMT-FR-48: a proposal reference renders as a **control**, not a preview.
 *
 * It holds no content to show, and what it names is a decision the author has to
 * make rather than a picture they have to see — so it is the one attachment
 * whose rendering is an action. CMT-FR-49: it fetches nothing, so a conversation
 * carrying a proposal costs the rail exactly what one carrying a sentence costs.
 *
 * CMT-FR-67: the state comes from `DCP-task-change-proposals.md` by way of the
 * store rather than from the attachment, which carries the identity alone — so a
 * control shows whatever the proposal has since become.
 *
 * CTA-FR-UKIG: and says nothing about it until a reading has answered. A control
 * the reading does not hold is **inert** — the path alone, no word about the
 * proposal, opening nothing — and states that the change is no longer available
 * only once a reading that completed did not return it, on the same terms an
 * attachment whose content could not be loaded says so. The difference is the
 * author's only route to the decision: a control that disowns a proposal still
 * standing leaves it undecidable, with the task's one pending slot held and the
 * agent that made it refused another (DCP-FR-04).
 */
function ProposalAttachmentView({
  attachment,
}: {
  attachment: Extract<Attachment, { kind: "proposal" }>;
}) {
  // CTA-FR-LOOE: asking for the reading it needs is part of rendering it.
  const reference = useProposalReference(
    attachment.draftId,
    attachment.proposalId,
  );
  const state = reference.kind === "known" ? reference.proposal.state : null;
  // CMT-FR-48: the two controls are rendered alike, so they say the same words.
  const label = proposalControlLabel(state, reference.kind === "gone");

  const proposal = reference.kind === "known" ? reference.proposal : null;
  const counts = proposal?.counts;
  // DCR-FR-OZVU: a withdrawn change is not counted.
  const changes = proposal ? reviewedHunkTotal(proposal) : 0;
  const left = undecidedCount(counts);

  return (
    <button
      type="button"
      className="comment-attach__proposal"
      data-testid="comment-attachment-proposal"
      data-state={state ?? (reference.kind === "gone" ? "missing" : "unresolved")}
      disabled={state === null}
      title={label === null ? attachment.path : `${label} — ${attachment.path}`}
      onClick={() => {
        // DCR-FR-HVXK / DCR-FR-03: the route to the review is a scroll of the
        // document column to the first change still to decide, rather than
        // something opening over the task.
        if (proposal) {
          const first = undecidedHunks(proposal)[0];
          if (first) setFocusedHunk(proposal.draftId, first.id);
        }
        openReview(attachment.proposalId);
      }}
    >
      <Icon.Diff size={11} />
      <span className="comment-attach__chip-name">{attachment.path}</span>
      {/* DCR-FR-HVXK: how much the proposal changes, so the author knows what
          they are being asked to read before they go and read it.
          DCR-FR-OYRR: an update comment says what the update did instead. */}
      <ProposalCount update={attachment.update} changes={changes} />
      {/* CTA-FR-UKIG: an unresolved control carries no word about the proposal —
          the type span is absent rather than empty, so nothing on it can be
          read as a claim about what the proposal has become. */}
      {label !== null && (
        <span className="comment-attach__chip-type">{label}</span>
      )}
      {/* DCR-FR-HVXK: where the review is. The document column is to the left of
          the conversation this is read in, and saying so is what makes the
          control's own words explain what activating it will do. */}
      {left > 0 && (
        <span className="comment-attach__proposal-route">Review on the left</span>
      )}
    </button>
  );
}

/**
 * CMT-FR-48 / PCR-FR-RFJC: a `prompt_proposal` reference renders as a
 * **control** on exactly the terms its `proposal` sibling does — rendered alike,
 * naming its file alike, with the same summary of how much it changes, and
 * activated alike: it scrolls the document column of the file's Editor tab to
 * the first undecided change, opening or focusing that tab first.
 *
 * CMT-FR-67: the state comes from `PCP-prompt-change-proposals.md` by way of the
 * store rather than from the attachment, which carries the identity alone.
 * CTA-FR-SACG: and says nothing about it until a reading has answered — a control
 * that disowned a proposal still standing would leave it undecidable, with the
 * artifact's one pending slot held and the agent that made it refused another
 * (PPC-FR-09).
 */
function PromptProposalAttachmentView({
  attachment,
}: {
  attachment: Extract<Attachment, { kind: "promptProposal" }>;
}) {
  // CTA-FR-LOOE: asking for the reading it needs is part of rendering it.
  const reference = usePromptProposalReference(
    attachment.artifactId,
    attachment.proposalId,
  );
  const state = reference.kind === "known" ? reference.proposal.state : null;
  const label = proposalControlLabel(state, reference.kind === "gone");
  const proposal = reference.kind === "known" ? reference.proposal : null;
  const changes = proposal ? reviewedHunkTotal(proposal) : 0;
  const left = undecidedCount(proposal?.counts);

  return (
    <button
      type="button"
      className="comment-attach__proposal"
      data-testid="comment-attachment-prompt-proposal"
      data-state={state ?? (reference.kind === "gone" ? "missing" : "unresolved")}
      disabled={state === null}
      title={label === null ? attachment.path : `${label} — ${attachment.path}`}
      // PCR-FR-RFJC / PCR-FR-18: the tab is opened or focused first where it is
      // not already open, and its document scrolls to the first undecided
      // change.
      onClick={() => showPromptProposal(attachment.artifactId, attachment.proposalId)}
    >
      <Icon.Diff size={11} />
      <span className="comment-attach__chip-name">{attachment.path}</span>
      {/* DCR-FR-HVXK / PCR-FR-RFJC: how much the proposal changes, or what
          the update did. */}
      <ProposalCount update={attachment.update} changes={changes} />
      {label !== null && (
        <span className="comment-attach__chip-type">{label}</span>
      )}
      {left > 0 && (
        <span className="comment-attach__proposal-route">Review in the file</span>
      )}
    </button>
  );
}

/**
 * DCR-FR-HVXK / DCR-FR-OYRR / CMT-FR-48: the summary a proposal control
 * carries, for both reference kinds.
 *
 * The update counts are the comment's own (CMS-FR-BSQB), so they show before
 * a reading of the proposal answers. The count of changes is the proposal's,
 * so it shows only after one does.
 */
export function ProposalCount({
  update,
  changes,
}: {
  update: ProposalUpdateCounts | undefined;
  changes: number;
}) {
  if (update !== undefined) {
    return (
      <span
        className="comment-attach__proposal-count"
        data-testid="comment-attachment-proposal-update"
      >
        {updateSummary(update)}
      </span>
    );
  }
  if (changes <= 0) return null;
  return <span className="comment-attach__proposal-count">{changeCountSummary(changes)}</span>;
}

/**
 * CMT-FR-48 / CMT-FR-67 / CTA-FR-UKIG: what a proposal control says, for both
 * reference kinds.
 *
 * One function so the two are rendered alike: the rail keeps no second treatment
 * for either, and a sentence that drifted between them would be the difference
 * an author reads as a difference in what the control does.
 */
export function proposalControlLabel(
  state: "pending" | "accepted" | "rejected" | null,
  gone: boolean,
): string | null {
  if (state === "accepted") return "Edits accepted";
  if (state === "rejected") return "Edits rejected";
  if (state === "pending") return "Review proposed edits";
  // CTA-FR-SACG: the statement, in the register CMT-FR-49's chip says "could not
  // be loaded" in. A sentence would not fit beside the path within the rail's
  // measure, and one cut at "This proposed task is no l…" states nothing.
  return gone ? "No longer available" : null;
}

function AttachmentView({
  threadId,
  taskId,
  attachment,
}: {
  threadId: string;
  taskId?: string;
  attachment: Exclude<
    Attachment,
    {
      kind:
        | "newDraftProposal"
        | "newDraftSubject"
        | "newChangeProposal"
        | "newChangeSubject"
        | "exportRequest"
        | "agentSurface"
        | "changeActionRequest"
        | "runStartProposal"
        | "decisionCards"
        | "driftCheck"
        | "workQueue"
        | "synthesis"
        | "advisors"
        | "changeProposal"
        | "mapNode"
        | "mapPlanProposal";
    }
  >;
}) {
  const name = attachmentName(attachment);
  const [stored, loadStored] = useBlobSource(threadId, taskId, attachment);
  const [broken, setBroken] = useState(false);

  /**
   * What this attachment resolves to, whichever kind it is.
   *
   * A link is checked rather than trusted (see `safeUrl`) — it arrived from a
   * log file — and, having no bytes here, it is never "loading". A blob comes
   * back through the backend as a URL this module built (CMT-FR-49).
   */
  const source: BlobSource =
    attachment.kind === "url"
      ? ((url) =>
          url === null
            ? ({ state: "error" } as const)
            : isImageAttachment(attachment)
              ? ({ state: "inline", url } as const)
              : ({ state: "download", url } as const))(safeUrl(attachment.url))
      : stored;

  // An image whose bytes the browser then refused is as broken as one that
  // never arrived, so `broken` collapses into the same state.
  const failed = source.state === "error" || broken;

  // CMT-FR-48: an image renders as a thumbnail bounded to the card's measure,
  // and activating it opens it at full size beyond the card.
  if (source.state === "inline" && !failed) {
    return (
      <a
        className="comment-attach__thumb"
        href={source.url}
        target="_blank"
        rel="noreferrer"
        data-testid="comment-attachment-image"
        title={name}
      >
        <img src={source.url} alt={name} onError={() => setBroken(true)} />
      </a>
    );
  }

  // Its bytes are still on the way. Named already, so the card does not jump
  // when they land.
  if (source.state === "loading") {
    return (
      <span className="comment-attach__chip" data-testid="comment-attachment-loading">
        <Icon.Paperclip size={11} />
        <span className="comment-attach__chip-name">{name}</span>
      </span>
    );
  }

  // CMT-FR-48: anything else is a named chip carrying its filename and media
  // type. CMT-FR-49: one whose content could not be loaded says so and names
  // what it points at, rather than leaving an empty frame on the card.
  //
  // A deferred chip has no `href` because it has no bytes yet — activating it
  // reads them and then opens, which is the whole point of not having read them
  // to draw a filename.
  const deferred = source.state === "deferred";
  const document =
    !failed && attachment.kind === "blob" && isDocumentMediaType(attachment.mediaType);
  return (
    <a
      className={document ? "comment-attach__chip comment-attach__chip--document" : "comment-attach__chip"}
      data-testid={failed ? "comment-attachment-broken" : "comment-attachment-chip"}
      data-broken={failed || undefined}
      href={failed || deferred ? undefined : source.url}
      // Focusable while deferred: without an `href` an anchor leaves the tab
      // order, and CMT-FR-35's keyboard reachability applies here too.
      role={deferred ? "button" : undefined}
      tabIndex={deferred ? 0 : undefined}
      target="_blank"
      rel="noreferrer"
      title={failed ? `${name} could not be loaded` : name}
      // CMT-FR-HQDV: a document chip is named by its filename.
      aria-label={document ? name : undefined}
      onClick={
        deferred
          ? (e) => {
              e.preventDefault();
              void loadStored().then((url) => {
                if (url !== null) window.open(url, "_blank", "noreferrer");
              });
            }
          : undefined
      }
      onKeyDown={
        deferred
          ? (e) => {
              if (e.key !== "Enter" && e.key !== " ") return;
              e.preventDefault();
              void loadStored().then((url) => {
                if (url !== null) window.open(url, "_blank", "noreferrer");
              });
            }
          : undefined
      }
    >
      {attachment.kind === "url" ? <Icon.Link size={11} /> : <Icon.Paperclip size={11} />}
      <span className="comment-attach__chip-name">{name}</span>
      <span className="comment-attach__chip-type">
        {failed
          ? "could not be loaded"
          : attachment.kind === "proposal" ||
              attachment.kind === "promptProposal" ||
              attachment.kind === "proposalHunk"
            ? attachment.path
            : attachment.mediaType}
      </span>
      {document && attachment.kind === "blob" && (
        // CMT-FR-HQDV: a document chip shows its size as well.
        <span className="comment-attach__chip-size">{formatByteSize(attachment.bytes)}</span>
      )}
    </a>
  );
}

/**
 * CMT-FR-48 / CMT-FR-50: a posted comment's attachments, below its body.
 *
 * Read-only by construction: there is no removal control anywhere here, because
 * an attachment is immutable with the comment that carries it.
 */
export function CommentAttachmentList({
  threadId,
  taskId,
  attachments,
  author,
}: {
  threadId: string;
  /** MPV-FR-AAFF: the author of the comment, which names the agent of a plan proposal. */
  author?: Participant;
  /** CMS-FR-49: set for a thread in a task, so the read is scoped to it. */
  taskId?: string;
  attachments: readonly Attachment[];
}) {
  const planCard = useContext(PlanCardContext);
  if (attachments.length === 0) return null;
  const driver = author?.kind === "agent" ? author.handle : undefined;
  // ASF-FR-JPNA: a surface panel stands below the attachment list, outside its
  // height cap, so it fills the comment's width and is never cut off.
  const surfaces = attachments.filter((a) => a.kind === "agentSurface");
  // CVP-FR-HRGH: the Advisors list also stands below the capped list, so an
  // expanded list is never cut off.
  const advisors = attachments.filter((a) => a.kind === "advisors");
  // DPR-FR-QMTA: the card of a proposal stands below the capped list too.
  const plans = planCard ? attachments.filter((a) => a.kind === "mapPlanProposal") : [];
  const rest = attachments.filter((a) => a.kind !== "agentSurface" && a.kind !== "advisors").filter((a) => !planCard || a.kind !== "mapPlanProposal");
  return (
    <>
      {rest.length > 0 && (
        <div className="comment__attachments" data-testid="comment-attachments">
          {rest.map((a, i) =>
            a.kind === "proposal" ? (
              <ProposalAttachmentView key={i} attachment={a} />
            ) : a.kind === "promptProposal" ? (
              <PromptProposalAttachmentView key={i} attachment={a} />
            ) : a.kind === "changeProposal" ? (
              // CMT-FR-48 / OCW-FR-COLR: the edits proposed to an OpenSpec change.
              <ChangeProposalAttachmentView key={i} attachment={a} />
            ) : a.kind === "proposalHunk" ? (
              <ProposalHunkControl key={i} attachment={a} />
            ) : a.kind === "newDraftProposal" ? (
              // CMT-FR-MPKL: a reference control that shows the card.
              <NewTaskReferenceControl key={i} attachment={a} />
            ) : a.kind === "newChangeProposal" ? (
              // OCW-FR-BGDN: a reference control that opens the original change.
              <NewChangeReferenceControl key={i} attachment={a} />
            ) : a.kind === "newDraftSubject" || a.kind === "newChangeSubject" ? null : a.kind === "runStartProposal" || a.kind === "decisionCards" || a.kind === "driftCheck" ? null : a.kind === "synthesis" ? null : a.kind === "workQueue" ? (
              // CMS-FR-ZTEP: the link that opens the implementation queue.
              <button
                key={i}
                type="button"
                className="btn btn--default btn--sm"
                onClick={() => requestDashboardThing({ kind: "queue" })}
              >
                Work queue
              </button>
            ) : a.kind === "exportRequest" ? (
              // CMT-FR-HFXL / EXD-FR-UQUD: the export request card.
              <ExportRequestCard key={i} attachment={a} />
            ) : a.kind === "changeActionRequest" ? (
              // OCW-FR-QCPB: a reference control that opens the change.
              <ChangeActionReferenceControl key={i} attachment={a} />
            ) : a.kind === "mapPlanProposal" ? (
              // SMP-FR-PPJB / MPV-FR-IBSF: the summary row of a plan proposal.
              <MapPlanEntry
                key={i}
                discussionId={threadId}
                proposalId={a.proposalId}
                proposer={author?.kind === "agent" ? author.handle : undefined}
                update={a.update}
              />
            ) : a.kind === "mapNode" ? (
              // MPR-FR-PMLX: the focus a message was sent with.
              <MapNodeChip key={i} node={a.node} />
            ) : (
              <AttachmentView
                key={i}
                threadId={threadId}
                taskId={taskId}
                attachment={a}
              />
            ),
          )}
        </div>
      )}
      {plans.length > 0 && (
        <div className="dash-cards">
          {plans.map((a) =>
            a.kind === "mapPlanProposal" ? (
              <MapPlanEntry key={a.proposalId} discussionId={threadId} proposalId={a.proposalId} proposer={driver} update={a.update} />
            ) : null,
          )}
        </div>
      )}
      {advisors.map((a, i) =>
        a.kind === "advisors" ? (
          // CVP-FR-HRGH: the collapsed Advisors list of a Meta turn. Meta is the
          // author of the comment.
          <AdvisorsListView key={`advisors-${i}`} attachment={a} driver={driver} />
        ) : null,
      )}
      {surfaces.map((a) =>
        a.kind === "agentSurface" ? (
          // CMT-FR-DBQC / ASF-FR-ASQV: the panel an agent showed.
          <AgentSurfacePanel key={a.surfaceId} attachment={a} threadId={threadId} />
        ) : null,
      )}
    </>
  );
}
