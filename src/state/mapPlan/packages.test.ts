/** The packages of a plan proposal (MPR-FR-SDHR, MPV-FR-DSCA). */
import { beforeEach, describe, expect, it, vi } from "vitest";

const list = vi.fn();
vi.mock("../../api", () => ({ listMapPlanProposals: (id: string) => list(id) }));
const refused = vi.fn();
vi.mock("../factoryToasts", () => ({ showFactoryRefusal: (title: string) => refused(title) }));
vi.mock("../../logging", () => ({ logDebug: vi.fn(), logInfo: vi.fn(), logWarn: vi.fn(), logError: vi.fn() }));

import type { MapPlanProposal, MapPlanRow, RowEdits } from "../../types";
import { batchDecisionRequest, resetBatchDecisionForTest } from "../batchDecision";
import { effectiveProposal } from "./edits";
import { openPackageGo, openProposedGo, packageIsOpen, packageOfRow } from "./packages";

const base = { state: "waiting", blockedBy: null, error: null, result: null } as const;
const feature = (key: string, over: Partial<MapPlanRow> = {}) =>
  ({ ...base, key, kind: "create_issue", fields: { title: "Alerts", body: "Stories", labels: [] }, ...over }) as MapPlanRow;
const change = (key: string, parentRow?: string, over: Partial<MapPlanRow> = {}) =>
  ({ ...base, key, kind: "new_draft", fields: { name: `Change ${key}`, body: `Text ${key}`, parentRow }, ...over }) as MapPlanRow;
const proposal = (rows: MapPlanRow[]): MapPlanProposal => ({ id: "p", discussionId: "d", commentId: "c", createdAt: "", rows });

beforeEach(() => {
  resetBatchDecisionForTest();
  refused.mockClear();
});

describe("packages", () => {
  it("MPV-FR-DSCA: a feature with changes and each of its changes are the package; a single row is none", () => {
    const p = proposal([feature("f"), change("a", "f"), change("b"), feature("g")]);
    expect(["f", "a", "b", "g"].map((k) => packageOfRow(p, k)?.key ?? null)).toEqual(["f", "f", null, null]);
  });

  it.each([
    ["a waiting change", "accepted", "waiting", true],
    ["all decided", "accepted", "accepted", false],
    ["a rejected feature", "rejected", "waiting", false],
  ] as const)("MPV-FR-DSCA: with %s", (_name, featureState, changeState, open) => {
    const f = feature("f", { state: featureState });
    expect(packageIsOpen(proposal([f, change("a", "f", { state: changeState })]), f)).toBe(open);
  });

  it("MPR-FR-GOKE: the Go takes the edits of the waiting rows, and shows the edited texts", () => {
    const p = proposal([feature("f"), change("a", "f"), change("b", "f")]);
    const drafts: Record<string, RowEdits> = { a: { name: "Send alerts" } };
    const draftOf = (key: string) => drafts[key];
    const store = {
      proposalOf: () => p,
      viewOf: () => effectiveProposal(p, draftOf, () => null),
      draftOf: (_p: string, key: string) => draftOf(key),
      baseOf: () => null,
    };
    expect(openPackageGo(store, "d", "p", "f")).toBe(true);
    const go = batchDecisionRequest()!.go!;
    expect(go.scope).toEqual({
      kind: "package",
      discussionId: "d",
      proposalId: "p",
      rowKey: "f",
      edits: [{ rowKey: "a", edits: { name: "Send alerts" } }],
    });
    expect([...go.texts!.values()].map((t) => t.name)).toEqual(["Alerts", "Send alerts", "Change b"]);
  });

  it("INB-FR-MMGR: a package that no tab holds opens with its stored texts; one that is gone opens nothing and says so", async () => {
    list.mockResolvedValue([proposal([feature("f"), change("a", "f")])]);
    const scope = { kind: "package", discussionId: "d", proposalId: "p", rowKey: "f" } as const;
    await openProposedGo(scope);
    expect(list).toHaveBeenCalledWith("d");
    const go = batchDecisionRequest()!.go!;
    expect(go.scope).toMatchObject({ ...scope, edits: [] });
    expect(go.texts!.get("a")).toEqual({ name: "Change a", text: "Text a" });
    resetBatchDecisionForTest();
    await openProposedGo({ ...scope, proposalId: "gone" });
    list.mockRejectedValue({ code: "no_project_open" });
    await openProposedGo(scope);
    expect(batchDecisionRequest()).toBeNull();
    expect(refused).toHaveBeenCalledTimes(2);
  });
});
