/** AGT-FR-CEYS, AGT-FR-TZGQ: the mark of a remote agent beside its name. */
import type { Participant } from "../types";

/** RAC-FR-JQZC: the id of a remote agent starts with `remote:`. */
export const isRemoteAgentId = (agentId: string): boolean => agentId.startsWith("remote:");

/** `of` is a participant, or a turn: each agent has an `agentId`. */
export function RemoteMark({ of }: { of: Participant | { agentId: string } }) {
  if (!("agentId" in of) || !isRemoteAgentId(of.agentId)) return null;
  return <span className="remote-mark">Remote</span>;
}
