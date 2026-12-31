/**
 * The delegation card (`../../../specifications/ui/DLC-delegation-card.md`):
 * one row for each sub-agent or remote agent, with its state as a word, its
 * elapsed time, and a control that cancels it. A row opens to show what was
 * done.
 */
import { useId } from "react";

import { browseForSavePath } from "../../api/content";
import {
  approveRemoteMessage,
  cancelDelegatedTask,
  cancelDelegation,
  refuseRemoteMessage,
  saveRemoteFile,
} from "../../api/delegation";
import { useNow } from "../../hooks/useNow";
import { logWarn } from "../../logging";
import type {
  DelegatedTask,
  Delegation,
  DelegationFailure,
  DelegationTaskState,
  RemoteFile,
} from "../../types";
import { Icon } from "../icons";
import { RemoteApproval, RemoteDetail } from "./RemoteTaskParts";
import { ToolCallList } from "./ToolActivity";

/** DLC-FR-PBHT: the word of each state, so colour never carries it alone. */
const STATE_WORDS: Record<DelegationTaskState, string> = {
  queued: "Queued",
  working: "Working",
  done: "Done",
  failed: "Failed",
  cancelled: "Cancelled",
  interrupted: "Interrupted",
  awaiting_approval: "Waiting for approval",
  input_required: "Needs input",
  refused: "Not sent",
};

/** DLC-FR-WRHX: why a task failed, in words. */
const FAILURE_WORDS: Record<DelegationFailure, string> = {
  timed_out: "The delegated work reached its time limit.",
  agent_unavailable: "The agent was not available.",
  empty_reply: "The sub-agent gave no result.",
  model_failed: "The model call failed.",
};

const CANCEL_FAILED = "The delegated work could not be cancelled. Try again.";
const ANSWER_FAILED = "Your answer could not be recorded. Try again.";

const isOpen = (task: DelegatedTask) => task.state === "queued" || task.state === "working";

/** DLC-FR-VFWA: a remote task that waits has not ended. */
const isNotEnded = (task: DelegatedTask) =>
  isOpen(task) || task.state === "awaiting_approval" || task.state === "input_required";

