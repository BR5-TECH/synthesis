/**
 * The delegation card (`../../../specifications/ui/DLC-delegation-card.md`):
 * one quiet line for the delegated work, which opens to the list of the tasks.
 * A row opens to show what was done.
 */
import { useId, useRef } from "react";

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
import type { DelegatedTask, Delegation, DelegationFailure, RemoteFile } from "../../types";
import { Mark } from "../Dashboard/line/lineStops";
import { Icon } from "../icons";
import { hasNotEnded, STATE_MARKS, stateText, summaryOf, workTime } from "./delegationWords";
import { AskedQuestion, RemoteApproval, RemoteDetail, ReturnedFiles } from "./RemoteTaskParts";
import { ToolCallList } from "./ToolActivity";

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
const needsAuthor = (task: DelegatedTask) => task.state === "awaiting_approval";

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
  const toggle = useRef<HTMLButtonElement>(null);
  const remote = task.remote;
  const agent = remote ? remote.agentName : `@${task.agent}`;
  return (
    <li className="delegation__task" data-testid="delegation-row" data-state={task.state}>
      <Mark kind={STATE_MARKS[task.state]} />
      <div className="delegation__body">
        <button
          ref={toggle}
          type="button"
          className="delegation__toggle"
          aria-expanded={expanded}
          aria-controls={expanded ? detailId : undefined}
          onClick={onToggle}
        >
          <span className="delegation__agent">{agent}</span>{" "}
          {remote && <span className="remote-mark">Remote</span>}{" "}
          {remote?.background && <span className="remote-mark">Background</span>}{" "}
          <span className="delegation__title">{task.title}</span>
        </button>{" "}
        <span className="delegation__state" data-testid="delegation-state">
          {stateText(task, now)}
        </span>
        {remote && task.state === "input_required" && <AskedQuestion remote={remote} />}
        {hasNotEnded(task) && (
          <button
            type="button"
            className="btn btn--ghost btn--sm delegation__cancel"
            aria-label={`Cancel the delegated work “${task.title}” of ${agent}`}
            onClick={() => {
              // The control goes away with the answer, and the row stays.
              toggle.current?.focus();
              onCancel();
            }}
          >
            Cancel
          </button>
        )}
        {remote && needsAuthor(task) && (
          <RemoteApproval
            remote={remote}
            onAnswer={(send) => {
              toggle.current?.focus();
              return onAnswer(send);
            }}
          />
        )}
        {remote && <ReturnedFiles remote={remote} onSave={onSave} />}
        {expanded && (
          <div
            id={detailId}
            className="delegation__detail"
            role="group"
            aria-label={`Details of “${task.title}”`}
            // WebKit gives a box that scrolls no focus of its own.
            tabIndex={0}
          >
            {remote ? <RemoteDetail task={task} remote={remote} /> : <TaskDetail task={task} />}
          </div>
        )}
      </div>
    </li>
  );
}

/** What the author did with one card: the list, the open rows and the last error. */
export interface CardView {
  /** DLC-FR-BYLN: null until the author opens or closes the list. */
  list: boolean | null;
  open: ReadonlySet<string>;
  error: string | null;
}

export const CLOSED_VIEW: CardView = { list: null, open: new Set(), error: null };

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
  const listId = useId();
  const summaryButton = useRef<HTMLButtonElement>(null);
  const now = useNow(record.tasks.some(hasNotEnded));
  const summary = summaryOf(record.tasks);
  const listOpen = view.list ?? record.tasks.some(needsAuthor);
  // DLC-FR-HJNM: a message that waits shows also while the list is closed.
  const shown = listOpen ? record.tasks : record.tasks.filter(needsAuthor);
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
      <div className="delegation__line">
        <button
          ref={summaryButton}
          type="button"
          className="tool-disclosure delegation__summary"
          data-testid="delegation-summary"
          aria-expanded={listOpen}
          aria-controls={shown.length > 0 ? listId : undefined}
          onClick={() => onView((held) => ({ ...held, list: !listOpen }))}
        >
          <Icon.CaretRight
            size={11}
            className="icon tool-disclosure__chevron"
            aria-hidden="true"
          />
          <span className="delegation__marks">
            {record.tasks.map((task) => (
              <Mark key={task.id} kind={STATE_MARKS[task.state]} />
            ))}
          </span>
          <span>
            {summary.lead}
            {summary.counts.map(({ state, text }) => (
              <span key={state}>
                , <span data-count={state}>{text}</span>
              </span>
            ))}
          </span>
        </button>
        {listOpen && record.tasks.some(isOpen) && (
          <button
            type="button"
            className="btn btn--ghost btn--sm delegation__cancel"
            onClick={() => {
              summaryButton.current?.focus();
              cancel(() => cancelDelegation(record.id));
            }}
          >
            Cancel all
          </button>
        )}
        <span className="delegation__time" data-testid="delegation-time">
          {workTime(record, now)}
        </span>
      </div>
      {shown.length > 0 && (
        <ul id={listId} className="delegation__tasks">
          {shown.map((task) => (
            <TaskRow
              key={task.id}
              task={task}
              now={now}
              expanded={view.open.has(task.id)}
              onToggle={() => onView((held) => toggled(held, task.id))}
              onCancel={() => cancel(() => cancelDelegatedTask(record.id, task.id))}
              onAnswer={(send) => {
                // DLC-FR-BYLN: the answer does not close the list.
                onView((held) => ({ ...held, list: listOpen }));
                return attempt(
                  () => (send ? approveRemoteMessage : refuseRemoteMessage)(record.id, task.id),
                  "a remote message could not be answered",
                  ANSWER_FAILED,
                );
              }}
              onSave={(file) => save(task.id, file)}
            />
          ))}
        </ul>
      )}
      {view.error && (
        <p className="delegation__error" role="alert">
          {view.error}
        </p>
      )}
    </section>
  );
}
