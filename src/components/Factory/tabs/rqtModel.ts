/** The pure parts of the request tab (`RQT-request-tab.md`): each word that it shows. */
import type { FactoryItem, IntakeRequest, RequestWork } from "../../../types";
import { statusWord } from "../queueModel";

/** RQT-FR-ZUXA: the state in words. `agent` is the nickname of the agent that answers. */
export function stateWords(request: Pick<IntakeRequest, "state" | "failure">, agent: string): string {
  switch (request.state) {
    case "in_work":
      return `${agent} works on it`;
    case "failed":
      return `Not finished: ${failureWords(request.failure, agent)}`;
    case "needs_answers":
      return "Has questions";
    case "waits_for_go":
      return "Waits for your Go";
    case "planned":
      return "Planned";
    case "done":
      return "Done";
    case "declined":
      return "Declined";
    case "answered":
      return "Answered";
  }
}

/** The tone of the state chip. Only what needs the author has a strong one. */
export function stateTone(state: IntakeRequest["state"]): "accent" | "danger" | "ok" | null {
  if (state === "needs_answers" || state === "waits_for_go") return "accent";
  if (state === "failed") return "danger";
  return state === "done" ? "ok" : null;
}

function failureWords(code: string | null, agent: string): string {
  switch (code) {
    case "slot_agent_unavailable":
      return "no agent is available to answer. Choose one in the Factory settings.";
    case "cancelled":
      return "you stopped the answer.";
    case "turn_lost":
      return "Synthesis closed two times during the answer.";
    default:
      return `${agent} could not answer. The discussion says why.`;
  }
}

/** RQT-FR-LJWZ: the status of a piece of work, in the words of the work queue where it has an item. */
export function workWords(work: RequestWork, item: FactoryItem | null, labelOf: (id: string) => string): string {
  if (work.status === "no_task") return "no task yet";
  return item ? statusWord(item, labelOf) : work.status.replace(/_/g, " ");
}

export const WORK_KIND: Readonly<Record<RequestWork["kind"], string>> = {
  feature: "Feature",
  task: "Task",
  defect: "Defect",
  change: "Change request",
};

/** RQT-FR-LJWZ: `pull request 12, merged`, from its address. */
export function pullRequestWords(pullRequest: NonNullable<RequestWork["pullRequest"]>): string {
  const number = /\/pull\/(\d+)/.exec(pullRequest.url)?.[1];
  return `pull request${number ? ` ${number}` : ""}, ${pullRequest.state}`;
}

/** RQT-FR-KUGF: a link with an address opens. Any other one, such as a path, is text. */
export const isAddress = (link: string): boolean => /^https?:\/\/\S+$/i.test(link);
