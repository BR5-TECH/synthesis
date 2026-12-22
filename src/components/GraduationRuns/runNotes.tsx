/**
 * The agent notes and the follow-ups of one run
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-LKDU,
 * GRU-FR-PKUH, GRU-FR-HZES, GRU-FR-HFOJ, GRU-FR-JVPU, GRU-FR-VNOS).
 *
 * Two lists of the run region, read from the run record
 * (`../../../specifications/core/RNF-run-notes-and-follow-ups.md`). A note
 * offers **Acknowledge** and a copy control. A follow-up offers **Create draft** and **Dismiss**,
 * and an accepted one offers **Open draft**. The text of each entry is text of
 * an agent, so it renders as escaped text. A refusal renders on its row, and
 * the row keeps its state.
 */

import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { openDraftTab } from "../../state/decompositionRoutes";
import { minutesLabel } from "../../state/graduation/currentTurn";
import { graduationErrorMessage, splitTyped } from "../../state/graduation/messages";
import { followUpEntryId, noteEntryId } from "../../state/graduation/runEntries";
import { showToast } from "../../state/toasts";
import type { AgentNote, FollowUp, FollowUpDecision, GraduationRun } from "../../types";
import { Icon } from "../icons";
import { CopyNoteButton } from "./CopyNoteButton";
import { decisionTurnLabel } from "./escalationsLog";

/** The raw text of a refusal: a bare string, or the message of an error. */
function rawOf(reason: unknown): string {
  if (typeof reason === "string") return reason;
  if (reason instanceof Error) return reason.message;
  return String(reason);
}

/** GRU-FR-VNOS: a refusal of `acknowledge_agent_note` or `decide_follow_up`, in words. */
export function notesRefusal(reason: unknown): string {
  const raw = rawOf(reason);
  switch (splitTyped(raw)[0]) {
    case "unknown_note":
      return "The run does not hold this note now.";
    case "unknown_follow_up":
      return "The run does not hold this follow-up now.";
    case "follow_up_decided":
      return "This follow-up has a decision already.";
    case "run_not_found":
      return "The run was not found.";
    default:
      // RNF-FR-ALUP: a typed error of the draft storage.
      return graduationErrorMessage(raw);
  }
}

/** GRU-FR-LKDU / GRU-FR-HFOJ: the turn, the pass, and the age of an entry. */
function entryMeta(entry: { turnKind: string; pass: number; at: string }, nowMs: number): string {
  const at = Date.parse(entry.at);
  const parts = [decisionTurnLabel(entry.turnKind), `pass ${entry.pass}`];
  if (!Number.isNaN(at)) {
    const span = minutesLabel(at, nowMs);
    parts.push(span === "under 1 min" ? "just now" : `${span} ago`);
  }
  return parts.join(" · ");
}

function count(n: number, one: string, many: string): string {
  return n === 1 ? `1 ${one}` : `${n} ${many}`;
}

/**
 * The entries as the region shows them. The answer of an accepted command is
 * shown at once, also before the run is read again. The states only move
 * forward, so an entry of the answer replaces the entry of the run only while
 * that entry is still in its first state.
 */
function withAnswers<T extends { id: string; state: string }>(
  entries: readonly T[],
  answers: Readonly<Record<string, T>>,
  first: string,
): T[] {
  return entries.map((entry) => {
    const answer = answers[entry.id];
    return answer && entry.state === first ? answer : entry;
  });
}

export interface RunNotesProps {
  run: GraduationRun;
  /** The backend accepted a command, so the run is read again. */
  onChanged: () => void;
  /** GRU-FR-JVPU: opens a draft. The shell route opens it where a host gives none. */
  onOpenDraft?: (draftId: string) => void;
  /** The time the ages count from. */
  nowMs?: number;
}

