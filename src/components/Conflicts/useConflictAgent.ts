/** CFP-FR-FHKX: the name of the default agent, or null where it has no usable model. */
import { useProjectAgents } from "../../state/agentRegistry";
import { defaultAgentNameOf } from "../../state/defaultAgentName";

export function useConflictAgent(): string | null {
  const agents = useProjectAgents();
  const isReady = agents.find((entry) => entry.scope === "builtin")?.availability === "ready";
  return isReady ? defaultAgentNameOf(agents) : null;
}
