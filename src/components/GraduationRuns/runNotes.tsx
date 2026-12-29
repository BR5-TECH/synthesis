/**
 * The agent notes and the follow-ups of one run
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-LKDU,
 * GRU-FR-PKUH, GRU-FR-WKJD, GRU-FR-HFOJ, GRU-FR-JVPU, GRU-FR-NXBE,
 * GRU-FR-VNOS).
 *
 * Two lists of the run region, read from the run record
 * (`../../../specifications/core/RNF-run-notes-and-follow-ups.md`). A note
 * offers **Acknowledge**, **Create follow-up** and a copy control
 * (`agentNotesList.tsx`). A follow-up offers **Create task** and **Dismiss**,
 * and an accepted one offers **Open task**. The text of each entry is text of
 * an agent, so it renders as escaped text. A refusal renders on its row, and
 * the row keeps its state.
 */

import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { errorLogCode } from "../../errorLogCode";
import { logInfo, logWarn } from "../../logging";
import { openTaskTab } from "../../state/decompositionRoutes";
import { graduationErrorMessage, splitTyped } from "../../state/graduation/messages";
import { loadFactoryPlan } from "../../state/factoryPlan";
import { originIsKnown, originOf, waitsForOrigin } from "../../state/graduation/followUpOrigin";
import { itemName } from "../Factory/tabs/tabModel";
import { useFactoryLoad } from "../Factory/useFactoryLoad";
import { followUpEntryId, noteEntryId } from "../../state/graduation/runEntries";
import { showToast } from "../../state/toasts";
import type { AgentNote, FollowUp, FollowUpDecision, GraduationRun } from "../../types";
import { Icon } from "../icons";
import { AgentNotesList } from "./agentNotesList";
import { count, entryMeta, RowRefusal } from "./runEntryParts";

/** The raw text of a refusal: a bare string, or the message of an error. */
function rawOf(reason: unknown): string {
  if (typeof reason === "string") return reason;
  if (reason instanceof Error) return reason.message;
  return String(reason);
}

/** GRU-FR-VNOS: a refusal of a command of a note or a follow-up, in words. */
export function notesRefusal(reason: unknown): string {
  const raw = rawOf(reason);
  switch (splitTyped(raw)[0]) {
    case "unknown_note":
      return "The run does not hold this note now.";
    case "note_has_task":
      return "This note has a task already.";
    case "unknown_follow_up":
      return "The run does not hold this follow-up now.";
    case "no_feature":
      return "This run belongs to no feature, so its follow-up has no place in the plan.";
    case "follow_up_decided":
      return "This follow-up has a decision already.";
    case "follow_up_changed":
      return "The text of the follow-up changed while you read it. Read it again.";
    case "run_not_found":
      return "The run was not found.";
    default:
      // RNF-FR-ALUP: a typed error of the task storage.
      return graduationErrorMessage(raw);
  }
}

/**
 * The entries as the region shows them. The answer of an accepted command is
 * shown at once, also before the run is read again. An entry only moves
 * forward, so an answer replaces the entry of the run only while `behind` says
 * that the run does not hold the change yet.
 */
function withAnswers<T extends { id: string }>(
  entries: readonly T[],
  answers: Readonly<Record<string, T>>,
  behind: (entry: T, answer: T) => boolean,
): T[] {
  return entries.map((entry) => {
    const answer = answers[entry.id];
    return answer && behind(entry, answer) ? answer : entry;
  });
}

/** GRU-FR-QOTB: an acknowledged note still moves forward when it gets a task. */
const noteBehind = (entry: AgentNote, answer: AgentNote) =>
  entry.state === "new" || (!entry.draftId && Boolean(answer.draftId));

const followUpBehind = (entry: FollowUp) => entry.state === "proposed";

export interface RunNotesProps {
  run: GraduationRun;
  /** The backend accepted a command, so the run is read again. */
  onChanged: () => void;
  /** GRU-FR-JVPU: opens a task. The shell route opens it where a host gives none. */
  onOpenTask?: (taskId: string) => void;
  /** The time the ages count from. */
  nowMs?: number;
}

