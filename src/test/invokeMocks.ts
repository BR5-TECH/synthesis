/**
 * Shared parts of the `invoke` mocks that route by command name.
 *
 * Read `.claude/skills/engineer/references/conventions.md` ("Tests that pass on
 * a slow runner") for the rule this file applies.
 */
import type { DiscussionContext } from "../types";

/** The commands that the app sends in the background, which no test is about. */
const BACKGROUND_COMMANDS = new Set([
  "append_log_records",
  // WTS-FR-BIOJ: the read of a linked worktree's health.
  "active_root_state",
  // WSS-FR-RPYH: the read of an open dropdown's notices.
  "list_removed_work_streams",
  // TRM-FR-LAZH: the read of the Terminals list, which an open project sends.
  "list_terminals",
  // UFM-FR-KWDJ: the read that each background refresh starts.
  "watch_run_pull_requests",
]);

/** AGR-FR-KILA: the owner of the memory in the mocks. */
export const MEMORY_OWNER = "11111111-1111-4111-8111-111111111111";

/** MMU-FR-HUZG: each read of the memory asks for its owner first. */
export const defaultAgentAnswer = (identity: string | null = MEMORY_OWNER): Promise<unknown> =>
  Promise.resolve({ agent: { id: "gerald", nickname: "Gerald", identity }, projectModel: null });

/**
 * The answer to a command that the mock does not route.
 *
 * The log flush (`../logging`) sends `append_log_records` from a timer, and on
 * a slow runner it can do so after the test that emitted the record. Every
 * other command rejects rather than throws: a synchronous throw from a timer
 * callback is an uncaught exception that no test owns, and it fails the run
 * when every test passes.
 */
export function otherCommand(cmd: string): Promise<unknown> {
  if (BACKGROUND_COMMANDS.has(cmd)) return Promise.resolve();
  // DLC-FR-MQMI: the read that a discussion surface sends when it mounts.
  if (cmd === "list_delegations") return Promise.resolve([]);
  // MMU-FR-GPZU: and its memory events.
  if (cmd === "list_agent_memory_events") return Promise.resolve([]);
  if (cmd === "load_default_agent") return defaultAgentAnswer();
  return Promise.reject(new Error(`unexpected command ${cmd}`));
}

/**
 * DDS-FR-KXWQ: an answer to `estimate_discussion_context`, the read that the
 * discussion column sends when it mounts. A mock for a test that is not about
 * the context indicator answers with this, so the column logs no failure and
 * starts no log flush that can reach the next test.
 */
export const CONTEXT_ESTIMATE: DiscussionContext = {
  window: 1_000_000,
  estimatedTokens: 0,
  split: { instructions: 0, document: 0, history: 0, currentComment: 0, toolResults: 0 },
  document: null,
  limitTokens: 300_000,
  aboveLimit: false,
};
