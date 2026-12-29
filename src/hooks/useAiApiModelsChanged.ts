/**
 * Follows the backend's `"ai api models changed"` event
 * (`AAP-ai-api-integrations.md` AAP-FR-JOQC): the refresh at application start
 * changed a stored model list or selection. A surface that shows models reads
 * them again.
 */
import { useEffect } from "react";
import { onAiApiModelsChanged } from "../events";
import { logWarn } from "../logging";

/** `onChange` must keep its identity between renders. */
export function useAiApiModelsChanged(onChange: () => void): void {
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    onAiApiModelsChanged(onChange)
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch((e) => {
        logWarn(["frontend"], "could not follow AI API model changes", {
          reason: e instanceof Error ? e.message : String(e),
        });
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [onChange]);
}
