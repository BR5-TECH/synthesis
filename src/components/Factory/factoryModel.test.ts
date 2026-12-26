/**
 * The pure parts that the Factory surfaces share, and the work queue
 * (`PRL-project-line.md`, `WQU-work-queue.md`).
 */
import { beforeEach, describe, expect, it } from "vitest";

import { resetAgentRegistry } from "../../state/agentRegistry";
import type { FactoryItem } from "../../types";
import { factoryState, hldIndex, item, plan, spend } from "../../test/factoryFixtures";
import {
  ageOf,
  featureComponents,
  formatTokens,
  inComponent,
  pausedBy,
  spendAmount,
  spendTooltip,
} from "./factoryModel";
import { tabLabel } from "./tabs/frtModel";
import { citation, isAdhoc, itemName, taskLabels } from "./tabs/tabModel";
import { adhocRoute, adhocRows, chipRoute, lanesOf, movedPriority, statusWord, toneOf } from "./queueModel";

beforeEach(resetAgentRegistry);

describe("factoryModel", () => {
  it("PRL-FR-YHJH: Program shows every item; a component shows the items that cite its features; an item with no citation shows under Program alone", () => {
    const map = featureComponents(hldIndex());
    expect(inComponent(["FA-1"], null, map)).toBe(true);
    expect(inComponent([], null, map)).toBe(true);
    expect(inComponent(["FA-1"], "desktop", map)).toBe(true);
    expect(inComponent(["FA-1"], "server", map)).toBe(false);
    expect(inComponent(["FA-1", "SV-1"], "server", map)).toBe(true);
    expect(inComponent([], "desktop", map)).toBe(false);
  });

  it("PRL-FR-SYJN: who paused new runs, in words", () => {
    expect(pausedBy("author")).toBe("you");
    expect(pausedBy("agent")).toBe("Gerald");
    expect(pausedBy("cost_gate")).toBe("the limit");
  });

  it("PRL-FR-DZQO: money where the answer has money, else tokens, then the limit", () => {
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

  it("PRL-FR-QKQU: the tooltip names tokens, money, runs, and runs without money, and no estimate", () => {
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

describe("ad-hoc items and pull requests", () => {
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
    expect(word({ status: "held", heldBy: "maintainer" })).toBe("held by Gerald");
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

  it("PRL-FR-YHJH: the lanes keep only the items of the filter", () => {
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
