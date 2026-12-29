/**
 * DPR-FR-WVMJ, DPR-FR-ZGNI: a message of the author in the discussion that holds
 * a proposal. It answers whether the message went.
 */
import { useCallback } from "react";

import { postReply } from "../../../hooks/useConversationSession";
import { logWarn } from "../../../logging";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { showFactoryRefusal } from "../../../state/factoryToasts";
import type { ProjectAgent } from "../../../types";

export function useSayIn(agent: string, agents: readonly ProjectAgent[]) {
  return useCallback(
    async (discussionId: string, text: string): Promise<boolean> => {
      try {
        // The surface starts the turn of an agent that a message names.
        await postReply({}, discussionId, `@${agent} ${text}`, [], [], agents);
        return true;
      } catch (e) {
        logWarn(["frontend"], "a message about a proposal was not sent", { code: factoryErrorCode(e) });
        showFactoryRefusal("Message not sent", e);
        return false;
      }
    },
    [agent, agents],
  );
}
