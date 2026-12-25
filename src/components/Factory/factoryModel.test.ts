/**
 * The pure parts of the Factory region, the decision inbox, and the work queue
 * (`FRG-factory-region.md`, `INB-decision-inbox.md`, `WQU-work-queue.md`).
 */
import { describe, expect, it } from "vitest";

import type { FactoryItem, InboxGo, InboxItem, MergeState } from "../../types";
import type { ReconcileFinding, ReconcileFindingKind } from "../../types/reconcile";
import { factoryState, gaps, hldIndex, inboxItem, item, plan, spend } from "../../test/factoryFixtures";
import {
  ageOf,
  featureComponents,
  formatTokens,
  hasHldFile,
  hldSteps,
  inComponent,
  pausedBy,
  sourceLine,
  spendAmount,
  spendTooltip,
} from "./factoryModel";
import { inboxRoute, keepSelection, goFacts, mergeFacts, sections, KIND_LOOK } from "./inboxModel";
import { tabLabel } from "./tabs/frtModel";
import { citation, isAdhoc, itemName, taskLabels } from "./tabs/tabModel";
import { adhocRoute, adhocRows, chipRoute, lanesOf, movedPriority, queueMilestone, statusWord, toneOf } from "./queueModel";

const NO_GAPS = { ...gaps(), unplanned: [], changedSincePlanned: [], offHld: [] };


