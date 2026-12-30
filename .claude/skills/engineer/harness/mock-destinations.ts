/*
 * Where an accepted edit goes (EDN), for UI auditing only. With no flag, each edit
 * goes to the active branch, which is no main branch. `?editPlaces` puts the author
 * on main with the branches of tasks, streams, and a worktree:
 * - `?editPlaces=task` one open task fits, so the edit goes to its branch.
 * - `?editPlaces=none` no task fits, so an accept asks.
 * - `?editPlaces=start` the author chose a task with no branch yet.
 * `?editRefused` refuses each choice, as for a stream that was removed.
 */
const query = new URLSearchParams(location.search);
const mode = query.get("editPlaces");

const task = (streamId: string, name: string, more: Record<string, unknown> = {}) => ({
  destination: { kind: "stream", streamId },
  name,
  branch: `synthesis-work/stream/${streamId}`,
  isTask: true,
  fits: false,
  busy: false,
  isMain: false,
  ...more,
});
const start = { ...task("", "Refund API"), destination: { kind: "task_start", itemId: "f4" }, branch: null, fits: true };
const active = { destination: { kind: "active" }, name: "acme", branch: mode === null ? "docs/pass" : "main", isTask: false, fits: false, busy: false, isMain: mode !== null };
const options: any[] =
  mode === null
    ? [active]
    : [
        task("factory-card-form", "Card form", { fits: mode === "task", busy: true }),
        task("factory-velocity", "Velocity check"),
        ...["Receipts by mail", "Vault client", "Settlement report", "A page that shows each refund of an order with its reason and its time", "Chargebacks"].map((n, i) => task(`factory-${i}`, n)),
        { ...start, fits: mode === "start" },
        { ...task("docs-pass", "docs-pass"), isTask: false },
        { ...active, destination: { kind: "worktree", path: "/Users/demo/acme-hld-update" }, name: "acme-hld-update", branch: "hld-update", isMain: false },
        active,
      ];

const same = (a: any, b: any) => JSON.stringify(a) === JSON.stringify(b);
const chosen = new Map<string, any>();
const places = (id: string) => {
  const own = chosen.get(id);
  if (own) return { selected: own, reason: "chosen", options };
  if (mode === null) return { selected: active, reason: "active_branch", options };
  if (mode === "task") return { selected: options[0], reason: "task", options };
  if (mode === "start") return { selected: options.find((o) => o.destination.kind === "task_start"), reason: "chosen", options };
  return { selected: null, reason: null, options };
};

/** EDN-FR-HICV: where an accept of these edits lands, or null for the active worktree. */
export function landingOf(proposalId: string, destination: any): any {
  const option = destination ? options.find((o) => same(o.destination, destination)) : places(proposalId).selected;
  if (!option) throw "destination_required";
  return option.destination.kind === "active" ? null : { name: option.name, branch: option.branch, destination: option.destination };
}

/** The streams of the places, for the list of streams: a tab of a stream that is not in it reads "removed". */
export const placeStreams = (like: any): any[] =>
  options.filter((o) => o.destination.kind === "stream").map((o) => ({ ...like, id: o.destination.streamId, name: o.name, branch: o.branch }));

export function destinationCommand(cmd: string, a: any): { value: unknown } | null {
  switch (cmd) {
    case "get_edit_destinations":
      return { value: places(String(a.proposalId ?? "")) };
    case "set_prompt_change_destination": {
      if (query.has("editRefused")) throw "destination_missing";
      if (a.choice.kind === "new_stream") {
        const id = `new-${options.length}`;
        options.unshift({ ...task(id, a.choice.name), isTask: false, branch: `synthesis-work/stream/${a.choice.name}` });
        chosen.set(a.proposalId, options[0]);
      } else {
        const option = options.find((o) => same(o.destination, a.choice));
        if (!option) throw "destination_missing";
        chosen.set(a.proposalId, option);
      }
      // As the real call, the answer comes in a later task and not in the task of the key.
      return { value: new Promise((done) => setTimeout(() => done(places(a.proposalId)), 20)) };
    }
    case "hold_map_plan_follow_up":
    case "release_map_plan_follow_up":
      return { value: null };
    default:
      return null;
  }
}
