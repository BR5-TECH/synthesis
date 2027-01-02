/**
 * The words and the marks of delegated work
 * (`../../../specifications/ui/DLC-delegation-card.md`).
 */
import type { DelegatedTask, DelegationTaskState } from "../../types";
import type { TaskMark } from "../Dashboard/line/projectLineModel";
import { decisionTimes } from "../Dashboard/talk/talkModel";

/** DLC-FR-PBHT: the word of each state, so colour never carries it alone. */
export const STATE_WORDS: Record<DelegationTaskState, string> = {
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

/** DLC-FR-SJXE: the mark of each state, as on the project line. */
export const STATE_MARKS: Record<DelegationTaskState, TaskMark["kind"]> = {
  queued: "waits",
  working: "agent",
  done: "merged",
  failed: "failed",
  cancelled: "none",
  interrupted: "none",
  awaiting_approval: "you",
  input_required: "waits",
  refused: "none",
};

/** DLC-FR-AGNI: the words after a count, for one task and for several, in the order of the summary. */
const COUNT_WORDS: readonly (readonly [DelegationTaskState, one: string, several: string])[] = [
  ["awaiting_approval", "needs you", "need you"],
  ["working", "works", "work"],
  ["input_required", "needs input", "need input"],
  ["queued", "is queued", "are queued"],
  ["done", "is done", "are done"],
  ["failed", "failed", "failed"],
  ["cancelled", "was cancelled", "were cancelled"],
  ["interrupted", "was interrupted", "were interrupted"],
  ["refused", "was not sent", "were not sent"],
];

type Task = Pick<DelegatedTask, "state" | "startedAt" | "remote">;

/** DLC-FR-VFWA: a task that waits has not ended. */
export const hasNotEnded = ({ state }: Pick<DelegatedTask, "state">): boolean =>
  state === "queued" || state === "working" || state === "awaiting_approval" || state === "input_required";

export interface Summary {
  lead: string;
  counts: { state: DelegationTaskState; text: string }[];
}

/** DLC-FR-AGNI, DLC-FR-KZRM: the work of one card in one line. */
export function summaryOf(tasks: readonly Task[]): Summary {
  const kind = tasks.every((task) => task.remote) ? "remote agent" : "agent";
  const agents = `${tasks.length} ${kind}${tasks.length === 1 ? "" : "s"}`;
  const worked = !tasks.some(hasNotEnded) && tasks.some((task) => task.startedAt);
  const counts = COUNT_WORDS.flatMap(([state, one, several]) => {
    const count = tasks.filter((task) => task.state === state).length;
    if (count === 0 || (worked && state === "done")) return [];
    return [{ state, text: `${count} ${count === 1 ? one : several}` }];
  });
  return { lead: worked ? `${agents} worked on this` : agents, counts };
}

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

/** DLC-FR-NILP: the state word with the time from the start to the end, or to now while the task works. */
export function stateText(task: Pick<DelegatedTask, "state" | "startedAt" | "endedAt">, now: number): string {
  const word = STATE_WORDS[task.state];
  const end = task.endedAt ? Date.parse(task.endedAt) : task.state === "working" ? now : null;
  if (!task.startedAt || end === null) return word;
  const join = task.state === "working" ? " " : task.state === "done" ? " in " : " after ";
  return word + join + clock(end - Date.parse(task.startedAt));
}

/** DLC-FR-OVHD: the time of the whole work, or the clock times when it ended. */
export function workTime(
  record: { createdAt: string; tasks: readonly Pick<DelegatedTask, "state" | "endedAt">[] },
  now: number,
): string {
  if (record.tasks.some(hasNotEnded)) return clock(now - Date.parse(record.createdAt));
  const ends = record.tasks.flatMap((task) => (task.endedAt ? [task.endedAt] : []));
  const last = ends.reduce((a, b) => (Date.parse(b) > Date.parse(a) ? b : a), record.createdAt);
  const timeOf = decisionTimes([{ at: record.createdAt }, { at: last }], new Date(now), null);
  const [from, to] = [timeOf(record.createdAt), timeOf(last)];
  return from === to ? from : `${from} – ${to}`;
}
