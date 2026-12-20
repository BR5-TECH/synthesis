/**
 * The plan read of the Factory region (`WQU-work-queue.md` WQU-FR-MKVU,
 * WQU-FR-TNAY), and the refusal text of the Factory operations.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import { factoryErrorCode, factoryErrorKey, factoryErrorMessage } from "./factoryErrors";
import { featureOf, loadFactoryPlan, milestoneOf, planOf } from "./factoryPlan";
import { PLAN_DOC } from "../test/factoryFixtures";

let source: unknown;
let body: string;

beforeEach(() => {
  source = { kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" };
  body = JSON.stringify({ ...PLAN_DOC, items: PLAN_DOC.items.map((i) => (i.id === "m1" ? { ...i, release: "R1" } : i)) });
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    switch (cmd) {
      case "get_delivery_source":
        return Promise.resolve(source);
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body, checksum: "c" });
      case "load_github_delivery_plan":
        return Promise.resolve({ document: JSON.parse(body) });
      default:
        return Promise.reject(new Error(`unexpected command ${cmd}`));
    }
  });
});

describe("factoryPlan", () => {
  it("WQU-FR-TNAY: reads release and priority; an empty release and an unknown priority read as unset", () => {
    const p = planOf(PLAN_DOC, { items: [{ id: "m1", release: "" }, { id: "t1", priority: "urgent" }] });
    expect(p.byId.get("m1")?.release).toBeNull();
    expect(p.byId.get("t1")?.priority).toBe("normal");
  });

  it("WQU-FR-MKVU: the milestone and the feature of an item; a parent cycle ends the walk", () => {
    const p = planOf(PLAN_DOC);
    expect(milestoneOf(p, "t1")).toBe("m1");
    expect(featureOf(p, "t1")).toBe("f1");
    expect(featureOf(p, "f1")).toBeNull();
    expect(milestoneOf(p, "x2")).toBeNull();
    const cyclic = planOf({
      ...PLAN_DOC,
      items: [
        { id: "a", kind: "epic", name: "A", parentId: "b" },
        { id: "b", kind: "epic", name: "B", parentId: "a" },
      ],
    });
    expect(milestoneOf(cyclic, "a")).toBeNull();
    expect(featureOf(cyclic, "a")).toBeNull();
  });

  it("reads the Flow file of a file source", async () => {
    const p = await loadFactoryPlan();
    expect(p?.byId.get("m1")?.release).toBe("R1");
    expect(invokeMock.mock.calls.find((c) => c[0] === "load_artifact_contents_by_id")?.[1]).toEqual({ id: "plan.flow.md" });
  });

  it("reads the cached GitHub plan of a github source", async () => {
    source = { kind: "github" };
    const p = await loadFactoryPlan();
    expect(p?.items).toHaveLength(PLAN_DOC.items.length);
    expect(invokeMock.mock.calls.find((c) => c[0] === "load_github_delivery_plan")?.[1]).toEqual({ refresh: false });
  });

  it("a none source reads as no plan; an empty body as an empty plan; a bad body throws", async () => {
    source = { kind: "none", reason: "no_source" };
    expect(await loadFactoryPlan()).toBeNull();
    source = { kind: "file", flowId: "f", path: "f" };
    body = "  ";
    expect((await loadFactoryPlan())?.items).toEqual([]);
    body = JSON.stringify({ version: 3, items: "nope" });
    await expect(loadFactoryPlan()).rejects.toBeInstanceOf(Error);
  });
});

describe("factoryErrors", () => {
  it("FRG-FR-ZPKP: the log code holds a code alone, never free text", () => {
    expect(factoryErrorCode({ code: "stale_plan", message: "x" })).toBe("stale_plan");
    expect(factoryErrorCode("paused")).toBe("paused");
    expect(factoryErrorCode("The item Card capture failed")).toBe("unknown");
    expect(factoryErrorCode(new Error("Card capture"))).toBe("unknown");
  });

  it("the displayable text of a refusal", () => {
    expect(factoryErrorMessage({ code: "x", message: "Shown text." })).toBe("Shown text.");
    expect(factoryErrorMessage({ code: "stale_plan", message: "stale_plan" })).toBe("The plan changed.");
    expect(factoryErrorMessage("cost_gate")).toBe("A cost limit is reached.");
    expect(factoryErrorMessage({ code: "odd_code" })).toBe("The Factory operation failed (odd_code).");
  });

  it("SET-FR-IGPE: the key that a refusal names", () => {
    expect(factoryErrorKey({ code: "factory_settings_invalid", message: "m", key: "components" })).toBe("components");
    expect(factoryErrorKey({ code: "x" })).toBeNull();
  });
});
