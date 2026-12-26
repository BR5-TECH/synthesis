/**
 * ACT-FR-QWNP / ACT-FR-BRZK / NAW-FR-32 / DDS-FR-VHZN: how a discussion of a
 * draft or of a file is begun.
 *
 * The composer sits **in the column** rather than in the action control's own
 * floating surface: on this tab the conversation is already on screen, so a
 * floating composer would be a second place to write into a surface that is
 * right there — and it would cover the draft the message is about.
 *
 * The composer is the shared `DiscussionComposer` in its opening mode, so the
 * first message of a discussion is written exactly as every later one is: the
 * mention picker, the attachment strip, and Ctrl+Enter or Cmd+Enter to post
 * (DDS-FR-LPSC). What this file owns is the statement above it, which says what
 * the column holds while it shows no transcript.
 *
 * Why posting is unavailable is said by the column above rather than here
 * (NAW-FR-33, CMT-FR-24): the reason is the same whichever composer is
 * standing, and stating it twice would put two copies of one sentence on the
 * surface at once.
 */
import type { ReactNode } from "react";

import { DiscussionComposer, type OpenDiscussionRequest } from "../discussion";
import type {
  AttachmentInput,
  Discussion,
  DiscussionTarget,
  FragmentTarget,
  ProjectAgent,
  NewChangeSubjectReference,
  NewDraftSubjectReference,
  ProposalHunkReference,
} from "../../types";

/** DDS-FR-RHKW: the change a new hunk discussion is about. */
export interface HunkOpening {
  /** DCR-FR-AMLR: or the proposed draft a new discussion is about. */
  /** OCW-FR-BGDN: or the proposed change a new discussion is about. */
  reference: ProposalHunkReference | NewDraftSubjectReference | NewChangeSubjectReference;
  /** The change's place in its proposal, for `change N of M`. */
  position: number;
  total: number;
}

/**
 * What a host of its own words puts in place of the column's statement and of
 * the composer's names. The Map tab says what its planning conversation is
 * (SMP-FR-XGBI), and keeps one unsent text for each node (SMP-FR-AUFA).
 */
export interface OpeningCopy {
  /** The statement for a state, or null for the column's own. */
  statement?: (state: OpenState, resolved: number) => { lead: string; hint: string } | null;
  ariaLabel?: string;
  placeholder?: string;
  /** The session key of the composer's unsent text. */
  sessionKey?: string;
}

/** DDS layout: the states a column showing no transcript can be in. */
export type OpenState =
  /** Nobody has spoken about this item. */
  | "unspoken"
  /** Every discussion about it is resolved. */
  | "resolved"
  /** The author is writing the first message of another discussion. */
  | "another"
  /** The author is writing the first message of a discussion about a passage. */
  | "fragment"
  /** The author is writing the first message of a discussion about one change. */
  | "hunk";

/**
 * What the column says about the state it is in, and what the composer begins.
 *
 * Each states the case plainly and says what to do next, in the interface's own
 * voice. None of them apologises and none is vague about what the column holds.
 */
function statementFor(
  state: OpenState,
  resolved: number,
  hunk: HunkOpening | null,
  noun: string,
  material: string,
): { lead: string; hint: string } {
  if (state === "hunk" && hunk?.reference.kind === "newDraftSubject") {
    // DCR-FR-AMLR: talking about a proposed draft decides nothing.
    return {
      lead: `This begins a discussion about part ${hunk.position} of ${hunk.total} of the decomposition.`,
      hint: "The proposed change is not decided by this discussion. Accept or reject it on its card.",
    };
  }
  if (state === "hunk" && hunk?.reference.kind === "newChangeSubject") {
    // OCW-FR-BGDN: talking about a proposed OpenSpec change decides nothing.
    return {
      lead: `This begins a discussion about part ${hunk.position} of ${hunk.total} of the split.`,
      hint: "The proposed OpenSpec change is not decided by this discussion. Accept or reject it on its card.",
    };
  }
  if (state === "hunk") {
    // DDS-FR-RHKW: the composer names the change it is about. DCR-FR-JTXE: and
    // says that talking about it decides nothing.
    const which =
      hunk !== null && hunk.position > 0
        ? `edit ${hunk.position} of ${hunk.total}`
        : "one proposed edit";
    // DCR-FR-JGBZ: a question about one step of the diagram of the edit.
    const step = hunk?.reference.kind === "proposalHunk" ? hunk.reference.step : undefined;
    return {
      lead: `This begins a discussion about ${step ? `the step “${step.label}” of ` : ""}${which}.`,
      hint: "The edit is not decided by this discussion. Accept or reject it in the document.",
    };
  }
  if (state === "fragment") {
    return {
      lead: "This begins a discussion about the passage you selected.",
      hint: `The passage stays marked in the ${material} while the discussion is open.`,
    };
  }
  if (state === "resolved") {
    return {
      lead:
        resolved === 1
          ? `The discussion about this ${noun} is resolved.`
          : `Every discussion about this ${noun} is resolved.`,
      hint:
        `Open ${resolved === 1 ? "it" : "them"} above to read what was said, ` +
        "or address an agent by name to begin another.",
    };
  }
  if (state === "another") {
    return {
      lead: `This begins another discussion about this ${noun}.`,
      hint: "The discussions above stay where they are, and this one joins them.",
    };
  }
  return {
    lead: `Nothing has been said about this ${noun} yet.`,
    hint:
      "Address an agent by name and the conversation is read here, beside the " +
      `${material} it is about.`,
  };
}

