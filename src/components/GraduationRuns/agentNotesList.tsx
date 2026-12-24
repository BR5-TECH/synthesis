/**
 * The list of the agent notes of a run
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-LKDU,
 * GRU-FR-PKUH, GRU-FR-WKJD, GRU-FR-QOTB, GRU-FR-ZLVN, GRU-FR-HZES).
 *
 * The controls of a note are icon buttons, and the name of each one is its
 * tooltip. The commands are `runNotes.tsx`'s.
 */

import { useState } from "react";

import { logInfo } from "../../logging";
import { noteEntryId } from "../../state/graduation/runEntries";
import type { AgentNote } from "../../types";
import { Icon } from "../icons";
import { CopyNoteButton } from "./CopyNoteButton";
import { count, entryMeta, RowRefusal } from "./runEntryParts";

/** GRU-FR-LKDU: the list, with the count of its notes. */
export function AgentNotesList({
  runId,
  notes,
  nowMs,
  pending,
  refusals,
  onAcknowledge,
  onCreateDraft,
  onOpenDraft,
}: {
  runId: string;
  notes: AgentNote[];
  nowMs: number;
  pending: ReadonlySet<string>;
  refusals: Readonly<Record<string, string>>;
  onAcknowledge: (note: AgentNote) => void;
  onCreateDraft: (note: AgentNote) => void;
  onOpenDraft: (draftId: string) => void;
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
            onCreateDraft={onCreateDraft}
            onOpenDraft={onOpenDraft}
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
  onCreateDraft,
  onOpenDraft,
}: {
  runId: string;
  note: AgentNote;
  nowMs: number;
  busy: boolean;
  refusal: string | undefined;
  onAcknowledge: (note: AgentNote) => void;
  onCreateDraft: (note: AgentNote) => void;
  onOpenDraft: (draftId: string) => void;
}) {
  // GRU-FR-HZES: a failed copy stays on the row until a later copy succeeds.
  const [copyFailed, setCopyFailed] = useState(false);
  const draftId = note.draftId ?? null;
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
              className="btn btn--icon-sm btn--ghost"
              title="Acknowledge"
              aria-label="Acknowledge"
              // A busy button stays focusable, so the focus is not lost.
              aria-disabled={busy || undefined}
              onClick={() => onAcknowledge(note)}
            >
              <Icon.Acknowledge size={12} />
            </button>
          ) : (
            <span className="run-entry__state t-meta">{draftId ? "draft created" : "acknowledged"}</span>
          )}
          {/* GRU-FR-WKJD / GRU-FR-QOTB: one button for both acts, so the focus
              stays on it when the draft is made. */}
          <button
            type="button"
            className="btn btn--icon-sm btn--ghost"
            title={draftId ? "Open draft" : "Create follow-up"}
            aria-label={draftId ? "Open draft" : "Create follow-up"}
            aria-disabled={busy || undefined}
            onClick={() => {
              if (!draftId) return onCreateDraft(note);
              logInfo(["frontend"], "agent note draft opened", { runId, noteId: note.id });
              onOpenDraft(draftId);
            }}
          >
            {draftId ? <Icon.Doc size={12} /> : <Icon.FollowUp size={12} />}
          </button>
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
