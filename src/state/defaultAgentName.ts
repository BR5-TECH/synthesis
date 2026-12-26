/**
 * The nickname of the default agent, for a surface that names it
 * (`SCH-search.md` SCH-FR-WAPP, `RSG-run-steering.md` RSG-FR-FWUN).
 *
 * It comes from the roster that the chrome control publishes
 * (`./agentRegistry`), so a surface makes no call of its own for it.
 */
import type { ProjectAgent } from "../types";
import { readProjectAgents, useProjectAgents } from "./agentRegistry";

/** The name of the default agent until the roster is read. */
export const DEFAULT_AGENT_NAME = "Gerald";

/** The nickname of the default agent in a roster. */
export function defaultAgentNameOf(agents: readonly ProjectAgent[]): string {
  const nickname = agents.find((entry) => entry.scope === "builtin")?.agent.nickname.trim();
  return nickname ? nickname : DEFAULT_AGENT_NAME;
}

/** The nickname as the published roster has it now, for code outside React. */
export function readDefaultAgentName(): string {
  return defaultAgentNameOf(readProjectAgents());
}

export function useDefaultAgentName(): string {
  return defaultAgentNameOf(useProjectAgents());
}