export function OpenDiscussion({
  agents,
  disabled,
  error,
  state,
  resolved,
  target,
  noun,
  material,
  fragment,
  hunk = null,
  copy,
  accessory,
  attachments,
  onOpen,
  onOpened,
  onCancel,
  cancellable = false,
  failure = null,
}: {
  agents: readonly ProjectAgent[];
  disabled: boolean;
  /** CMT-FR-34: the typed refusal of the last post, if it was refused. */
  error?: string;
  /**
   * DDS layout: which state the column is in.
   *
   * The statement says what the column holds, so each state has its own. A
   * draft whose discussions are every one resolved has been spoken about, and
   * one whose author is opening another has been too — telling either of them
   * that nothing has been said would be untrue. Saying nothing at all is worse:
   * a panel that is empty and silent reads as a fault rather than as a state.
   */
  state: OpenState;
  /** CMT-FR-17: how many resolved discussions the disclosure above holds. */
  resolved: number;
  /** What the discussion is about: the draft, or the file. */
  target: DiscussionTarget;
  /** What the statements call the item: `draft`, `file`, or `specification`. */
  noun: string;
  /** What the item's text is called: the draft's `prompt`, or the file. */
  material: string;
  /** DDS-FR-QMBC: the passage the discussion will be about, if it has one. */
  fragment: FragmentTarget | null;
  /** DDS-FR-RHKW: the change the discussion will be about, if it is one. */
  hunk?: HunkOpening | null;
  /** The host's own words, where it has them. */
  copy?: OpeningCopy;
  /** SMP-FR-DUUU: a control the composer carries. */
  accessory?: ReactNode;
  /** SMP-FR-DUUU: the attachments the opening post carries. */
  attachments?: AttachmentInput[];
  onOpen: (request: OpenDiscussionRequest) => Promise<Discussion>;
  onOpened: (discussion: Discussion) => void;
  /** The author discarded the composer. */
  onCancel: () => void;
  /**
   * SMP-FR-HZIG / SMP-FR-YLRJ: the host has a way back from this composer.
   * Cancel then shows with no text, and Escape with no text cancels.
   */
  cancellable?: boolean;
  /**
   * CMT-FR-ESNG: the failed read of the column, shown in place of the
   * statement. The composer below stays.
   */
  failure?: ReactNode;
}) {
  const statement =
    copy?.statement?.(state, resolved) ?? statementFor(state, resolved, hunk, noun, material);
  const extra = [...(hunk !== null ? [hunk.reference] : []), ...(attachments ?? [])];

  return (
    <div className="dds-open" data-testid="draft-open-discussion">
      {/* DDS layout: a statement about an empty column is about the column
          rather than about a message, so it stands in the middle of the space
          it describes rather than at the foot where the newest message would
          be — and the composer below keeps the foot it holds in every other
          state. It takes the measure a message takes, so what stands in the
          empty column is where the first message will come. */}
      <div className="dds-open__statement" data-state={state}>
        {failure ?? (
          <>
            <p className="dds-open__lead t-ui-sm">{statement.lead}</p>
            <p className="dds-open__hint t-ui-xs">{statement.hint}</p>
          </>
        )}
        {fragment !== null && (
          <p
            className="comment-card__quote"
            title={fragment.quote}
            data-testid="discussion-opening-fragment"
          >
            ❝ {fragment.quote}
          </p>
        )}
      </div>
      <DiscussionComposer
        mode="opening"
        target={target}
        fragmentTarget={fragment}
        agents={agents}
        disabled={disabled}
        error={error}
        ariaLabel={copy?.ariaLabel ?? `Discuss this ${noun}`}
        placeholder={copy?.placeholder ?? `Ask @Gerald about this ${noun}…`}
        sessionKey={copy?.sessionKey}
        accessory={accessory}
        alwaysShowCancel={cancellable || fragment !== null || hunk !== null}
        escapeCancels={cancellable}
        extraAttachments={extra.length > 0 ? extra : undefined}
        onOpen={onOpen}
        onOpened={onOpened}
        onCancel={onCancel}
      />
    </div>
  );
}