describe("factoryModel", () => {
  it("FRG-FR-PMVX: an HLD file counts only where it is not missing", () => {
    expect(hasHldFile(null)).toBe(false);
    expect(hasHldFile({ files: [], duplicates: [] })).toBe(false);
    const missing = { files: [{ ...hldIndex().files[0], missing: true, features: [] }], duplicates: [] };
    expect(hasHldFile(missing)).toBe(false);
    expect(hasHldFile(hldIndex())).toBe(true);
  });

  it("FRG-FR-POKI: the source line names one file by its base name, or the count of files", () => {
    expect(sourceLine(hldIndex(), null)).toBe("2 HLD files · 4 features");
    expect(sourceLine(hldIndex(), "desktop")).toBe("from HLD.md · 3 features");
    expect(sourceLine(hldIndex(), "server")).toBe("from HLD.md · 1 feature");
    expect(sourceLine({ files: [], duplicates: [] }, null)).toBeNull();
  });

  it("FRG-FR-YHJH: Program shows every item; a component shows the items that cite its features; an item with no citation shows under Program alone", () => {
    const map = featureComponents(hldIndex());
    expect(inComponent(["FA-1"], null, map)).toBe(true);
    expect(inComponent([], null, map)).toBe(true);
    expect(inComponent(["FA-1"], "desktop", map)).toBe(true);
    expect(inComponent(["FA-1"], "server", map)).toBe(false);
    expect(inComponent(["FA-1", "SV-1"], "server", map)).toBe(true);
    expect(inComponent([], "desktop", map)).toBe(false);
  });

  it("FRG-FR-LYUU, FRG-FR-LJNN: six steps in order, with their counts and waiting lines", () => {
    const steps = hldSteps(factoryState(), hldIndex(), gaps(), null);
    expect(steps.map((s) => s.label)).toEqual([
      "HLD features",
      "Approved",
      "Change requests",
      "In runs",
      "To merge",
      "Merged",
    ]);
    const byKey = Object.fromEntries(steps.map((s) => [s.key, s]));
    expect(byKey.features).toMatchObject({ count: 4, waiting: "1 not planned · 1 changed", warn: true });
    expect(byKey.approved).toMatchObject({ count: 2, waiting: "1 to approve" });
    expect(byKey.change_requests).toMatchObject({ count: 6, waiting: "1 to approve" });
    expect(byKey.in_runs).toMatchObject({ count: 3, waiting: "1 ask · 1 failed" });
    expect(byKey.to_merge).toMatchObject({ count: 1, waiting: null });
    expect(byKey.merged).toMatchObject({ count: 0, waiting: null });
  });

  it("FRG-FR-LJNN: a dropped item is not to approve; a scope_changed item is; asks are plural", () => {
    const state = factoryState({
      items: [
        item("f1", "feature", { approval: "proposed", status: "dropped", changeRequest: null }),
        item("f2", "feature", { approval: "scope_changed", status: "not_approved", changeRequest: null }),
        item("t1", "task", { status: "awaiting_author" }),
        item("t2", "task", { status: "awaiting_author" }),
      ],
    });
    const byKey = Object.fromEntries(hldSteps(state, hldIndex(), NO_GAPS, null).map((s) => [s.key, s]));
    expect(byKey.approved.waiting).toBe("1 to approve");
    expect(byKey.in_runs.waiting).toBe("2 asks");
  });

  it("FRG-FR-WKSE: an item delivered outside the Factory is not to approve", () => {
    const state = factoryState({
      items: [
        item("f1", "feature", { approval: "proposed", status: "merged", changeRequest: null, deliveredOutside: true }),
        item("f2", "feature", { approval: "proposed", status: "not_approved", changeRequest: null }),
        item("t1", "task", { approval: "proposed", status: "merged", deliveredOutside: true }),
        item("t2", "task", { approval: "proposed", status: "not_approved" }),
      ],
    });
    const byKey = Object.fromEntries(hldSteps(state, hldIndex(), NO_GAPS, null).map((s) => [s.key, s]));
    expect(byKey.approved.waiting).toBe("1 to approve");
    expect(byKey.change_requests.waiting).toBe("1 to approve");
  });

  it("FRG-FR-LJNN, FRG-FR-NNAN: a zero count shows no waiting line, and no gap means no warning tone", () => {
    const state = factoryState({ items: [item("f1", "feature", { changeRequest: null, status: "waiting" })] });
    const steps = hldSteps(state, hldIndex(), NO_GAPS, null);
    expect(steps.every((s) => s.waiting === null)).toBe(true);
    expect(steps[0].warn).toBe(false);
  });

  it("FRG-FR-KQVD: specifications with no HLD line make a muted line with no warning tone, and none under a component", () => {
    const step = (paths: string[], component: string | null) =>
      hldSteps(factoryState(), hldIndex(), { ...NO_GAPS, offHldSpecifications: paths }, component)[0];
    expect(step(["a.md", "b.md"], null)).toMatchObject({ waiting: null, note: "2 specs not in the HLD", warn: false });
    expect(step(["a.md"], null).note).toBe("1 spec not in the HLD");
    expect(step([], null).note).toBeUndefined();
    expect(step(["a.md"], "desktop").note).toBeUndefined();
  });

  it("FRG-FR-NNAN: a changed feature alone takes the warning tone", () => {
    const steps = hldSteps(factoryState(), hldIndex(), { ...gaps(), unplanned: [] }, null);
    expect(steps[0]).toMatchObject({ waiting: "1 changed", warn: true });
  });

  it("FRG-FR-SHHG: N with proof counts awaiting_merge items whose latest run has the proof attached; N to reconcile counts the findings", () => {
    const run = (proof: "attached" | "missing" | null) => ({ runId: "r", state: "completed", pass: 1, phase: "proof" as const, proof });
    const state = factoryState({
      items: [
        item("t1", "task", { hld: ["FA-1"], status: "awaiting_merge", latestRun: run("attached") }),
        item("t2", "task", { hld: ["SV-1"], status: "awaiting_merge", latestRun: run("attached") }),
        item("t3", "task", { hld: ["FA-1"], status: "awaiting_merge", latestRun: run("missing") }),
        item("t4", "task", { hld: ["FA-1"], status: "awaiting_merge", latestRun: null }),
        // A proof on an item that is not awaiting_merge does not count.
        item("t5", "task", { hld: ["FA-1"], status: "merged", latestRun: run("attached") }),
      ],
    });
    const finding = (id: string, kind: ReconcileFindingKind, featureId: string | null): ReconcileFinding => ({
      id,
      kind,
      featureId,
      itemIds: [],
      evidence: { commits: [], runId: null, hasProof: false, answers: [] },
      proposalRef: null,
      mergedAt: "2026-12-20T09:00:00Z",
    });
    const findings = [
      finding("a", "hld_hunk", "FA-1"),
      finding("b", "off_hld", null),
      finding("c", "changed_since_planned", "SV-1"),
    ];
    const byKey = Object.fromEntries(hldSteps(state, hldIndex(), NO_GAPS, null, findings).map((s) => [s.key, s]));
    expect(byKey.to_merge).toMatchObject({ count: 4, waiting: "2 with proof" });
    expect(byKey.merged).toMatchObject({ count: 1, waiting: "3 to reconcile" });
    // FRG-FR-YHJH: a component keeps its own items and findings; a finding with no feature is Program alone.
    const server = Object.fromEntries(hldSteps(state, hldIndex(), NO_GAPS, "server", findings).map((s) => [s.key, s]));
    expect(server.to_merge.waiting).toBe("1 with proof");
    expect(server.merged.waiting).toBe("1 to reconcile");
    // With no findings read yet, the Merged step shows no waiting line.
    expect(hldSteps(state, hldIndex(), NO_GAPS, null, null)[5].waiting).toBeNull();
  });

  it("FRG-FR-YHJH: a component filters the HLD line", () => {
    const byKey = Object.fromEntries(hldSteps(factoryState(), hldIndex(), gaps(), "server").map((s) => [s.key, s]));
    expect(byKey.features).toMatchObject({ count: 1, waiting: "1 changed" });
    expect(byKey.approved).toMatchObject({ count: 0, waiting: "1 to approve" });
    expect(byKey.in_runs.count).toBe(0);
  });

  it("FRG-FR-SYJN: who paused new runs, in words", () => {
    expect(pausedBy("author")).toBe("you");
    expect(pausedBy("agent")).toBe("the Factory Floor");
    expect(pausedBy("cost_gate")).toBe("the cost limit");
  });

  it("FRG-FR-DZQO: money where the answer has money, else tokens, then the limit", () => {
    expect(spendAmount(spend())).toBe("$41.20");
    expect(spendAmount(spend({ limit: { money: 120, tokens: null } }))).toBe("$41.20 of $120.00");
    expect(spendAmount(spend({ money: null, currency: null }))).toBe("1.2M tokens");
    expect(spendAmount(spend({ money: null, limit: { money: null, tokens: 3_000_000 } }))).toBe(
      "1.2M tokens of 3.0M tokens",
    );
    expect(spendAmount(spend({ limit: { money: null, tokens: 3_000_000 } }))).toBe("$41.20 of 3.0M tokens");
    expect(spendAmount(spend({ limit: { money: null, tokens: null } }))).toBe("$41.20");
    expect([formatTokens(999), formatTokens(1000), formatTokens(1_000_000)]).toEqual([
      "999 tokens",
      "1.0k tokens",
      "1.0M tokens",
    ]);
  });

  it("FRG-FR-QKQU: the tooltip names tokens, money, runs, and runs without money, and no estimate", () => {
    const text = spendTooltip(spend());
    expect(text).toContain("1200000 tokens (1000000 in, 200000 out)");
    expect(text).toContain("$41.20 reported");
    expect(text).toContain("5 runs");
    expect(text).toContain("1 without money from the vendor");
    expect(text).not.toMatch(/estimat|forecast/i);
    expect(spendTooltip(spend({ money: null, runs: 1 }))).toContain("no money reported · 1 run ·");
  });

  it("INB-FR-SIYJ: the age of a row is short", () => {
    const now = new Date("2026-11-14T12:00:00.000Z");
    expect(ageOf("2026-11-14T11:56:00.000Z", now)).toBe("4 min");
    expect(ageOf("2026-11-14T09:00:00.000Z", now)).toBe("3 h");
    expect(ageOf("2026-11-12T12:00:00.000Z", now)).toBe("2 d");
    expect(ageOf("not a date", now)).toBe("");
  });
});

