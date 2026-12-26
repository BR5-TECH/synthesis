/** DSH-FR-JWNA, DCC-FR-PVGX: **Not needed any more** closes a topic with no decision. */
import { useCallback } from "react";

import * as api from "../../../api";
import { logInfo } from "../../../logging";
import { showFactoryRefusal } from "../../../state/factoryToasts";
import type { Topic } from "../../../types/conversation";

export function useDropTopic(onDropped: () => void): (topic: Topic) => void {
  return useCallback(
    (topic) =>
      void api.dropConversationTopic(topic.id).then(
        () => {
          logInfo(["frontend"], "a topic was dropped", {});
          onDropped();
        },
        (e: unknown) => showFactoryRefusal("The topic stays open", e),
      ),
    [onDropped],
  );
}
