/**
 * The pure parts of the Factory discussion column (`FFL-factory-floor.md`).
 */
import { describe, expect, it } from "vitest";

import type { Comment, MapPlanProposal } from "../../../types";
import {
  addsPlanItem,
  askAbout,
  changeFacts,
  changeTitle,
  opensEntry,
  pausedBy,
  previewLines,
  PROPOSED_LINE,
  reportsPause,
  ROLE_WORDS,
  slotOf,
} from "./floorModel";

const label = (id: string) => id.toUpperCase();

const comment = (over: Partial<Comment>): Comment =>
  ({ id: "c", author: { kind: "agent", agentId: "a1", handle: "foreman" }, body: "", quotes: [], attachments: [], createdAt: "", ...over }) as Comment;

describe("floorModel", () => {
  it("FFL-FR-KFHW: each surface is answered by the slot of FDS-FR-LRPH, named Maintainer, Planning, or Reconcile", () => {
    expect(["floor", "batch", "run", "failure", "merge"].map((s) => slotOf(s as never))).toEqual(["floor", "floor", "floor", "floor", "floor"]);
    expect(["roadmap", "feature", "change_request"].map((s) => slotOf(s as never))).toEqual(["planning", "planning", "planning"]);
    expect(slotOf("reconcile")).toBe("reconcile");
    expect(ROLE_WORDS).toEqual({ floor: "Maintainer", planning: "Planning", reconcile: "Reconcile" });
  });

  it("FFL-FR-AUNT: the placeholder asks about the subject of the surface", () => {
    expect(askAbout("the plan")).toBe("Ask about the plan");
    expect(askAbout("this merge")).toBe("Ask about this merge");
  });

  it("FFL-FR-FKUE: an entry of an item, a run, or an HLD feature with a reference opens; others do not", () => {
    expect(opensEntry({ kind: "item", label: "T2", ref: "t2" })).toBe(true);
    expect(opensEntry({ kind: "run", label: "run", ref: "r1" })).toBe(true);
    expect(opensEntry({ kind: "hld", label: "HLD FA-1", ref: "FA-1" })).toBe(true);
    expect(opensEntry({ kind: "item", label: "T2", ref: null })).toBe(false);
    expect(opensEntry({ kind: "plan", label: "plan", ref: "p" })).toBe(false);
    expect(opensEntry({ kind: "isolation", label: "no source code", ref: null })).toBe(false);
  });

  it("FFL-FR-KHTZ: the title names the change, and the facts name the edges, the priority, and the areas", () => {
    expect(changeTitle([{ kind: "add_edge", from: "t2", to: "t5" }], label)).toBe("Add edge T2 → T5");
    expect(
      changeTitle(
        [
          { kind: "set_priority", itemId: "t5", priority: "high" },
          { kind: "move", itemId: "t5", containerId: "m2" },
        ],
        label,
      ),
    ).toBe("Set T5 to priority high and 1 more");
    const plan = { items: [], byId: new Map([["t5", { id: "t5", kind: "task", name: "x", parentId: null, release: null, priority: "normal", footprint: ["src/a.ts"] }]]) };
    expect(changeFacts([{ kind: "add_edge", from: "t2", to: "t5" }, { kind: "set_priority", itemId: "t5", priority: "high" }], label, plan as never)).toBe(
      "edge T2 → T5 · priority high · areas: src/a.ts",
    );
    expect(changeFacts([{ kind: "set_release", itemId: "t5", release: null }], label, null)).toBe("no edge change · priority unchanged · areas: none named");
  });

  it("FFL-FR-AQVJ: the preview names the new order, each new overlap, and each reset approval", () => {
    const lines = previewLines(
      { order: ["t2", "t5"], overlaps: [{ items: ["t2", "t5"], paths: ["a.ts"] }], addedOverlaps: [{ items: ["t2", "t5"], paths: ["a.ts"] }], removedOverlaps: [], approvalsReset: ["t5"] },
      label,
    );
    expect(lines).toEqual([
      "New order: T2, T5.",
      "New overlap: T2 and T5 both change a.ts.",
      "Approval goes back to proposed for T5.",
    ]);
    expect(previewLines({ order: [], overlaps: [], addedOverlaps: [], removedOverlaps: [], approvalsReset: [] }, label)).toContain("No new overlap.");
  });

  it("FFL-FR-OWSW: an agent comment whose pause tool call is done reports a pause; a failed call or a human does not", () => {
    expect(reportsPause(comment({ toolCalls: [{ tool: "pause_factory_runs", keyInput: null, state: "done" }] }))).toBe(true);
    expect(reportsPause(comment({ toolCalls: [{ tool: "pause_factory_runs", keyInput: null, state: "failed" }] }))).toBe(false);
    expect(reportsPause(comment({ author: { kind: "human", login: "me" }, toolCalls: [{ tool: "pause_factory_runs", keyInput: null, state: "done" }] }))).toBe(false);
    expect(pausedBy(comment({}))).toBe("@foreman");
  });

  it("FFL-FR-UJEJ, FFL-FR-PAJG: a plan proposal that creates a feature, a task, or a defect carries the line", () => {
    const proposal = (type: string | undefined, kind = "create_issue") =>
      ({ id: "p", rows: [{ key: "r", kind, fields: { title: "x", labels: [], ...(type ? { type } : {}) } }] }) as unknown as MapPlanProposal;
    expect(addsPlanItem(proposal("Feature"))).toBe(true);
    expect(addsPlanItem(proposal("Task"))).toBe(true);
    expect(addsPlanItem(proposal("Defect"))).toBe(true);
    expect(addsPlanItem(proposal(undefined))).toBe(true);
    expect(addsPlanItem(proposal("Epic"))).toBe(false);
    expect(addsPlanItem(proposal("Feature", "modify_issue"))).toBe(false);
    expect(PROPOSED_LINE).toBe("Accept adds it as proposed. It still needs approval before a run.");
  });
});