export function RunNotes({ run, onChanged, onOpenTask, nowMs = Date.now() }: RunNotesProps) {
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
  const notes = withAnswers(run.agentNotes ?? [], noteAnswers, noteBehind);
  const followUps = withAnswers(run.followUps ?? [], followUpAnswers, followUpBehind);
  if (notes.length === 0 && followUps.length === 0) return null;

  const openTask = (taskId: string) => (onOpenTask ? onOpenTask(taskId) : openTaskTab(taskId));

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
        code: errorLogCode(reason),
      });
    });
  };

  // GRU-FR-WKJD: the task of a note opens as soon as it is made.
  const createTask = (note: AgentNote) => {
    logInfo(["frontend"], "agent note task asked", { runId: run.id, noteId: note.id });
    perform(
      noteEntryId(note.id),
      () => api.createNoteTask(run.id, note.id),
      (answered) => {
        const held = answered.agentNotes?.find((n) => n.id === note.id);
        if (held) setNoteAnswers((all) => ({ ...all, [note.id]: held }));
        const feature = held?.changeRequestFeatureId ?? null;
        logInfo(["frontend"], "agent note task created", {
          runId: run.id,
          noteId: note.id,
          inFeature: Boolean(feature),
        });
        if (feature) announceFeatureTask(run.id, note.id, feature);
        if (held?.draftId) openTask(held.draftId);
      },
    ).catch((reason) => {
      logWarn(["frontend"], "agent note task refused", {
        runId: run.id,
        noteId: note.id,
        code: errorLogCode(reason),
      });
    });
  };

  const decide = (followUp: FollowUp, decision: FollowUpDecision) => {
    const key = followUpEntryId(followUp.id);
    logInfo(["frontend"], "follow-up decision asked", { runId: run.id, followUpId: followUp.id, decision });
    perform(
      key,
      () => api.decideFollowUp(run.id, followUp.id, decision, undefined, followUp.revision ?? 0),
      (answered) => {
        const held = answered.followUps?.find((f) => f.id === followUp.id);
        if (held) setFollowUpAnswers((all) => ({ ...all, [followUp.id]: held }));
        logInfo(["frontend"], "follow-up decided", {
          runId: run.id,
          followUpId: followUp.id,
          decision,
          inFeature: Boolean(held?.changeRequestFeatureId),
        });
        // GRU-FR-VNOS: an accepted follow-up names its task in an Info toast.
        if (decision === "accept") announceTask(held ?? followUp, openTask);
      },
    ).catch((reason) => {
      logWarn(["frontend"], "follow-up decision refused", {
        runId: run.id,
        followUpId: followUp.id,
        decision,
        code: errorLogCode(reason),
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
          onCreateTask={createTask}
          onOpenTask={openTask}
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
          onOpenTask={openTask}
        />
      )}
    </>
  );
}

/** GRU-FR-VNOS: the Info toast of an accepted follow-up. */
function announceTask(followUp: FollowUp, openTask: (taskId: string) => void): void {
  const feature = followUp.changeRequestFeatureId ?? null;
  const taskId = followUp.draftId ?? null;
  showToast(
    {
      key: `follow-up-accepted:${followUp.id}:${taskId ?? ""}`,
      level: "Info",
      title: "Task created",
      body: feature
        ? `The task "${followUp.title}" is created in the feature ${feature}.`
        : `The task "${followUp.title}" is created.`,
      address: null,
      link: taskId ? { label: "Open task", onActivate: () => openTask(taskId) } : null,
    },
    { priority: true },
  );
}

/** GRU-FR-NXBE: the task of a note is open, so the toast names the feature alone. */
function announceFeatureTask(runId: string, noteId: string, feature: string): void {
  showToast(
    {
      key: `note-task:${runId}:${noteId}`,
      level: "Info",
      title: "Task created",
      body: `The task of the note now belongs to the feature ${feature}.`,
      address: null,
      link: null,
    },
    { priority: true },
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
  onOpenTask,
}: {
  runId: string;
  followUps: FollowUp[];
  nowMs: number;
  pending: ReadonlySet<string>;
  refusals: Readonly<Record<string, string>>;
  onDecide: (followUp: FollowUp, decision: FollowUpDecision) => void;
  onOpenTask: (taskId: string) => void;
}) {
  const proposed = followUps.filter((f) => f.state === "proposed").length;
  // GRU-FR-JVPU: a run of a Factory item under a feature has a place for the task in the plan.
  const enabled = proposed > 0;
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled, events: ["factory"] });
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled, events: ["factory"] });
  const origin = originOf(runId, state.data, plan.data);
  const known = originIsKnown(runId, state.data, plan.data);
  const waits = waitsForOrigin(origin);
  const starts = origin === null ? null : waits ? `Starts after ${itemName(plan.data, state.data, waits.itemId)} merges.` : "Starts at once.";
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
            known={known}
            starts={starts}
            onDecide={onDecide}
            onOpenTask={onOpenTask}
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
  known,
  starts,
  onDecide,
  onOpenTask,
}: {
  runId: string;
  followUp: FollowUp;
  nowMs: number;
  busy: boolean;
  refusal: string | undefined;
  /** The feature of the run is read, so the acts are certain. */
  known: boolean;
  /** When its run starts, or null where the run belongs to no feature. */
  starts: string | null;
  onDecide: (followUp: FollowUp, decision: FollowUpDecision) => void;
  onOpenTask: (taskId: string) => void;
}) {
  // GRU-FR-HFOJ: the description is closed by default.
  const [open, setOpen] = useState(false);
  const taskId = followUp.draftId ?? null;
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
      {followUp.state === "proposed" && starts && <p className="run-entry__meta t-meta">{starts}</p>}
      <div className="run-entry__actions">
        {followUp.state === "proposed" && (
          <>
            {!known ? null : starts === null ? (
              <button type="button" className="btn btn--sm btn--ghost" aria-disabled={busy || undefined} onClick={() => onDecide(followUp, "accept")}>
                Create task
              </button>
            ) : (
              <>
                <button type="button" className="btn btn--sm btn--default" aria-disabled={busy || undefined} onClick={() => onDecide(followUp, "go")}>
                  Go
                </button>
                <button type="button" className="btn btn--sm btn--ghost" aria-disabled={busy || undefined} onClick={() => onDecide(followUp, "plan")}>
                  Add to the plan only
                </button>
              </>
            )}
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
            <span className="run-entry__state t-meta">task created</span>
            {taskId && (
              <button
                type="button"
                className="btn btn--sm btn--ghost"
                onClick={() => {
                  logInfo(["frontend"], "follow-up task opened", { runId, followUpId: followUp.id });
                  onOpenTask(taskId);
                }}
              >
                Open task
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
