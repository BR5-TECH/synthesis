/** Places of an accepted edit (`EDN-edit-destination.md`), as the backend answers them. Tests only. */
import type { DestinationOption, EditDestinations, LandedAt } from "../types";

const place = (extra: Partial<DestinationOption> & Pick<DestinationOption, "destination" | "name">): DestinationOption => ({
  branch: null,
  isTask: false,
  fits: false,
  busy: false,
  isMain: false,
  ...extra,
});

export const ON_MAIN = place({ destination: { kind: "active" }, name: "acme", branch: "main", isMain: true });
export const ON_WORK = place({ destination: { kind: "active" }, name: "acme", branch: "work" });
export const NO_REPOSITORY = place({ destination: { kind: "active" }, name: "acme" });
export const TASK = place({ destination: { kind: "stream", streamId: "s-task" }, name: "Card form", branch: "stream/card-form", isTask: true, fits: true, busy: true });
export const OTHER_TASK = place({ destination: { kind: "stream", streamId: "s-other" }, name: "Receipts", branch: "stream/receipts", isTask: true });
export const AT_START = place({ destination: { kind: "task_start", itemId: "t9" }, name: "Refund API", isTask: true });
export const STREAM = place({ destination: { kind: "stream", streamId: "s-docs" }, name: "docs-pass", branch: "stream/docs-pass" });
export const WORKTREE = place({ destination: { kind: "worktree", path: "/w/hld" }, name: "hld-update", branch: "hld-update" });
export const MAIN_WORKTREE = place({ destination: { kind: "worktree", path: "/w/main" }, name: "acme-main", branch: "main", isMain: true });

export const placesOf = (selected: DestinationOption | null, options: DestinationOption[] = [TASK, OTHER_TASK, AT_START, STREAM, WORKTREE, ON_MAIN]): EditDestinations => ({
  selected,
  reason: selected === null ? null : "chosen",
  options,
});

export const landed = ({ name, branch, destination }: DestinationOption): LandedAt => ({ name, branch, destination });