export function RunNotes({ run, onChanged, onOpenDraft, nowMs = Date.now() }: RunNotesProps) {
  // One entry id in flight at a time for each row, and the refusal of a row.
  const [pending, setPending] = useState<ReadonlySet<string>>(new Set());
  // The calls in flight now, read at the click, so two quick clicks send one.
  const inFlight = useRef<Set<string>>(new Set());
  // The row whose call ended, to take the focus back after the render that
  // removed or freed its button.
  const restore = useRef<HTMLElement | null>(null);
  useEffect(() => {
    const row = restore.current;
    if (!row) return;
    restore.current = null;
    const lost = !document.activeElement || document.activeElement === document.body;
    if (row.isConnected && lost) row.focus({ preventScroll: true });
  });
  const [refusals, setRefusals] = useState<Readonly<Record<string, string>>>({});
  const [noteAnswers, setNoteAnswers] = useState<Readonly<Record<string, AgentNote>>>({});
  const [followUpAnswers, setFollowUpAnswers] = useState<Readonly<Record<string, FollowUp>>>({});
  const notes = withAnswers(run.agentNotes ?? [], noteAnswers, "new");
  const followUps = withAnswers(run.followUps ?? [], followUpAnswers, "proposed");
  if (notes.length === 0 && followUps.length === 0) return null;

  const openDraft = (draftId: string) => (onOpenDraft ? onOpenDraft(draftId) : openDraftTab(draftId));

  /** Runs one command for the row of `key`, and keeps its refusal on the row. */
  const perform = async (key: string, command: () => Promise<GraduationRun>, after: (run: GraduationRun) => void) => {
    if (inFlight.current.has(key)) return;
    inFlight.current.add(key);
    // The row of the button, so a keyboard user keeps the place when the
    // button goes away or the call is refused.
    const row = document.activeElement instanceof HTMLElement ? document.activeElement.closest<HTMLElement>("li.run-entry") : null;
    setPending((held) => new Set(held).add(key));
    setRefusals((held) => {
      const next = { ...held };
      delete next[key];
      return next;
    });
    try {
      const answered = await command();
      after(answered);
      onChanged();
    } catch (reason) {
      setRefusals((held) => ({ ...held, [key]: notesRefusal(reason) }));
      throw reason;
    } finally {
      inFlight.current.delete(key);
      setPending((held) => {
        const next = new Set(held);
        next.delete(key);
        return next;
      });
      // The focus goes back to the row where the answer leaves it on nothing.
      restore.current = row;
    }
  };

  const acknowledge = (note: AgentNote) => {
    const key = noteEntryId(note.id);
    logInfo(["frontend"], "agent note acknowledge asked", { runId: run.id, noteId: note.id });
    perform(
      key,
      () => api.acknowledgeAgentNote(run.id, note.id),
      (answered) => {
        const held = answered.agentNotes?.find((n) => n.id === note.id);
        if (held) setNoteAnswers((all) => ({ ...all, [note.id]: held }));
        logInfo(["frontend"], "agent note acknowledged", { runId: run.id, noteId: note.id });
      },
    ).catch((reason) => {
      logWarn(["frontend"], "agent note acknowledge refused", {
        runId: run.id,
        noteId: note.id,
        code: splitTyped(rawOf(reason))[0],
      });
    });
  };

  const decide = (followUp: FollowUp, decision: FollowUpDecision) => {
    const key = followUpEntryId(followUp.id);
    logInfo(["frontend"], "follow-up decision asked", { runId: run.id, followUpId: followUp.id, decision });
    perform(
      key,
      () => api.decideFollowUp(run.id, followUp.id, decision),
      (answered) => {
        const held = answered.followUps?.find((f) => f.id === followUp.id);
        if (held) setFollowUpAnswers((all) => ({ ...all, [followUp.id]: held }));
        logInfo(["frontend"], "follow-up decided", {
          runId: run.id,
          followUpId: followUp.id,
          decision,
          changeRequest: Boolean(held?.changeRequestFeatureId),
        });
        // GRU-FR-VNOS: an accepted follow-up names its draft in an Info toast.
        if (decision === "accept") announceDraft(held ?? followUp, openDraft);
      },
    ).catch((reason) => {
      logWarn(["frontend"], "follow-up decision refused", {
        runId: run.id,
        followUpId: followUp.id,
        decision,
        code: splitTyped(rawOf(reason))[0],
      });
    });
  };

  return (
    <>
      {notes.length > 0 && (
        <AgentNotesList
          runId={run.id}
          notes={notes}
          nowMs={nowMs}
          pending={pending}
          refusals={refusals}
          onAcknowledge={acknowledge}
        />
      )}
      {followUps.length > 0 && (
        <FollowUpsList
          runId={run.id}
          followUps={followUps}
          nowMs={nowMs}
          pending={pending}
          refusals={refusals}
          onDecide={decide}
          onOpenDraft={openDraft}
        />
      )}
    </>
  );
}

