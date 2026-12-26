/**
 * The one composer of every discussion
 * (`CVP-conversation-presentation.md` CVP-FR-SDMQ, CVP-FR-40, CVP-FR-41,
 * CVP-FR-55, CVP-FR-56).
 *
 * It renders the Markdown input, the agent mention picker, the attachments, the
 * validation, and the typed-error and identity-error display. It has two modes,
 * and the field the author writes in is identical in both:
 *
 * - **reply** continues a discussion that exists. The discussion id is the key
 *   of what the author has typed.
 * - **opening** creates a discussion. It takes the target and the optional
 *   fragment target, and the discussion target key is the key of what the author
 *   has typed. The registry holds nothing for it while it is unposted
 *   (CVP-FR-64).
 *
 * What the author has typed, quoted, and attached is held in the session store
 * (`../../state/discussionSession.ts`), not in this component. Unmounting the
 * composer, changing its owner surface, and closing and reopening a tab all
 * find the same text (CVP-FR-47).
 *
 * Moved from the composer block of `../CommentRail/ThreadCard.tsx` and from
 * `../DraftDiscussion/OpenDiscussion.tsx`, which post, attach, and clear on the
 * same terms.
 */
import { useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";

import { Icon } from "../icons";
import {
  AttachControl,
  PendingAttachmentStrip,
  UnreadableFilesError,
  useAttachmentDraft,
} from "../CommentAttachments";
import { MentionComposer } from "../Agents";
import { agentRoster, type Roster } from "../agentTags";
import { commentErrorMessage } from "./messages";
import { ComposerPlaceholderContext } from "./composerPlaceholder";
import { logDebug, logWarn } from "../../logging";
import {
  belongsToSlot,
  composerPlaceholder,
  conversationTargets,
  dispatchTargets,
  reachesByDefault,
} from "../../state/activeAgents";
import { markCommentOnly } from "../../state/commentOnly";
import { getVoiceState, useVoiceState } from "../../state/voiceSession";
import { threadById } from "../../state/conversationThreads";
import { locatorOf } from "../../state/discussionOrigin";
import { postReply } from "../../hooks/useConversationSession";
import { withSpokenTags } from "../../voice/spokenTags";
import { errorCode } from "../../voice/voiceMessages";
import {
  bindVoiceToDiscussion,
  enterVoiceMode,
  leaveVoiceMode,
  noteComposerChanged,
  registerVoiceComposer,
  type PostOutcome,
  type VoiceComposerHandle,
} from "../../voice/voiceController";
import { boundDiscussionOf } from "../../voice/voiceHandles";
import { agentVoiceOptions } from "../../voice/voiceOptions";
import { VoiceArea, VoiceFeedback } from "./VoiceArea";
import {
  clearComposer,
  clearSentComposer,
  requestDiscussionFoot,
  getDiscussionSession,
  setComposerAttachments,
  setComposerBody,
  setComposerQuotes,
  setDiscussionError,
  setFocusWasComposer,
  useDiscussionSession,
} from "../../state/discussionSession";
import {
  discussionTargetKey,
  type AttachmentInput,
  type CommentQuote,
  type Discussion,
  type DiscussionTarget,
  type FragmentTarget,
  type ProjectAgent,
} from "../../types";
import { isImeComposing, isPostAccelerator } from "./composerKeys";
import { useParticipantLabel } from "../../state/projectIdentity";
import type { TurnDeadline } from "../../state/turnDeadline";
import { TimeoutBar } from "./TimeoutBar";

/** What an opening composer asks for when the author posts. */
export interface OpenDiscussionRequest {
  target: DiscussionTarget;
  /** `null` is a discussion about the whole target. */
  fragmentTarget: FragmentTarget | null;
  body: string;
  attachments: AttachmentInput[];
}

/** VOM-FR-BVNX: a comment of a Factory thread always reaches its slot agent. */
function outcomeOf(heard: Discussion | null, text: string, roster: Roster) {
  const thread: Pick<Discussion, "comments"> & Partial<Discussion> = heard ?? { comments: [] };
  const reached = belongsToSlot(thread) || dispatchTargets(thread, text, roster).length > 0;
  return reached ? "posted" : "reached_nobody";
}

interface ComposerCommon {
  agents: readonly ProjectAgent[];
  /** Off for want of a resolved author identity (CMT-FR-24). */
  disabled?: boolean;
  /** Off while an operation of the surface is in flight. */
  blocked?: boolean;
  /**
   * A typed error from the owner. The composer also records the typed error of
   * its own refused post, so an owner may pass nothing (CMT-FR-34).
   */
  error?: string;
  /** Overrides the accessible name of the text field. */
  ariaLabel?: string;
  /** Overrides the placeholder. A reply names who an untagged message reaches. */
  placeholder?: string;
  /**
   * Raised by an owner to put the caret in the field. A counter, because two
   * requests must both move focus (ACT-FR-QWNP).
   */
  focusSignal?: number;
  /** CMT-FR-32: dismisses the mention picker when another surface opens. */
  dismissSignal?: number;
  /** CMT-FR-32: called when the Attach menu opens, to close the overflow menu. */
  onAttachOpen?: () => void;
  /** CMT-FR-32: advances when the overflow menu opens, to close the Attach menu. */
  attachDismissSignal?: number;
  /**
   * CVP-FR-55: render the discard control even when the field is empty. For the
   * draft card that opens a new fragment-targeted discussion, where it abandons
   * the draft itself (CMT-FR-07).
   */
  alwaysShowCancel?: boolean;
  /**
   * SMP-FR-YLRJ: Escape in the composer with nothing in it acts as the discard
   * control. Absent, Escape does nothing here.
   */
  escapeCancels?: boolean;
  /** DSH-FR-NSQF: the microphone and **Send** alone stand at the right. */
  sendOnly?: boolean;
  /** Called when the author discards. The text and the attachments are cleared first. */
  onCancel?: () => void;
  /**
   * CVP-FR-JSHF: the whole-turn deadline of the discussion's running turn
   * with the most time left. A reply composer draws the timeout bar from it.
   */
  turnDeadline?: TurnDeadline | null;
  /**
   * Attachments the comment carries beside the strip, for a post in either
   * mode — the `map_node` focus of a Map message (SMP-FR-DUUU). Not shown in
   * the strip and not removable there.
   */
  extraAttachments?: readonly AttachmentInput[];
  /**
   * What the owner draws above the field, inside the composer — the Focus chip
   * of the Map column (SMP-FR-DUUU).
   */
  accessory?: ReactNode;
  /**
   * The key the unsent text is kept under, where the owner needs a key finer
   * than the target of an opening composer.
   */
  sessionKey?: string;
}

export type DiscussionComposerProps = ComposerCommon &
  (
    | {
        mode: "reply";
        discussion: Discussion;
        onReply: (
          discussionId: string,
          body: string,
          quotes: CommentQuote[],
          attachments: AttachmentInput[],
        ) => Promise<unknown>;
      }
    | {
        mode: "opening";
        target: DiscussionTarget;
        fragmentTarget?: FragmentTarget | null;
        onOpen: (request: OpenDiscussionRequest) => Promise<Discussion>;
        /** Called with the discussion the backend returned, after the field is cleared. */
        onOpened?: (discussion: Discussion) => void;
      }
  );

function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}

