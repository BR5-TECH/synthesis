/**
 * The counts and rows of the trace band (`HLE-hld-editor.md` HLE-FR-ZQZR,
 * HLE-FR-JAHM).
 */
import { describe, expect, it } from "vitest";

import { factoryState, gaps, plan } from "../../../test/factoryFixtures";
import type { HldTrace } from "../../../types";
import { countWords, itemRoute, traceRows } from "./traceModel";

const trace: HldTrace = {
  feature: { id: "FA-1", title: "Capture", path: "docs/HLD.md", line: 3, textHash: "h1" },
  items: [
    { itemId: "f1", kind: "feature", name: "Card capture", status: "waiting" },
    { itemId: "t1", kind: "task", name: "Tokenize", status: "awaiting_merge" },
  ],
  changeRequests: [{ itemId: "t1", changeRequest: { kind: "draft", draftId: "d-t1" } }],
  runs: [{ itemId: "t1", runId: "r-t1", state: "reviewing" }],
  commits: [{ itemId: "t2", commit: "abc123" }],
};

describe("trace band", () => {
  it("HLE-FR-ZQZR: the words of each count", () => {
    expect(countWords("roadmap", 2)).toBe("2 roadmap items");
    expect(countWords("change_requests", 1)).toBe("1 change request");
    expect(countWords("runs", 2)).toBe("2 runs");
    expect(countWords("merged", 1)).toBe("1 merged");
    expect(countWords("off_hld", 0)).toBe("off-HLD 0");
  });

  it("HLE-FR-ZQZR, HLE-FR-JAHM: each count lists its rows with the milestone, the label, and the status word", () => {
    const rows = traceRows(trace, factoryState(), plan(), gaps());
    expect(rows.roadmap).toEqual([
      expect.objectContaining({ milestone: "Beta", label: "Card capture", status: "waiting", route: { kind: "plan_feature", itemId: "f1" } }),
    ]);
    expect(rows.change_requests).toEqual([
      expect.objectContaining({ milestone: "Beta", label: "Tokenize", status: "awaiting merge", route: { kind: "change_request", itemId: "t1" } }),
    ]);
    expect(rows.runs[0]).toEqual(expect.objectContaining({ status: "reviewing", route: { kind: "run", runId: "r-t1", view: "run" } }));
    expect(rows.merged[0]).toEqual(expect.objectContaining({ label: "Card form", status: "merged" }));
    // x1 is an off-HLD defect in Beta; x2 is in no milestone.
    expect(rows.off_hld.map((r) => r.key)).toEqual(["x1"]);
  });

  it("HLE-FR-ZQZR: a trace item with a null status takes the status of the Factory state, or no word where the state has none", () => {
    const pending: HldTrace = {
      ...trace,
      items: [
        { itemId: "f1", kind: "feature", name: "Card capture", status: null },
        { itemId: "zz", kind: "feature", name: "Unknown", status: null },
      ],
    };
    const state = factoryState();
    const own = state.items.find((i) => i.itemId === "f1")?.status.replace(/_/g, " ");
    const rows = traceRows(pending, state, plan(), gaps());
    expect(rows.roadmap.map((r) => r.status)).toEqual([own, ""]);
    expect(traceRows(pending, null, plan(), gaps()).roadmap.map((r) => r.status)).toEqual(["", ""]);
  });

  it("HLE-FR-JAHM, WQU-FR-KKBS: a row opens the surface of its item by its status", () => {
    const state = factoryState();
    expect(itemRoute(state, "t4")).toEqual({ kind: "run", runId: "r-t4", view: "question" });
    expect(itemRoute(state, "x1")).toEqual({ kind: "run", runId: "r-x1", view: "failure" });
    expect(itemRoute(state, "t1")).toEqual({ kind: "merge", itemId: "t1", runId: "r-t1" });
    expect(itemRoute(state, "x2")).toEqual({ kind: "run", runId: "r-x2", view: "run" });
    expect(itemRoute(state, "t2")).toEqual({ kind: "change_request", itemId: "t2" });
    expect(itemRoute(state, "f1")).toEqual({ kind: "plan_feature", itemId: "f1" });
    expect(itemRoute(null, "zz")).toEqual({ kind: "plan_feature", itemId: "zz" });
  });
});
