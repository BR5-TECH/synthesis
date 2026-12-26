/**
 * The sentences about a cloud host
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-IXJM,
 * RNU-FR-RCLK, RNU-FR-JOLB, RNU-FR-EVGR).
 */
import type { CloudHost, CloudHostState, CloudHostWork } from "../../types";
import { hourText, monthPrice } from "./needModel";

const STATE_TEXT: Record<CloudHostState, string> = {
  creating: "Being created",
  incomplete: "Its creation did not end",
  running: "On",
  starting: "Starts",
  stopping: "Stops",
  stopped: "Stopped",
  resizing: "Changes its size",
  deleting: "Being deleted",
  gone: "Does not exist any more",
  unknown: "Its state is not known",
};

/** A time that passed, such as `2 hours ago`. */
function agoText(atMs: number, nowMs: number): string {
  const minutes = Math.floor((nowMs - atMs) / 60_000);
  const [count, unit] =
    minutes < 60
      ? [minutes, "minute"]
      : minutes < 48 * 60
        ? [Math.floor(minutes / 60), "hour"]
        : [Math.floor(minutes / 1440), "day"];
  return count < 1 ? "just now" : `${count} ${unit}${count === 1 ? "" : "s"} ago`;
}

export const stateText = ({ state, stoppedAt }: CloudHost, nowMs: number): string =>
  state === "stopped" && stoppedAt ? `Stopped ${agoText(stoppedAt, nowMs)}` : STATE_TEXT[state];

export const isBusyState = (state: CloudHostState): boolean =>
  ["creating", "starting", "stopping", "resizing", "deleting"].includes(state);

/** What the VM costs in its state of now. */
export const priceNow = ({ state, offer }: CloudHost): string =>
  state === "stopped" && offer.stoppedMonthly !== undefined
    ? monthPrice(offer.stoppedMonthly, offer.currency)
    : state === "gone"
      ? "Nothing"
      : hourText(offer);

/** RNU-FR-IXJM: when it stops. */
export const idleText = ({ idleStop, offer }: CloudHost): string =>
  offer.stopsWhenIdle && idleStop ? "Stops after 30 minutes" : "Stays on";

const count = (number: number, one: string) => `${number} ${one}${number === 1 ? "" : "s"}`;

/** CLH-FR-CDLH: what is only on the VM. */
export function lostText({
  commits,
  uncommitted,
  records,
  stashes,
}: CloudHostWork["projects"][number]): string {
  return [
    commits > 0 && `${count(commits, "commit")} that ${commits === 1 ? "is" : "are"} not pushed`,
    uncommitted > 0 && `${count(uncommitted, "file")} not committed`,
    stashes > 0 && `${stashes} ${stashes === 1 ? "stash" : "stashes"}`,
    records > 0 && `${count(records, "new or changed record")} of drafts, discussions, and runs`,
  ]
    .filter(Boolean)
    .join(", ");
}