export function DiscussionComposer(props: DiscussionComposerProps) {
  const participantLabel = useParticipantLabel();
  const { agents } = props;
  const sessionKey =
    props.sessionKey ??
    (props.mode === "reply" ? props.discussion.id : discussionTargetKey(props.target));
  const session = useDiscussionSession(sessionKey);
  const latestProps = useRef(props);
  latestProps.current = props;
  const body = session.body;
  const quotes = session.quotes;
  const disabled = props.disabled ?? false;
  const blocked = props.blocked ?? false;
  const [posting, setPosting] = useState(false);
  /** CVP-FR-40: guards the accelerator against a second post mid-flight. */
  const postingRef = useRef(false);
  const rootRef = useRef<HTMLDivElement>(null);

  const attachments = useAttachmentDraft({
    pending: session.attachments,
    onChange: (next) => setComposerAttachments(sessionKey, next),
  });
  // CMT-FR-45: a file that could not be read is not attached, and the
  // composer says so. Nothing else is lost.
  const [attachError, setAttachError] = useState<string | null>(null);
  const addFiles = (files: File[]) => {
    setAttachError(null);
    attachments.addFiles(files).catch((e: unknown) => {
      const names = e instanceof UnreadableFilesError ? e.names : [];
      logWarn(["frontend"], "attachment could not be read", {
        count: names.length > 0 ? names.length : files.length,
        error: errorText(e),
      });
      setAttachError(
        names.length === 1
          ? `${names[0]} could not be read, so it was not attached.`
          : names.length > 1
            ? `${names.join(", ")} could not be read, so they were not attached.`
            : "The files could not be read, so they were not attached.",
      );
    });
  };

  // AGT-FR-29 / AGT-FR-38: both lists, so a live `@all` is bold while one in a
  // project where nobody can answer is left as prose.
  const roster = useMemo(() => agentRoster([...agents]), [agents]);
  const rosterRef = useRef(roster);
  rosterRef.current = roster;
  const thread = props.mode === "reply" ? props.discussion : null;
  /**
   * CTA-FR-IGBO: who a reply carrying no tag of its own reaches. Derived from the
   * comments and the roster rather than held anywhere (CVP-FR-33).
   */
  const recipients = useMemo(
    () => conversationTargets(thread ?? { comments: [] }, roster),
    [thread, roster],
  );
  // FFL-FR-AUNT: a host of the column can name the subject of each composer.
  const hostPlaceholder = useContext(ComposerPlaceholderContext);
  const placeholder =
    props.placeholder ??
    hostPlaceholder ??
    composerPlaceholder(recipients, props.mode);

  // ACT-FR-QWNP: put the caret where the author is about to write.
  const signal = props.focusSignal ?? 0;
  useEffect(() => {
    if (signal === 0) return;
    rootRef.current?.querySelector<HTMLElement>("textarea, [data-voice-focus]")?.focus();
  }, [signal]);

  const error = props.error ?? session.error;
  // CVP-FR-40 / CMT-FR-16: a resolved discussion takes no comment, so nothing
  // here posts into one even where an owner still mounts the field.
  const resolved = thread?.resolved ?? false;
  const canPost = !(disabled || blocked || resolved) && body.trim() !== "";

  /**
   * CMT-FR-34 / CVP-FR-41: a refused post leaves the text, the quotes, and every
   * pending attachment exactly as they were, and the typed error renders inline.
   * The rejection is swallowed here because it is rendered here.
   */
  const send = async (
    text: string,
    voice?: VoiceComposerHandle,
    commentOnly = false,
  ): Promise<PostOutcome> => {
    if (postingRef.current) return "busy";
    postingRef.current = true;
    setPosting(true);
    const current = latestProps.current;
    // VOM-FR-NERG: after the first post of an opening composer created the
    // voice discussion, a transcript posts into that discussion. The handle and
    // not this composer holds it, so it is the same for every moved handle.
    const bound = voice && current.mode === "opening" ? boundDiscussionOf(voice) : null;
    const key = bound?.id ?? sessionKey;
    // What is sent is read now and not from the render, so a recording that
    // ended after this render finds the session as it stands (VOM-FR-WYIE).
    const sent = getDiscussionSession(key);
    const inputs = sent.attachments.map((p) => p.input);
    // CTA-FR-RNUX: each dispatch of this post asks for the mark.
    const unmark = commentOnly ? markCommentOnly(text) : undefined;
    let created: Discussion | undefined;
    let replied: Discussion | undefined;
    try {
      logDebug(["frontend"], "a discussion composer posts", {
        mode: bound ? "reply" : current.mode,
        key,
      });
      if (current.mode === "reply") {
        await current.onReply(
          current.discussion.id,
          text,
          [...sent.quotes],
          [...(current.extraAttachments ?? []), ...inputs],
        );
      } else if (bound) {
        replied = await postReply(
          locatorOf(current.target),
          bound.id,
          text,
          [...sent.quotes],
          [...(current.extraAttachments ?? []), ...inputs],
          current.agents,
        );
      } else {
        created = await current.onOpen({
          target: current.target,
          fragmentTarget: current.fragmentTarget ?? null,
          body: text,
          attachments: [...(current.extraAttachments ?? []), ...inputs],
        });
      }
    } catch (e) {
      // CMT-FR-51: the pending strip is intact, so the offending entry is
      // removed and the comment posted without retyping.
      setDiscussionError(key, errorText(e));
      logWarn(["frontend"], "a discussion composer post was refused", {
        mode: bound ? "reply" : current.mode,
        key,
      });
      unmark?.();
      return "failed";
    } finally {
      postingRef.current = false;
      setPosting(false);
    }
    // Only a post that landed clears the composer, and only of what it sent.
    clearSentComposer(key, sent);
    setDiscussionError(key, undefined);
    // CVP-FR-CUKV: a reply returns its discussion to the foot. An opening post
    // creates a discussion whose list opens at its foot.
    if (current.mode === "reply") requestDiscussionFoot(current.discussion.id);
    else if (bound) requestDiscussionFoot(bound.id);
    if (created && getVoiceState().activeKey === sessionKey) {
      bindVoiceToDiscussion(sessionKey, created);
    }
    if (current.mode === "opening" && created) current.onOpened?.(created);
    unmark?.();
    // VOM-FR-BVNX.
    const heard =
      created ?? replied ?? (current.mode === "reply" ? current.discussion : null);
    return outcomeOf(heard, text, rosterRef.current);
  };

  const post = async (commentOnly = false) => {
    if (canPost) await send(body, undefined, commentOnly);
  };

  /** VOM-FR-TISN: voice mode is on in this composer. */
  const voiceState = useVoiceState();
  const voiceOn = voiceState.activeKey === sessionKey;
  const [expanded, setExpanded] = useState(false);
  const fieldShown = !voiceOn || expanded;

  // VOM-FR-WYIE: the controller reaches this composer through a handle, because
  // a recording can end after any number of renders.
  const blockedRef = useRef(false);
  blockedRef.current = disabled || blocked || resolved;
  const sendRef = useRef(send);
  sendRef.current = send;
  const agentsRef = useRef(agents);
  agentsRef.current = agents;
  useEffect(() => {
    /** The discussion that a transcript of `handle` joins, or will open. */
    const threadHeard = (handle: VoiceComposerHandle) => {
      const current = latestProps.current;
      if (current.mode === "reply") return current.discussion;
      const bound = boundDiscussionOf(handle);
      return bound ? (threadById(bound.id) ?? bound) : { comments: [], target: current.target };
    };
    const handle: VoiceComposerHandle = {
      post: (spoken) => {
        // The session key that a transcript joins, after VOM-FR-NERG moved it.
        const key = boundDiscussionOf(handle)?.id ?? sessionKey;
        const held = getDiscussionSession(key).body.trimEnd();
        return sendRef.current(held === "" ? spoken : `${held}\n${spoken}`, handle);
      },
      // VOM-FR-YTKV, VOM-FR-FUFE: the comment of a spoken answer. It goes while
      // a question set stands, so the disabled composer does not block it.
      postAnswer: async (text) => {
        const current = latestProps.current;
        if (current.mode !== "reply") return "failed";
        try {
          await current.onReply(current.discussion.id, text, [], []);
        } catch (e) {
          logWarn(["frontend", "ai"], "the comment of a spoken answer was refused", {
            code: errorCode(e),
          });
          return "failed";
        }
        // CVP-FR-CUKV: a spoken answer is a post of the author.
        requestDiscussionFoot(current.discussion.id);
        return outcomeOf(threadById(current.discussion.id) ?? current.discussion, text, rosterRef.current);
      },
      tagged: (transcript) => withSpokenTags(transcript, rosterRef.current),
      // VOM-FR-RNBS, CTA-FR-QWLB: who a typed comment of this text reaches.
      targets: (text) =>
        dispatchTargets(threadHeard(handle), text, rosterRef.current),
      reachesByDefault: (text) =>
        reachesByDefault(threadHeard(handle), text, rosterRef.current),
      blocked: () => blockedRef.current,
      nicknames: () => [...rosterRef.current.nicknames],
      // VOM-FR-QWMK: the target whose document language a transcript takes.
      target: () => {
        const current = latestProps.current;
        if (current.mode === "reply") return current.discussion.target;
        return boundDiscussionOf(handle)?.target ?? current.target;
      },
      voiceOf: (agentId) =>
        agentsRef.current.find((a) => a.agent.id === agentId)?.agent.voice || null,
      voiceOptionsOf: (agentId) =>
        agentVoiceOptions(agentsRef.current.find((a) => a.agent.id === agentId)?.agent),
    };
    return registerVoiceComposer(sessionKey, handle);
  }, [sessionKey]);

  // VOP-FR-QZCE, VOM-FR-LNUH: an open VAD session follows the composer.
  useEffect(() => {
    noteComposerChanged();
  }, [disabled, blocked, resolved, roster]);

  // VOM-FR-LAQO: the field is hidden, so focus goes to the record control.
  useEffect(() => {
    if (voiceOn && !expanded) {
      rootRef.current?.querySelector<HTMLElement>("[data-voice-focus]")?.focus();
    }
  }, [voiceOn, expanded]);

  // VOM-FR-LAQO: a switch of the input mode replaces the control that held focus,
  // so the control of the new mode takes it. Focus that the author moved stays.
  // WebKit puts focus on the surface after a click on a button, so an ancestor
  // that holds focus counts as no focus too.
  const inputMode = voiceState.inputMode;
  useEffect(() => {
    if (!voiceOn || expanded) return;
    const active = document.activeElement;
    const lost = active === null || active === document.body || active.contains(rootRef.current);
    if (lost) rootRef.current?.querySelector<HTMLElement>("[data-voice-focus]")?.focus();
  }, [inputMode, voiceOn, expanded]);

  /**
   * CVP-FR-40 / CMT-FR-70: Ctrl+Enter or Cmd+Enter posts and prevents the newline.
   * It acts only on a body that is not empty, never while a post is in flight,
   * while the composer is disabled or the discussion is resolved, and never during
   * an IME composition. The mention picker keeps its own keys: the text area does
   * not offer this event to us while the picker is open.
   */
  const onKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    // SMP-FR-YLRJ: only a composer with nothing to lose discards on Escape.
    if (e.key === "Escape" && props.escapeCancels === true && !isImeComposing(e)) {
      if (body !== "" || quotes.length > 0 || attachments.pending.length > 0) return;
      e.preventDefault();
      logDebug(["frontend"], "empty composer discarded with Escape", { mode: props.mode });
      discard();
      return;
    }
    if (!isPostAccelerator(e)) return;
    if (!canPost || postingRef.current) return;
    e.preventDefault();
    // CTA-FR-RNUX: with Shift, the comment asks for no answer.
    void post(e.shiftKey);
  };

  const leaveVoice = () => {
    setExpanded(false);
    leaveVoiceMode();
  };

  const discard = () => {
    clearComposer(sessionKey);
    // CMT-FR-46: the strip goes with the typed body.
    props.onCancel?.();
  };

  const showDiscard =
    !props.sendOnly &&
    (props.alwaysShowCancel === true ||
      body !== "" ||
      quotes.length > 0 ||
      attachments.pending.length > 0);

  const authorOf = (commentId: string): string => {
    const c = thread?.comments.find((x) => x.id === commentId);
    return c ? participantLabel(c.author) : "";
  };

  if (resolved) return null;

  return (
    <div
      ref={rootRef}
      className="comment-card__reply"
      data-testid="discussion-composer"
      data-mode={props.mode}
      data-composer-key={sessionKey}
      onFocusCapture={(e) => {
        const target = e.target as HTMLElement;
        setFocusWasComposer(
          sessionKey,
          target.tagName === "TEXTAREA" || target.dataset.voiceRecord !== undefined,
        );
      }}
    >
      {quotes.map((q, i) => (
        <div key={i} className="comment__quoted comment__quoted--pending">
          ❝ {authorOf(q.commentId)}: {q.excerpt}
          <button
            aria-label="Remove quote"
            title="Remove quote"
            onClick={() =>
              setComposerQuotes(
                sessionKey,
                quotes.filter((_, j) => j !== i),
              )
            }
          >
            <Icon.X size={11} />
          </button>
        </div>
      ))}
      {props.accessory}
      <div
        className="comment-composer"
        // CMT-FR-45: a file dropped on the composer attaches without the Attach
        // control being opened.
        onDragOver={(e) => e.preventDefault()}
        onDrop={(e) => {
          const files = Array.from(e.dataTransfer?.files ?? []);
          if (files.length === 0) return;
          e.preventDefault();
          addFiles(files);
        }}
      >
        {/* CVP-FR-55: one field. Attach leads, the message is between, Post
            trails, all on one line. */}
        {voiceOn && (
          <div className="comment-composer__row">
            {/* VOM-FR-NPLU, VOM-FR-HCMT. */}
            <button
              className="btn btn--ghost btn--icon-sm comment-composer__control comment-composer__voice-expand"
              aria-label={expanded ? "Hide text field" : "Show text field"}
              title={expanded ? "Hide text field" : "Show text field"}
              aria-expanded={expanded}
              data-testid="voice-expand"
              onClick={() => setExpanded((open) => !open)}
            >
              <Icon.CaretRight size={13} />
            </button>
            <VoiceArea disabled={disabled || blocked} />
            <VoiceButton on onToggle={leaveVoice} ready />
          </div>
        )}
        {fieldShown && (
        <div className="comment-composer__row">
          <AttachControl
            disabled={disabled || blocked}
            onFiles={(files) => addFiles([...files])}
            onLink={attachments.addLink}
            onOpen={props.onAttachOpen}
            dismissSignal={props.attachDismissSignal}
            align="leading"
          />
          <MentionComposer
            className="comment-card__composer"
            // CTA-FR-EMQS: the accessible name does not carry the recipients.
            ariaLabel={
              props.ariaLabel ??
              (props.mode === "reply"
                ? (hostPlaceholder ?? `Reply to thread ${props.discussion.id}`)
                : "Start a discussion")
            }
            placeholder={placeholder}
            value={body}
            disabled={disabled || blocked}
            agents={agents as ProjectAgent[]}
            onChange={(next) => setComposerBody(sessionKey, next)}
            onKeyDown={onKeyDown}
            // CVP-FR-56: one line to start, five at most.
            autoGrow
            onPaste={(e) => {
              // CMT-FR-45: pasted image data attaches; a paste carrying no file
              // is ordinary text and reaches the field untouched.
              const files = Array.from(e.clipboardData?.files ?? []);
              if (files.length === 0) return;
              e.preventDefault();
              addFiles(files);
            }}
            dismissSignal={props.dismissSignal}
          />
          {/* CMT-FR-11: rendered only while there is something to discard. */}
          {showDiscard && (
            <button
              className="btn btn--ghost btn--icon-sm comment-composer__control"
              aria-label="Cancel"
              title="Cancel"
              onClick={discard}
            >
              <Icon.X size={13} />
            </button>
          )}
          {/* VOM-FR-LAHW, VOM-FR-UXKL. */}
          {!voiceOn && (
            <VoiceButton
              on={false}
              ready={voiceState.providerReady}
              onToggle={() =>
                props.mode === "reply"
                  ? enterVoiceMode(sessionKey, props.discussion)
                  : enterVoiceMode(sessionKey, null, props.target)
              }
            />
          )}
          {/* CTA-FR-RNUX: only while there is something to post. */}
          {!props.sendOnly && body.trim() !== "" && (
            <button
              className="btn btn--ghost btn--icon-sm comment-composer__control"
              aria-label="Comment only"
              title="Comment only: no agent answers (Shift+Cmd/Ctrl+Enter)"
              data-testid="comment-only"
              disabled={!canPost || posting}
              onClick={() => void post(true)}
            >
              <Icon.Comment size={13} />
            </button>
          )}
          <button
            className="btn btn--ghost btn--icon-sm comment-composer__control comment-card__post"
            aria-label={props.sendOnly ? "Send" : "Post"}
            title={props.sendOnly ? "Send" : "Post"}
            disabled={!canPost || posting}
            onClick={() => void post()}
          >
            <Icon.Send size={13} />
          </button>
        </div>
        )}
        {/* CMT-FR-46: the pending strip sits inside the field. */}
        <PendingAttachmentStrip
          pending={attachments.pending}
          onRemove={attachments.removeAt}
        />
        {/* CVP-FR-JSHF: under the field of a reply composer while a turn of
            the discussion runs with a deadline. */}
        {props.mode === "reply" && props.turnDeadline && (
          <TimeoutBar deadline={props.turnDeadline} />
        )}
      </div>
      {/* CMT-FR-34: a failed operation attaches to the composer that triggered
          it and leaves the content intact. */}
      {error && (
        <div
          className="comment-card__error"
          role="alert"
          data-testid="discussion-composer-error"
        >
          {commentErrorMessage(error)}
        </div>
      )}
      {attachError && (
        <div
          className="comment-card__error"
          role="alert"
          data-testid="discussion-composer-attach-error"
        >
          {attachError}
        </div>
      )}
      {voiceOn && <VoiceFeedback />}
    </div>
  );
}

const NO_PROVIDER = "Voice needs a verified Voice AI provider. Set one in Settings.";

/** VOM-FR-LAHW, VOM-FR-UXKL: the switch of voice mode. */
export function VoiceButton(props: { on: boolean; ready: boolean; onToggle: () => void }) {
  const name = props.on ? "Leave voice mode" : "Voice mode";
  return (
    <button
      className="btn btn--ghost btn--icon-sm comment-composer__control comment-composer__voice-toggle"
      aria-label={name}
      aria-pressed={props.on}
      aria-description={props.ready ? undefined : NO_PROVIDER}
      title={props.ready ? name : NO_PROVIDER}
      data-testid="voice-button"
      disabled={!props.ready}
      onClick={props.onToggle}
    >
      <Icon.Mic size={13} />
    </button>
  );
}