describe("inboxModel", () => {
  it("INB-FR-OGRH: groups in order, an empty group left out, the order inside a group kept", () => {
    const items = [
      inboxItem("b", "merge"),
      inboxItem("a2", "hld_hunk"),
      inboxItem("a1", "go"),
      inboxItem("q", "run_question"),
    ];
    const s = sections(items);
    expect(s.map((g) => g.label)).toEqual(["Blocks work", "Approvals", "Merges"]);
    expect(s[1].items.map((i) => i.id)).toEqual(["a2", "a1"]);
    expect(sections([inboxItem("b", "merge")]).map((g) => g.label)).toEqual(["Merges"]);
  });

  it("INB-FR-LRMQ, INB-FR-AFJU: each kind has its badge word, tone, and action", () => {
    expect(KIND_LOOK.run_question).toEqual({ badge: "question", tone: "danger", action: "Answer" });
    expect(KIND_LOOK.failed_run).toEqual({ badge: "failed", tone: "danger", action: "Open" });
    expect(KIND_LOOK.cost_gate).toEqual({ badge: "cost limit", tone: "warn", action: "Open" });
    expect(KIND_LOOK.merge).toEqual({ badge: "merge", tone: "accent", action: "Review" });
    expect(KIND_LOOK.go).toEqual({ badge: "go", tone: "accent", action: "Review and go" });
    const neutral = { hld_hunk: "HLD hunks", queue_proposal: "queue", focus_proposal: "focus", follow_up: "follow-up" } as const;
    for (const [kind, badge] of Object.entries(neutral)) {
      expect(KIND_LOOK[kind as keyof typeof neutral]).toEqual({ badge, tone: null, action: "Review" });
    }
  });

  it("INB-FR-PJWW: a go row counts what it waits for, less the zeros and the feature itself; a package is a new feature", () => {
    const facts = (go: Partial<InboxGo>) =>
      goFacts(inboxItem("g", "go", { go: { scope: { kind: "feature", itemId: "f1" }, approves: [], starts: [], withoutTask: 0, ...go } }));
    expect(facts({ approves: ["f1", "t1", "t2"], starts: ["t3"], withoutTask: 2 })).toEqual([
      "2 change requests to approve",
      "2 with no task yet",
      "1 can start",
    ]);
    expect(facts({ approves: ["f1", "t1"] })).toEqual(["1 change request to approve"]);
    expect(facts({ scope: { kind: "items", itemIds: ["x1"] }, approves: ["x1"] })).toEqual(["1 change request to approve"]);
    const scope = { kind: "package", discussionId: "d", proposalId: "p", rowKey: "a" } as const;
    expect(facts({ scope, withoutTask: 1 })).toEqual(["new feature", "1 with no task yet"]);
    expect(goFacts(inboxItem("p", "go"))).toEqual([]);
  });

  it("INB-FR-MMGR, INB-FR-LFYP: each kind routes to its surface", () => {
    const index = hldIndex();
    expect(inboxRoute(inboxItem("1", "run_question", { runId: "r1" }), index)).toEqual({
      kind: "run",
      runId: "r1",
      view: "question",
    });
    expect(inboxRoute(inboxItem("2", "failed_run", { runId: "r2" }), index)).toMatchObject({ view: "failure" });
    expect(inboxRoute(inboxItem("3", "cost_gate"), index)).toMatchObject({ view: "cost_gate" });
    const scope = { kind: "feature", itemId: "f1" } as const;
    const go = { scope, approves: ["t1"], starts: [], withoutTask: 0 };
    expect(inboxRoute(inboxItem("4", "go", { title: "Card capture", go }), index)).toEqual({ kind: "go", scope, name: "Card capture" });
    // The rows of a plan proposal that are in no package.
    expect(inboxRoute(inboxItem("5", "go", { proposalRef: { kind: "plan", id: "p1" } }), index)).toEqual({
      kind: "roadmap_proposal",
      itemId: null,
    });
    expect(inboxRoute(inboxItem("7", "merge", { itemId: "t1", runId: "r7" }), index)).toEqual({
      kind: "merge",
      itemId: "t1",
      runId: "r7",
    });
    expect(inboxRoute(inboxItem("8", "hld_hunk", { title: "server/HLD.md" }), index)).toEqual({
      kind: "hld_file",
      path: "server/HLD.md",
    });
    expect(
      inboxRoute(inboxItem("10", "queue_proposal", { proposalRef: { kind: "queue", id: "p1" } }), index),
    ).toEqual({ kind: "queue_proposal", proposalId: "p1" });
    expect(
      inboxRoute(inboxItem("11", "focus_proposal", { proposalRef: { kind: "focus", id: "fp1" } }), index),
    ).toEqual({ kind: "queue_proposal", proposalId: "fp1" });
    expect(inboxRoute(inboxItem("12", "hld_hunk"), { files: [], duplicates: [] })).toBeNull();
    // DIB-FR-FSBB: with no index at hand, the title is the path.
    expect(inboxRoute(inboxItem("13", "hld_hunk", { title: "docs/HLD.md" }), null)).toEqual({ kind: "hld_file", path: "docs/HLD.md" });
  });

  it("INB-FR-LFYP: an HLD route never opens a missing file", () => {
    const index = hldIndex();
    index.files[0] = { ...index.files[0], missing: true, features: [] };
    expect(inboxRoute(inboxItem("2", "hld_hunk", { title: "other.md" }), index)).toMatchObject({
      path: "server/HLD.md",
    });
  });

  it("INB-FR-KSJG: a row still in the answer stays selected, else the row at the same position", () => {
    const a = inboxItem("a", "merge");
    const b = inboxItem("b", "merge");
    const c = inboxItem("c", "merge");
    expect(keepSelection([a, b, c], "b", [c, b])).toBe("b");
    expect(keepSelection([a, b, c], "b", [a, c])).toBe("c");
    expect(keepSelection([a, b, c], "c", [a])).toBe("a");
    expect(keepSelection([a], "a", [])).toBeNull();
    expect(keepSelection([a], null, [a])).toBeNull();
    expect(keepSelection([a], "z", [a])).toBeNull();
  });
});

