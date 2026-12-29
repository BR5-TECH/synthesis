/**
 * The Go, the shelf, the merge rule, the merge, and the acceptance of
 * recommendations (FOR, FMR, DIB) for the browser harness, over the state of
 * `mock-factory.ts`.
 *
 * `?goStops` stops the first Go at its approvals, `?mergeNotGreen` serves the
 * merge of `t1` as not green, and `?recommendRefused` refuses the first
 * recommendation.
 */
type Item = Record<string, any>;

const flag = (name: string) => new URLSearchParams(location.search).has(name);
const minutesAgo = (n: number) => new Date(Date.now() - n * 60_000).toISOString();

/** What this file needs of the state of `mock-factory.ts`. */
export interface GoHooks {
  state: () => Item;
  set: (next: Item) => void;
  setItem: (itemId: string, patch: Item) => Item;
  changed: () => void;
}

const LEAVES: Record<string, string[]> = { f1: ["t1", "t2", "t3"], f2: ["t4", "t5", "t6"], f3: ["t7"], f4: ["t8"], f5: [] };
const NAMES: Record<string, string> = { "d-1": "NAW-new-artifact", "d-2": "Comments export", "d-5": "Token vault" };
let stops = flag("goStops");
let refuses = flag("recommendRefused");
/** The recommendations that the author accepted. */
export const acceptedRows = new Set<string>();

/** FMR-FR-FWGM: the merge state of `t1`. */
export const mergeOf = (state: Item): Item => {
  const own = state.mergeRule.features.find((r: Item) => r.itemId === "f1")?.rule;
  const reasons = flag("mergeNotGreen")
    ? [
        { code: "check_failed", detail: "build / macos" },
        { code: "behavior_unclear", detail: "2" },
      ]
    : [];
  return { state: reasons.length > 0 ? "not_green" : "green", head: "9f2c1ab77e", reasons, rule: own ?? state.mergeRule.project };
};

function leavesOf(state: Item, scope: Item): string[] {
  if (scope.kind === "items") return scope.itemIds;
  if (scope.kind === "feature") return LEAVES[scope.itemId] ?? [];
  if (scope.kind === "package") return [];
  return state.items.filter((i: Item) => i.kind !== "feature").map((i: Item) => i.itemId);
}

function preview(state: Item, scope: Item): Item {
  const by = (id: string) => state.items.find((i: Item) => i.itemId === id);
  const feature = scope.kind === "feature" ? by(scope.itemId) : null;
  const leaves = leavesOf(state, scope).map(by).filter(Boolean) as Item[];
  const open = leaves.filter((i) => i.taskText && ["not_approved", "ready", "waiting", "held"].includes(i.status));
  const waits = open.filter((i) => i.waitsOn.length > 0).map((i) => ({ id: i.itemId, on: i.waitsOn.map((id: string) => ({ kind: "item", id, label: id })) }));
  const creates = feature
    ? state.unpublished
        .filter((u: Item) => u.featureId === scope.itemId)
        .map((u: Item) => ({ id: u.taskId, taskId: u.taskId, name: NAMES[u.taskId] ?? u.taskId, featureId: scope.itemId, after: u.after }))
    : [];
  const covered = [...open.map((i) => i.itemId), ...creates.map((c: Item) => c.id)];
  const seen = [...(feature ? [scope.itemId] : []), ...covered];
  for (const c of creates.filter((x: Item) => x.after.length > 0)) {
    waits.push({ id: c.id, on: c.after.map((id: string) => ({ kind: "item", id, label: NAMES[id] ?? id })) });
  }
  if (open.some((i) => i.itemId === "t3")) waits.push({ id: "t3", on: [{ kind: "external", id: null, label: "Publish the refund API" }] });
  const waiting = new Set(waits.map((w) => w.id));
  return {
    scope,
    planRevision: state.planRevision,
    seen: seen.map((id) => ({ id, fingerprint: `fp-${id}` })),
    approves: seen.filter((id) => by(id)?.approval !== "approved"),
    creates,
    startsNow: covered.filter((id) => !waiting.has(id)),
    waits,
    leftOut: leaves.filter((i) => !i.taskText).map((i) => ({ id: i.itemId, reason: "no_change_request" })),
    overlaps: open.length > 1 ? [{ items: [open[0].itemId, open[1].itemId], paths: ["specifications/ui/LIB-library.md"] }] : [],
    mergeRule: state.mergeRule.features.find((r: Item) => r.itemId === scope.itemId)?.rule ?? state.mergeRule.project,
    levelBefore: "step",
  };
}