/** GRU-FR-VNOS: the Info toast of an accepted follow-up. */
function announceDraft(followUp: FollowUp, openDraft: (draftId: string) => void): void {
  const feature = followUp.changeRequestFeatureId ?? null;
  const draftId = followUp.draftId ?? null;
  showToast(
    {
      key: `follow-up-accepted:${followUp.id}:${draftId ?? ""}`,
      level: "Info",
      title: "Draft created",
      body: feature
        ? `The draft "${followUp.title}" is created. The draft is also a change request of the feature ${feature}.`
        : `The draft "${followUp.title}" is created.`,
      address: null,
      link: draftId ? { label: "Open draft", onActivate: () => openDraft(draftId) } : null,
    },
    { priority: true },
  );
}

function RowRefusal({ text, testId }: { text: string | undefined; testId: string }) {
  if (!text) return null;
  return (
    <p className="run-entry__refusal" role="alert" data-testid={testId}>
      {text}
    </p>
  );
}

/** GRU-FR-LKDU / GRU-FR-PKUH. */
function AgentNotesList({
  runId,
  notes,
  nowMs,
  pending,
  refusals,
  onAcknowledge,
}: {
  runId: string;
  notes: AgentNote[];
  nowMs: number;
  pending: ReadonlySet<string>;
  refusals: Readonly<Record<string, string>>;
  onAcknowledge: (note: AgentNote) => void;
}) {
  const fresh = notes.filter((note) => note.state === "new").length;
  return (
    <section className="run-ledger" aria-label="Agent notes" data-testid="graduation-agent-notes">
      <div className="run-ledger__head">
        <h4 className="t-eyebrow">Agent notes</h4>
        <span className="run-ledger__meta">
          {count(notes.length, "note", "notes")}
          {fresh > 0 ? ` · ${fresh} new` : ""}
        </span>
      </div>
      <ul className="run-ledger__group">
        {notes.map((note) => (
          <AgentNoteRow
            key={note.id}
            runId={runId}
            note={note}
            nowMs={nowMs}
            busy={pending.has(noteEntryId(note.id))}
            refusal={refusals[noteEntryId(note.id)]}
            onAcknowledge={onAcknowledge}
          />
        ))}
      </ul>
    </section>
  );
}

function AgentNoteRow({
  runId,
  note,
  nowMs,
  busy,
  refusal,
  onAcknowledge,
}: {
  runId: string;
  note: AgentNote;
  nowMs: number;
  busy: boolean;
  refusal: string | undefined;
  onAcknowledge: (note: AgentNote) => void;
}) {
  // GRU-FR-HZES: a failed copy stays on the row until a later copy succeeds.
  const [copyFailed, setCopyFailed] = useState(false);
  return (
    <li
      className="run-entry"
      data-entry-id={noteEntryId(note.id)}
      tabIndex={-1}
      data-testid={`graduation-agent-note-${note.id}`}
    >
      <div className="run-entry__line run-entry__line--note">
        {/* GRU-FR-LKDU: the level in its word, the warning in the warning tone. */}
        <span className={note.level === "warning" ? "badge badge--warn" : "badge"}>
          {note.level === "warning" ? "warning" : "info"}
        </span>
        <span className="run-entry__meta t-meta">{entryMeta(note, nowMs)}</span>
        <span className="run-entry__controls">
          {note.state === "new" ? (
            <button
              type="button"
              className="btn btn--sm btn--ghost"
              // A busy button stays focusable, so the focus is not lost.
              aria-disabled={busy || undefined}
              onClick={() => onAcknowledge(note)}
            >
              Acknowledge
            </button>
          ) : (
            <span className="run-entry__state t-meta">acknowledged</span>
          )}
          <CopyNoteButton runId={runId} note={note} onResult={(copied) => setCopyFailed(!copied)} />
        </span>
      </div>
      <p className="run-entry__text">{note.text}</p>
      <RowRefusal text={refusal} testId={`graduation-agent-note-refusal-${note.id}`} />
      <RowRefusal
        text={copyFailed ? "The note could not be copied." : undefined}
        testId={`graduation-agent-note-copy-refusal-${note.id}`}
      />
    </li>
  );
}