describe("ad-hoc items and pull requests", () => {
  it("INB-FR-OYWQ: a merge row names PR open, PR closed, or no PR; a row whose answer has no field names none", () => {
    const words = (extra: Partial<InboxItem>) => mergeFacts(inboxItem("m", "merge", extra));
    expect(words({ pullRequestState: "open" })).toContain("PR open");
    expect(words({ pullRequestState: "closed" })).toContain("PR closed");
    expect(words({ pullRequestState: null })).toContain("no PR");
    expect(words({})).toEqual([]);
    const merge = (extra: Partial<MergeState>) => words({ merge: { state: "not_green", head: "abc", reasons: [], rule: "ask", ...extra } });
    expect(merge({ state: "green" })).toEqual(["green, ready to merge"]);
    const conflict = { code: "conflict", detail: null } as const;
    const failed = { code: "check_failed", detail: "build" } as const;
    expect(merge({ reasons: [failed] })).toEqual(["a check failed: build"]);
    expect(merge({ reasons: [conflict, failed] })).toEqual(["it has a conflict with its target +1"]);
    expect(mergeFacts(inboxItem("q", "failed_run", { pullRequestState: "open" }))).toEqual([]);
  });

  it("WQU-FR-TSFA: adhocRows lists the ad-hoc items in queue order and leaves plan items out", () => {
    const state = factoryState({
      items: [item("t1", "task"), item("AH-1", "adhoc", { name: "A" }), item("AH-2", "adhoc", { name: "B" })],
      order: ["t1", "AH-2", "AH-1"],
    });
    expect(adhocRows(state).map((r) => [r.itemId, r.name])).toEqual([["AH-2", "B"], ["AH-1", "A"]]);
    expect(adhocRows(state, (i) => i.itemId !== "AH-2").map((r) => r.itemId)).toEqual(["AH-1"]);
  });

  it("WQU-FR-IURY, WQU-FR-OPQG: the route of an ad-hoc chip is none for to approve and for an item with no run", () => {
    const row = (extra: Partial<FactoryItem>) => adhocRows(factoryState({ items: [item("AH-1", "adhoc", extra)], order: ["AH-1"] }))[0];
    expect(adhocRoute(row({ status: "not_approved", approval: "scope_changed", runs: ["r"] }).chip)).toBeNull();
    expect(adhocRoute(row({ status: "ready" }).chip)).toBeNull();
    expect(row({ approval: "scope_changed", status: "not_approved" }).scopeChanged).toBe(true);
    expect(adhocRoute(row({ status: "awaiting_author", runs: ["r"] }).chip)).toEqual({ kind: "run", runId: "r", view: "question" });
  });

  it("FRT-FR-AHWO, MGD-FR-CPMO: an ad-hoc item is labelled with its id and has the mark off-HLD", () => {
    const state = factoryState({ items: [item("AH-4", "adhoc", { name: "Fix" })], order: ["AH-4"] });
    const labels = taskLabels(state, plan());
    expect(citation(state.items[0], labels.get("AH-4") ?? "")).toBe("AH-4");
    expect(isAdhoc(state.items[0])).toBe(true);
    expect(itemName(plan(), state, "AH-4")).toBe("Fix");
    expect(tabLabel("AH-4", null, true)).toBe("Run AH-4 · off-HLD");
  });
});

