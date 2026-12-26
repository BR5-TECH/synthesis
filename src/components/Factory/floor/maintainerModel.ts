/** The words of the small actions on the runs (FRT-FR-IONJ). Pure. */
import type { MaintainerAction } from "../../../types/maintainer";

/** FRT-FR-IONJ: the short word of an action, with who asked for it where that is an external agent. */
export function actionWord(action: MaintainerAction): string {
  const word = action.outcome === "stopped_only" ? "stopped, not started again" : action.kind;
  return action.cause === "external" ? `${word}, by an external agent` : word;
}