/** `m:ss`, or `h:mm:ss` from one hour. */
function clock(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = String(total % 60).padStart(2, "0");
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, "0")}:${seconds}`
    : `${minutes}:${seconds}`;
}

/** DLC-FR-NILP: from the start to the end, or to now while the task works. */
function elapsed(task: DelegatedTask, now: number): string {
  if (!task.startedAt) return "";
  const end = task.endedAt
    ? Date.parse(task.endedAt)
    : task.state === "working"
      ? now
      : null;
  return end === null ? "" : clock(end - Date.parse(task.startedAt));
}

function TaskDetail({ task }: { task: DelegatedTask }) {
  const calls = task.toolCalls.map((call, at) => ({ ...call, activationSeq: at }));
  return (
    <>
      {task.failure && (
        <p className="delegation__reason">{FAILURE_WORDS[task.failure]}</p>
      )}
      {calls.length > 0 ? (
        <ToolCallList calls={calls} />
      ) : (
        <p className="delegation__empty">No tool calls.</p>
      )}
      {/* DLC-FR-CWYC: plain text. React escapes it, and nothing here reads it
          as Markdown or HTML. */}
      {task.result && (
        <pre className="delegation__result" data-testid="delegation-result">
          {task.result}
        </pre>
      )}
    </>
  );
}

function TaskRow({
  task,
  now,
  expanded,
  onToggle,
  onCancel,
  onAnswer,
  onSave,
}: {
  task: DelegatedTask;
  now: number;
  expanded: boolean;
  onToggle: () => void;
  onCancel: () => void;
  onAnswer: (send: boolean) => Promise<void>;
  onSave: (file: RemoteFile) => void;
}) {
  const detailId = useId();
  const remote = task.remote;
  const agent = remote ? remote.agentName : `@${task.agent}`;
  return (
    <li className="delegation__task" data-testid="delegation-row" data-state={task.state}>
      <div className="delegation__line">
        <button
          type="button"
          className="tool-disclosure delegation__toggle"
          aria-expanded={expanded}
          aria-controls={detailId}
          onClick={onToggle}
        >
          <Icon.CaretRight
            size={11}
            className="icon tool-disclosure__chevron"
            aria-hidden="true"
          />
          <span className="delegation__agent">{agent}</span>
          {remote && <span className="badge">Remote</span>}
          {remote?.background && <span className="badge">Background</span>}
          <span className="delegation__title" title={task.title}>
            {task.title}
          </span>
        </button>
        <span className="delegation__state" data-testid="delegation-state">
          {STATE_WORDS[task.state]}
        </span>
        <span className="delegation__time" data-testid="delegation-time">
          {elapsed(task, now)}
        </span>
        <span className="delegation__action">
          {isNotEnded(task) && (
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              aria-label={`Cancel the delegated work “${task.title}” of ${agent}`}
              onClick={onCancel}
            >
              Cancel
            </button>
          )}
        </span>
      </div>
      {remote && task.state === "awaiting_approval" && (
        <RemoteApproval remote={remote} onAnswer={onAnswer} />
      )}
      {expanded && (
        <div id={detailId} className="delegation__detail">
          {remote ? (
            <RemoteDetail task={task} remote={remote} onSave={onSave} />
          ) : (
            <TaskDetail task={task} />
          )}
        </div>
      )}
    </li>
  );
}

/** What the author did with one card: the open rows and the last cancel error. */
export interface CardView {
  open: ReadonlySet<string>;
  error: string | null;
}

export const CLOSED_VIEW: CardView = { open: new Set(), error: null };

function toggled(view: CardView, taskId: string): CardView {
  const open = new Set(view.open);
  if (!open.delete(taskId)) open.add(taskId);
  return { ...view, open };
}

/**
 * The view is the caller's, because a card moves in the message list when a
 * later comment arrives, and the move mounts it again.
 */
export function DelegationCard({
  record,
  view,
  onView,
}: {
  record: Delegation;
  view: CardView;
  onView: (change: (view: CardView) => CardView) => void;
}) {
  const working = record.tasks.filter((task) => task.state === "working").length;
  const now = useNow(working > 0);
  const setError = (error: string | null) => onView((held) => ({ ...held, error }));

  // DLC-FR-NIPA: a failed command shows here and changes no row.
  const attempt = async (call: () => Promise<unknown>, message: string, failed: string) => {
    setError(null);
    try {
      await call();
    } catch (reason) {
      logWarn(["frontend"], message, { delegationId: record.id, error: String(reason) });
      setError(failed);
    }
  };
  const cancel = (call: () => Promise<unknown>) =>
    void attempt(call, "delegated work could not be cancelled", CANCEL_FAILED);

  // DLC-FR-CTVA: the author selects the place, then the file is written there.
  const save = (taskId: string, file: RemoteFile) =>
    void attempt(
      async () => {
        const chosen = await browseForSavePath(file.name);
        if (chosen === "cancelled") return;
        await saveRemoteFile(record.id, taskId, file.id, chosen.selected.path);
      },
      "a returned file could not be saved",
      `“${file.name}” could not be saved. Try again.`,
    );

  return (
    <section
      className="delegation"
      data-testid="delegation-card"
      aria-label={`Work delegated by @${record.coordinator}`}
    >
      <header className="delegation__head">
        <span className="delegation__heading">
          Delegated work
          <span className="delegation__count"> · {working} working</span>
        </span>
        {record.tasks.some(isOpen) && (
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            onClick={() => cancel(() => cancelDelegation(record.id))}
          >
            Cancel all
          </button>
        )}
      </header>
      <ul className="delegation__tasks">
        {record.tasks.map((task) => (
          <TaskRow
            key={task.id}
            task={task}
            now={now}
            expanded={view.open.has(task.id)}
            onToggle={() => onView((held) => toggled(held, task.id))}
            onCancel={() => cancel(() => cancelDelegatedTask(record.id, task.id))}
            onAnswer={(send) =>
              attempt(
                () => (send ? approveRemoteMessage : refuseRemoteMessage)(record.id, task.id),
                "a remote message could not be answered",
                ANSWER_FAILED,
              )
            }
            onSave={(file) => save(task.id, file)}
          />
        ))}
      </ul>
      {view.error && (
        <p className="delegation__error" role="alert">
          {view.error}
        </p>
      )}
    </section>
  );
}