/** GRU-FR-HFOJ / GRU-FR-JVPU. */
function FollowUpsList({
  runId,
  followUps,
  nowMs,
  pending,
  refusals,
  onDecide,
  onOpenDraft,
}: {
  runId: string;
  followUps: FollowUp[];
  nowMs: number;
  pending: ReadonlySet<string>;
  refusals: Readonly<Record<string, string>>;
  onDecide: (followUp: FollowUp, decision: FollowUpDecision) => void;
  onOpenDraft: (draftId: string) => void;
}) {
  const proposed = followUps.filter((f) => f.state === "proposed").length;
  return (
    <section className="run-ledger" aria-label="Follow-ups" data-testid="graduation-follow-ups">
      <div className="run-ledger__head">
        <h4 className="t-eyebrow">Follow-ups</h4>
        <span className="run-ledger__meta">
          {count(followUps.length, "follow-up", "follow-ups")}
          {proposed > 0 ? ` · ${proposed} proposed` : ""}
        </span>
      </div>
      <ul className="run-ledger__group">
        {followUps.map((followUp) => (
          <FollowUpRow
            key={followUp.id}
            runId={runId}
            followUp={followUp}
            nowMs={nowMs}
            busy={pending.has(followUpEntryId(followUp.id))}
            refusal={refusals[followUpEntryId(followUp.id)]}
            onDecide={onDecide}
            onOpenDraft={onOpenDraft}
          />
        ))}
      </ul>
    </section>
  );
}

function FollowUpRow({
  runId,
  followUp,
  nowMs,
  busy,
  refusal,
  onDecide,
  onOpenDraft,
}: {
  runId: string;
  followUp: FollowUp;
  nowMs: number;
  busy: boolean;
  refusal: string | undefined;
  onDecide: (followUp: FollowUp, decision: FollowUpDecision) => void;
  onOpenDraft: (draftId: string) => void;
}) {
  // GRU-FR-HFOJ: the description is closed by default.
  const [open, setOpen] = useState(false);
  const draftId = followUp.draftId ?? null;
  return (
    <li
      className="run-entry"
      data-entry-id={followUpEntryId(followUp.id)}
      tabIndex={-1}
      data-testid={`graduation-follow-up-${followUp.id}`}
    >
      <div className="run-entry__line">
        <span className="badge">{followUp.kind === "defect" ? "defect" : "task"}</span>
        <span className="run-entry__title">{followUp.title}</span>
      </div>
      <p className="run-entry__text">{followUp.reason}</p>
      <p className="run-entry__meta t-meta">{entryMeta(followUp, nowMs)}</p>
      {followUp.description && (
        <>
          <button
            type="button"
            className="graduation__paths-head t-eyebrow"
            aria-expanded={open}
            data-testid={`graduation-follow-up-description-toggle-${followUp.id}`}
            onClick={() => setOpen((held) => !held)}
          >
            <span className="graduation__paths-caret" aria-hidden="true">
              {open ? <Icon.Caret size={12} /> : <Icon.CaretRight size={12} />}
            </span>
            Description
          </button>
          {open && (
            <p
              className="run-entry__description"
              data-testid={`graduation-follow-up-description-${followUp.id}`}
            >
              {followUp.description}
            </p>
          )}
        </>
      )}
      <div className="run-entry__actions">
        {followUp.state === "proposed" && (
          <>
            <button
              type="button"
              className="btn btn--sm btn--ghost"
              aria-disabled={busy || undefined}
              onClick={() => onDecide(followUp, "accept")}
            >
              Create draft
            </button>
            <button
              type="button"
              className="btn btn--sm btn--ghost"
              aria-disabled={busy || undefined}
              onClick={() => onDecide(followUp, "dismiss")}
            >
              Dismiss
            </button>
          </>
        )}
        {followUp.state === "accepted" && (
          <>
            <span className="run-entry__state t-meta">draft created</span>
            {draftId && (
              <button
                type="button"
                className="btn btn--sm btn--ghost"
                onClick={() => {
                  logInfo(["frontend"], "follow-up draft opened", { runId, followUpId: followUp.id });
                  onOpenDraft(draftId);
                }}
              >
                Open draft
              </button>
            )}
          </>
        )}
        {followUp.state === "dismissed" && <span className="run-entry__state t-meta">dismissed</span>}
      </div>
      <RowRefusal text={refusal} testId={`graduation-follow-up-refusal-${followUp.id}`} />
    </li>
  );
}