describe("queueModel", () => {
  it("WQU-FR-PEJC: the selected milestone, else the current one", () => {
    expect(queueMilestone("m2", "m1")).toBe("m2");
    expect(queueMilestone(null, "m1")).toBe("m1");
    expect(queueMilestone(null, null)).toBeNull();
  });

  it("WQU-FR-AOPS: the status words and their tones", () => {
    const label = (id: string) => `L-${id}`;
    const word = (extra: Partial<FactoryItem>) => statusWord(item("t", "task", extra), label);
    expect(word({ status: "not_approved" })).toBe("to approve");
    expect(word({ status: "no_change_request" })).toBe("no change request");
    expect(word({ status: "waiting", waitsOn: ["t1"] })).toBe("waits L-t1");
    expect(word({ status: "waiting", waitsOn: [] })).toBe("waits");
    const blocker = { title: "API v2", url: "https://github.com/acme/api/issues/7" };
    expect(word({ status: "waiting", waitsOn: ["t1"], externalWaits: [blocker] })).toBe("waits API v2");
    expect(word({ status: "waiting", waitsOn: ["t1"], blockedOnTracker: true })).toBe("blocked");
    expect(word({ status: "shelved" })).toBe("on the shelf");
    expect(word({ status: "ready" })).toBe("ready");
    expect(word({ status: "held" })).toBe("held");
    expect(word({ status: "awaiting_author" })).toBe("asks");
    expect(word({ status: "failed" })).toBe("failed");
    expect(word({ status: "awaiting_merge" })).toBe("no PR");
    const pullRequest = (state: "open" | "merged" | "closed" | null) => ({
      runId: "r",
      state: "completed",
      pass: 1,
      phase: "work" as const,
      proof: null,
      pullRequest: state,
    });
    expect(word({ status: "awaiting_merge", latestRun: pullRequest("open") })).toBe("PR open");
    expect(word({ status: "awaiting_merge", latestRun: pullRequest("closed") })).toBe("PR closed");
    expect(word({ status: "awaiting_merge", latestRun: pullRequest(null) })).toBe("no PR");
    expect(word({ status: "merged" })).toBe("merged");
    expect(word({ status: "dropped" })).toBe("dropped");
    const run = (phase: "work" | "review" | "proof") => ({ runId: "r", state: "running", pass: 3, phase, proof: null });
    expect(word({ status: "running", latestRun: run("work") })).toBe("pass 3");
    expect(word({ status: "running", latestRun: run("review") })).toBe("review");
    expect(word({ status: "running", latestRun: run("proof") })).toBe("review");
    expect([toneOf("asks"), toneOf("failed"), toneOf("PR open"), toneOf("PR closed"), toneOf("no PR"), toneOf("merged"), toneOf("ready")]).toEqual([
      "danger",
      "danger",
      "accent",
      "accent",
      "accent",
      "ok",
      null,
    ]);
  });

  it("WQU-FR-MKVU, WQU-FR-LWBU, WQU-FR-TNAY: lanes of one milestone in queue order, then defects", () => {
    const lanes = lanesOf(factoryState(), plan(), "m1");
    expect(lanes.map((l) => l.itemId)).toEqual(["f1", "f2", "x1", "x2"]);
    const [f1, f2, x1, x2] = lanes;
    expect(f1.chips.map((c) => `${c.label} ${c.word}`)).toEqual(["T1 no PR", "T2 waits T1"]);
    expect(f2).toMatchObject({ toApprove: true, tasksToApprove: 0 });
    expect(x1).toMatchObject({ kind: "defect", offHld: true });
    expect(x1.chips[0]).toMatchObject({ word: "failed", tone: "danger", label: "Decline text" });
    // WQU-FR-TNAY: a defect of the release of the milestone that names no milestone.
    expect(x2.kind).toBe("defect");
    // m2 has no release, so the release defect is not its lane.
    expect(lanesOf(factoryState(), plan(), "m2").map((l) => l.itemId)).toEqual(["f3"]);
  });

  it("WQU-FR-MKVU: a feature with no task comes after, in plan order", () => {
    const state = factoryState({ order: ["t3", "t1", "t2", "x1", "t4", "x2"] });
    expect(lanesOf(state, plan(), "m1").map((l) => l.itemId)).toEqual(["f2", "f1", "x1", "x2"]);
  });

  it("WQU-FR-LWBU, WQU-FR-TNAY: tasks to approve in an approved feature, and the scope changed mark", () => {
    const state = factoryState();
    state.items = state.items.map((i) =>
      i.itemId === "t2" || i.itemId === "t1"
        ? { ...i, approval: "proposed" }
        : i.itemId === "f2"
          ? { ...i, approval: "scope_changed" }
          : i,
    );
    const lanes = lanesOf(state, plan(), "m1");
    expect(lanes[0].tasksToApprove).toBe(2);
    expect(lanes[1].scopeChanged).toBe(true);
  });

  it("FRG-FR-YHJH: the lanes keep only the items of the filter", () => {
    const map = featureComponents(hldIndex());
    const lanes = lanesOf(factoryState(), plan(), "m1", (i) => inComponent(i.hld, "server", map));
    expect(lanes.map((l) => l.itemId)).toEqual(["f2"]);
  });

  it("WQU-FR-KKBS: each chip routes by its status", () => {
    const lanes = lanesOf(factoryState(), plan(), "m1");
    expect(chipRoute(lanes[0].chips[0])).toEqual({ kind: "merge", itemId: "t1", runId: "r-t1" });
    expect(chipRoute(lanes[0].chips[1])).toEqual({ kind: "change_request", itemId: "t2" });
    expect(chipRoute(lanes[2].chips[0])).toEqual({ kind: "run", runId: "r-x1", view: "failure" });
    expect(chipRoute(lanes[3].chips[0])).toEqual({ kind: "run", runId: "r-x2", view: "run" });
    const m2 = lanesOf(factoryState(), plan(), "m2");
    expect(chipRoute(m2[0].chips[0])).toEqual({ kind: "run", runId: "r-t4", view: "question" });
    expect(chipRoute({ ...lanes[0].chips[0], word: "to approve" })).toEqual({ kind: "change_request", itemId: "t1" });
  });

  it("WQU-FR-XQVZ: a keyboard move steps the priority, and stops at the ends", () => {
    expect(movedPriority("low", "up")).toBe("normal");
    expect(movedPriority("normal", "up")).toBe("high");
    expect(movedPriority("normal", "down")).toBe("low");
    expect(movedPriority("high", "down")).toBe("normal");
    expect(movedPriority("high", "up")).toBeNull();
    expect(movedPriority("low", "down")).toBeNull();
  });

  it("the plan keeps release and priority from the raw JSON", () => {
    const p = plan();
    expect(p.byId.get("m1")?.release).toBe("R1");
    expect(p.byId.get("t2")?.priority).toBe("high");
    expect(p.byId.get("t1")?.priority).toBe("normal");
  });
});