/** DIB-FR-OSKZ: the go rows: one for each feature that has something to decide. */
export function goRows(state: Item): Item[] {
  const rows: Item[] = [];
  for (const f of state.items.filter((i: Item) => i.kind === "feature" && i.status !== "shelved")) {
    const under = (LEAVES[f.itemId] ?? []).map((id) => state.items.find((i: Item) => i.itemId === id)).filter(Boolean) as Item[];
    const approves = under.filter((i) => i.taskText && i.approval !== "approved").map((i) => i.itemId);
    const starts = under.filter((i) => i.status === "ready" && i.level !== "next_gate").map((i) => i.itemId);
    const withoutTask = state.unpublished.filter((u: Item) => u.featureId === f.itemId).length;
    if (approves.length + starts.length + withoutTask === 0) continue;
    if (f.approval !== "approved") approves.unshift(f.itemId);
    rows.push({
      ...base(`go:${f.itemId}`, "go", { f1: "Card capture", f2: "Refunds", f3: "Fraud rules", f4: "Payouts", f5: "Disputes" }[f.itemId as string] ?? f.itemId),
      itemId: f.itemId,
      itemIds: [f.itemId, ...approves, ...starts],
      featureIds: f.hld,
      go: { scope: { kind: "feature", itemId: f.itemId }, approves, starts, withoutTask },
      reject: { archives: withoutTask, shelves: new Set([...approves, ...starts].filter((id) => id !== f.itemId)).size, basis: `go:${f.itemId}` },
      since: minutesAgo(60),
    });
  }
  return rows;
}

const base = (id: string, kind: string, title: string): Item => ({
  id,
  kind,
  group: "approvals",
  title,
  itemId: null,
  itemIds: [],
  featureIds: [],
  runId: null,
  proposalRef: null,
  askedBy: null,
  waitingCount: 0,
  liveUntil: null,
  since: minutesAgo(200),
});

/** DIB-FR-ZAAZ: the rows with a recommended answer. */
export function recommendedRows(): Item[] {
  const accept = (reason: string) => ({ answer: "accept", reason, basis: reason });
  return [
    {
      ...base("hld_hunk:pp-hld-1", "hld_hunk", "flows/payments-hld.md"),
      proposalRef: { kind: "prompt", id: "pp-hld-1" },
      reject: { archives: 0, shelves: 0, basis: "hunk" },
      recommendation: accept("The merged work keeps the token for each merchant, and the HLD does not say where."),
    },
    {
      ...base("queue_proposal:qp-1", "queue_proposal", "3-D Secure challenge"),
      askedBy: "@planner",
      proposalRef: { kind: "queue", id: "qp-1" },
      reject: { archives: 0, shelves: 0, basis: "queue" },
      recommendation: accept("3-D Secure challenge waits for Card form."),
    },
  ];
}

/** The commands of this file; `undefined` for every other one. */
export function goInvoke(cmd: string, a: Item, hooks: GoHooks): unknown {
  const state = hooks.state();
  switch (cmd) {
    case "preview_factory_go":
      return structuredClone(preview(state, a.scope));
    case "go_factory": {
      const answer = (extra: Item) => ({ complete: true, step: null, error: null, statusError: null, state: structuredClone(hooks.state()), ...extra });
      if (stops) {
        stops = false;
        return answer({ complete: false, step: "approvals", error: { code: "scope_changed", message: "The work changed since you read it.", id: a.seen[1]?.id ?? null } });
      }
      const ids = new Set<string>(a.seen.map((s: Item) => s.id));
      hooks.set({ ...state, unpublished: state.unpublished.filter((u: Item) => !ids.has(u.taskId)) });
      const now = preview(state, a.scope);
      for (const { id } of a.seen) {
        if (!state.items.some((i: Item) => i.itemId === id)) continue;
        const feature = id === a.scope.itemId;
        hooks.setItem(id, { approval: "approved", level: "next_gate", ...(feature ? {} : { status: now.startsNow.includes(id) ? "running" : "waiting" }) });
      }
      hooks.changed();
      return answer({});
    }
    case "set_factory_shelf": {
      const same = (t: Item) => t.kind === a.target.kind && (t.itemId ?? t.featureId) === (a.target.itemId ?? a.target.featureId);
      const shelf = state.shelf.filter((e: Item) => !same(e.target));
      if (a.entry) shelf.push({ target: a.target, ...a.entry, at: new Date().toISOString() });
      hooks.set({ ...state, shelf });
      if (a.target.kind === "item") {
        for (const id of [a.target.itemId, ...(LEAVES[a.target.itemId] ?? [])]) hooks.setItem(id, { status: a.entry ? "shelved" : "waiting" });
      }
      hooks.changed();
      return structuredClone(hooks.state());
    }
    case "set_factory_merge_rule": {
      const rest = state.mergeRule.features.filter((r: Item) => r.itemId !== a.scope.itemId);
      const mergeRule = a.scope.kind === "project" ? { ...state.mergeRule, project: a.rule } : { ...state.mergeRule, features: a.rule ? [...rest, { itemId: a.scope.itemId, rule: a.rule }] : rest };
      hooks.set({ ...state, mergeRule });
      hooks.changed();
      return structuredClone(hooks.state());
    }
    case "merge_factory_item": {
      const done = hooks.setItem(a.itemId, { status: "merged", merge: null, mergedBy: "author" });
      hooks.changed();
      return done;
    }
    case "assign_hld_feature_id":
      return { id: "PAY-7" };
    case "reject_inbox_item":
      // The wrapper of `mock-core.ts` records the decision and takes the row away.
      return null;
    case "accept_inbox_recommendations":
      return a.items.map(({ id }: Item) => {
        if (refuses) {
          refuses = false;
          return { id, result: "refused", error: { code: "stale_plan", message: "The plan changed." } };
        }
        acceptedRows.add(id);
        hooks.changed();
        return { id, result: "applied", error: null };
      });
  }
  return undefined;
}
