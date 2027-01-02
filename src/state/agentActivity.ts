/**
 * What a pending contribution says an agent is doing at this moment
 * (`CMT-comments.md` CTA-FR-FBJR, CTA-FR-IWOJ).
 *
 * One short line of fixed wording that says *what* is being done rather than
 * how far through it is. The wording belongs to this surface and never to the
 * tool (per `../../specifications/tools/TLC-tool-conventions.md` TLC-FR-27): no
 * tool declares a status, carries one in its definition, or returns one, so a
 * tool added to the loop leaves no surface blank and a status can never be
 * composed from an argument the model wrote or a value a tool returned —
 * neither of which reaches this process at all (CVL-FR-26).
 *
 * Pure and separate from the components so every rule is testable without a
 * backend and without a render: what an agent is doing is a fact about the turn
 * record a surface already holds, and costs no call of its own.
 */

import type { ActiveToolCall, AgentTurn } from "../types";

/**
 * CTA-FR-IHOB: a turn waiting on a model response, which is where a turn begins,
 * where it returns between tool calls, and where it stays through every
 * automatic retry and every wait between them (CTA-FR-AZEU).
 */
export const THINKING = "Thinking…";

/**
 * CTA-FR-VSIM / TLC-FR-27: a call whose tool this vocabulary does not name,
 * and that is not an MCP tool (CTA-FR-NIHS).
 *
 * Never empty and never the tool's own name: a tool this surface has not been
 * taught still reads as work in progress, and an author is never shown an
 * identifier out of the model's mouth.
 */
export const WORKING = "Working…";

/**
 * CTA-FR-NIHS / MCT-FR-TZMA: a call of a tool that an MCP server of the project
 * offers. Its tool name starts with {@link MCP_TOOL_PREFIX}.
 */
export const USING_MCP_TOOL = "Using an MCP tool…";

/** MCT-FR-TZMA: the prefix of the tool name of every MCP tool. */
export const MCP_TOOL_PREFIX = "mcp__";

/** CTA-FR-HPXE: a turn bound to a speech that is still open. */
export const WAITING_FOR_SPEECH = "Waiting for you to finish speaking…";

/** CTA-FR-HEYB: the statuses that a current name and its legacy name share. */
const SEARCHING_TASKS = "Searching tasks…";
const READING_A_TASK = "Reading a task…";
const PREPARING_TASK_EDITS = "Preparing task edits…";
const DECIDING_TASK_EDITS = "Deciding task edits…";

/**
 * CTA-FR-HEYB: the whole of the vocabulary a conversation needs — the tools a
 * conversation turn is lent (CVL-FR-08, CVL-FR-30) and no others.
 *
 * A tool no conversation turn carries has no status here, the graduation loop's
 * own tools among them; one of those would read {@link WORKING}, which is the
 * point of having a fallback at all.
 */
export const TOOL_ACTIVITY_STATUS: Readonly<Record<string, string>> = {
  search_specifications: "Searching related specifications…",
  read_file: "Reading a project file…",
  search_tasks: SEARCHING_TASKS,
  read_task: READING_A_TASK,
  search_notes: "Searching notes…",
  search_documents: "Searching documents…",
  search_tickets: "Searching tickets…",
  get_document: "Reading a document…",
  view_image: "Looking at an image…",
  search_skills: "Searching available skills…",
  list_skills: "Listing available skills…",
  load_skill: "Loading skill instructions…",
  ask_user_comment: "Asking a clarifying question…",
  ask_advisors: "Asking the advisors…",
  delegate_tasks: "Waiting for the agents…",
  ask_discussion_questions: "Preparing questions for you…",
  propose_task_edits: PREPARING_TASK_EDITS,
  propose_prompt_changes: "Preparing prompt changes…",
  propose_diagram_changes: "Preparing diagram changes…",
  decide_task_edits: DECIDING_TASK_EDITS,
  decide_prompt_changes: "Deciding prompt changes…",
  "openrouter:web_search": "Searching the web…",
  web_search: "Searching the web…",
  "openrouter:web_fetch": "Fetching from the web…",
  // PVC-FR-JBPC: a call with a legacy name reads the status of its current name.
  search_drafts: SEARCHING_TASKS,
  read_draft: READING_A_TASK,
  propose_draft_changes: PREPARING_TASK_EDITS,
  decide_draft_changes: DECIDING_TASK_EDITS,
  search_changes: SEARCHING_TASKS,
  read_change: READING_A_TASK,
};

/**
 * CTA-FR-HEYB: the fixed wording one active call reads.
 *
 * Exported for the surfaces that hold a call rather than a turn; every caller
 * reaches the same table, so the same call reads the same line wherever it is
 * rendered (CVP-FR-32).
 */
export function toolActivityStatus(tool: string): string {
  const named = TOOL_ACTIVITY_STATUS[tool];
  if (named) return named;
  // CTA-FR-NIHS: every tool of an MCP server reads one fixed line. The server
  // and the tool show in the tool list alone, never in the status (CTA-FR-VRJU).
  if (tool.startsWith(MCP_TOOL_PREFIX)) return USING_MCP_TOOL;
  return WORKING;
}

/**
 * CTA-FR-IWOJ: the status a pending contribution reads — that of the **most
 * recently activated** call still active, and {@link THINKING} where none is.
 *
 * Which one that is comes from the **activation order the turn itself carries**
 * (AGC-FR-33) and never from the order events reached this process, so calls
 * activated by one model response are ordered among themselves and two events
 * arriving out of order settle on the same status either way.
 *
 * Every transition lands on exactly one non-empty status: a call that
 * completes, fails, or is cancelled hands the line to the most recently
 * activated call still active *at once* — the status is never cleared, never
 * blanked, and never held at the finished call while another call is running —
 * and a turn with nothing active is back to waiting on a model response.
 */
export function activityStatus(
  turn: Pick<AgentTurn, "activeToolCalls" | "speechId">,
): string {
  const latest = latestActiveCall(turn.activeToolCalls);
  // CTA-FR-HPXE: a Meta turn whose advisors tool waits for the end of the speech.
  if (latest?.tool === "ask_advisors" && turn.speechId) return WAITING_FOR_SPEECH;
  // CTA-FR-QXXR: a call that an advisor requested names the advisor.
  if (latest) {
    const status = toolActivityStatus(latest.tool);
    return latest.advisor ? `@${latest.advisor}: ${status}` : status;
  }
  // CTA-FR-HPXE, CVP-FR-RNYK: the agent waits for the author to stop speaking.
  return turn.speechId ? WAITING_FOR_SPEECH : THINKING;
}

/**
 * AGC-FR-33 / CTA-FR-KWOF: the call with the highest activation sequence, or
 * `undefined` where none is active.
 *
 * The maximum rather than the last entry: the list arrives in activation order
 * today, and reading the sequence is what makes that a fact of the record
 * rather than a hope about the payload.
 */
function latestActiveCall(
  calls: readonly ActiveToolCall[] | undefined,
): ActiveToolCall | undefined {
  let latest: ActiveToolCall | undefined;
  for (const call of calls ?? []) {
    if (!latest || call.activationSeq > latest.activationSeq) latest = call;
  }
  return latest;
}
