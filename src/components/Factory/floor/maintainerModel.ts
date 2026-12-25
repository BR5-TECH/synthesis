/** The words of the actions of the Maintainer (FFL-FR-AQAJ, FRT-FR-IONJ). Pure. */
import type { MaintainerAction } from "../../../types/maintainer";

const KINDS: readonly [MaintainerAction["kind"], string, string][] = [
  ["message", "message", "messages"],
  ["restart", "restart", "restarts"],
  ["hold", "hold", "holds"],
  ["pause", "pause", "pauses"],
];

/** FFL-FR-AQAJ: the count of each kind, for example `1 message, 2 holds`. */
export function actionsLine(actions: readonly MaintainerAction[]): string {
  return KINDS.flatMap(([kind, one, many]) => {
    const n = actions.filter((a) => a.kind === kind).length;
    return n === 0 ? [] : [`${n} ${n === 1 ? one : many}`];
  }).join(", ");
}

/** FRT-FR-IONJ: the short word of an action, with who asked for it where that is an external agent. */
export function actionWord(action: MaintainerAction): string {
  const word = action.outcome === "stopped_only" ? "stopped, not started again" : action.kind;
  return action.cause === "external" ? `${word}, by an external agent` : word;
}

/** FFL-FR-AQAJ: what the action did, in words. */
export function actionText(action: MaintainerAction, label: (itemId: string) => string): string {
  const text = whatItDid(action, label);
  return action.cause === "external" ? `${text}, by an external agent` : text;
}

function whatItDid(action: MaintainerAction, label: (itemId: string) => string): string {
  const item = action.itemId ? label(action.itemId) : "a run";
  switch (action.kind) {
    case "message":
      return `Message to the run of ${item}`;
    case "restart":
      return action.outcome === "stopped_only" ? `Stopped the turn of ${item}, which did not start again` : `Restarted the turn of ${item}`;
    case "hold":
      return `Held ${item} until ${action.until.map(label).join(", ")} merges`;
    case "pause":
      return "Paused new runs";
  }
}
