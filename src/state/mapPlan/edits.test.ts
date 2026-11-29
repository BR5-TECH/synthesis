/**
 * The pure rules of the draft edits of a plan proposal (`MPV-map-proposal-review.md`
 * MPV-FR-LCDR, MPV-FR-EDMK, MPV-FR-EDDV, MPV-FR-NCHG).
 */
import { describe, expect, it } from "vitest";

import { createRow, draftRow, modifyRow, proposal } from "../../test/mapPlanFixtures";
import type { GithubPlanIssueDetail, RowChange } from "../../types";
import { rowOp, rowStatus } from "./derive";
import {
  acceptEdits,
  editableFields,
  editedFieldsOf,
  effectiveProposal,
  effectiveRow,
  hasNoChange,
  isEditable,
  normalizeDraft,
} from "./edits";

const base = (over: Partial<GithubPlanIssueDetail> = {}): GithubPlanIssueDetail => ({
  number: 18,
  url: "u",
  title: "Model serving",
  body: "Old\n",
  issueType: "Feature",
  state: "open",
  closeReason: null,
  milestone: 1,
  milestoneTitle: "M1",
  parent: null,
  subIssues: [],
  labels: ["bug"],
  status: "Backlog",
  blockedBy: [],
  updatedAt: "t",
  ...over,
});

const titleChange: RowChange = { field: "title", before: "Old title", after: "New title" };

describe("which rows and fields can be edited (MPV-FR-RWED, MPV-FR-FLED)", () => {
  it("MPV-FR-RWED: only a waiting row that is not busy and is not a milestone row", () => {
    expect(isEditable(createRow("a", "A"), false)).toBe(true);
    expect(isEditable(createRow("a", "A"), true)).toBe(false);
    for (const state of ["accepted", "rejected", "failed"] as const) {
      expect(isEditable(createRow("a", "A", { state }), false)).toBe(false);
    }
  });

  it("MPV-FR-FLED: the editable fields of each kind", () => {
    expect(editableFields(createRow("a", "A"))).toEqual(["title", "type", "milestone", "parent", "labels", "body"]);
    expect(editableFields(modifyRow("m", 1, "M", [titleChange]))).toEqual([
      "title",
      "type",
      "milestone",
      "parent",
      "status",
      "labels",
      "close",
      "body",
    ]);
    expect(editableFields(draftRow("d", "D", "P"))).toEqual(["name", "prompt"]);
  });
});

describe("what counts as an edit (MPV-FR-EDMK)", () => {
  it("MPV-FR-EDMK: a value that equals the value of the agent is not an edit", () => {
    const row = createRow("a", "Alpha", {}, { type: "Feature", labels: ["Bug", "docs"], milestone: { number: 1, title: "M1" } });
    const draft = { title: "Alpha", type: "Feature", labels: ["docs", "bug"], milestone: { number: 1, title: "M1" } };
    expect(normalizeDraft(row, draft, null)).toEqual({});
    expect(editedFieldsOf(row, { ...draft, title: "Beta" }, null)).toEqual(["title"]);
  });

  it("MPV-FR-EDMK: a body of none equals an empty body", () => {
    expect(normalizeDraft(createRow("a", "A"), { body: "" }, null)).toEqual({});
  });

  it("MPV-FR-EDMK: the labels of a changed issue count as one field", () => {
    const row = modifyRow("m", 18, "M", [{ field: "labels", before: null, after: null, added: ["docs"], removed: [] }]);
    expect(editedFieldsOf(row, { labelsAdd: ["docs"] }, null)).toEqual([]);
    expect(editedFieldsOf(row, { labelsAdd: ["docs", "mcp"] }, null)).toEqual(["labels"]);
    expect(editedFieldsOf(row, { labelsRemove: ["bug"] }, null)).toEqual(["labels"]);
  });

  it("MPV-FR-EDMK: a field that the agent did not change equals the value that the issue has now", () => {
    const row = modifyRow("m", 18, "M", [titleChange]);
    expect(normalizeDraft(row, { type: "Feature" }, base())).toEqual({});
    expect(normalizeDraft(row, { type: "Bug" }, base())).toEqual({ type: "Bug" });
    // Where the issue was not read, the value is not known, so the edit stays.
    expect(normalizeDraft(row, { type: "Feature" }, null)).toEqual({ type: "Feature" });
  });

  it("MPV-FR-EDAC: an accept sends the edits that differ, or null", () => {
    const row = draftRow("d", "Name", "Prompt");
    expect(acceptEdits(row, { name: "Name" }, null)).toBeNull();
    expect(acceptEdits(row, { name: "Other", prompt: "Prompt" }, null)).toEqual({ name: "Other" });
  });
});

describe("the row as it would be (MPV-FR-EDDV, MPV-FR-NCHG)", () => {
  it("MPV-FR-EDDV, MPV-FR-UXHR: a close with not_planned makes the row withdrawn, and none brings it back", () => {
    const row = modifyRow("m", 18, "M", [titleChange]);
    expect(rowOp(row)).toBe("changed");
    const closed = effectiveRow(row, { close: "not_planned" }, base());
    expect(rowOp(closed)).toBe("withdrawn");
    const kept = modifyRow("m", 18, "M", [{ field: "close", before: "open", after: "closed", reason: "not_planned" }]);
    expect(rowOp(effectiveRow(kept, { close: "completed" }, null))).toBe("changed");
    expect(hasNoChange(effectiveRow(kept, { close: "none" }, null))).toBe(true);
  });

  it("MPV-FR-EDDV, MPR-FR-GKOL: a field whose new value equals the value before leaves the row", () => {
    const row = modifyRow("m", 18, "M", [titleChange, { field: "status", before: "Backlog", after: "Done" }]);
    const next = effectiveRow(row, { title: "Old title" }, base());
    expect(next.kind === "modify_issue" && next.fields.changes.map((c) => c.field)).toEqual(["status"]);
    // A field that the agent did not change leaves too, against the issue as it is now.
    const same = effectiveRow(row, { type: "Feature" }, base());
    expect(same).toBe(row);
    expect(hasNoChange(effectiveRow(modifyRow("m", 18, "M", [titleChange]), { title: "Old title" }, base()))).toBe(true);
  });

  it("MPV-FR-EDDV: the milestone, the parent, and the labels of a new issue take the edits", () => {
    const row = createRow("a", "A", {}, { milestoneRow: "ms", parent: { row: "p" }, labels: ["bug"] });
    const next = effectiveRow(
      row,
      { milestone: { number: 2, title: "M2" }, parent: { issue: 3 }, labels: ["docs"], body: "Text", type: null },
      null,
    );
    expect(next.kind === "create_issue" && next.fields).toMatchObject({
      milestone: { number: 2, title: "M2" },
      parent: { issue: 3 },
      labels: ["docs"],
      body: "Text",
    });
    expect(next.kind === "create_issue" && next.fields.milestoneRow).toBeUndefined();
  });

  it("MPV-FR-EDDV, MPV-FR-FUQG: an edited parent blocks the row while the parent row waits, and an edit back unblocks it", () => {
    const p = proposal([createRow("p", "Parent"), createRow("c", "Child")]);
    const draft = { parent: { row: "p" } };
    const view = effectiveProposal(p, (key) => (key === "c" ? draft : undefined), () => null);
    expect(view.rows[1].blockedBy).toEqual({ rowKey: "p", reason: "waiting", on: "parent" });
    expect(rowStatus(view.rows[1], false)).toBe("pending");
    const rejected = proposal([createRow("p", "Parent", { state: "rejected" }), createRow("c", "Child")]);
    const again = effectiveProposal(rejected, (key) => (key === "c" ? draft : undefined), () => null);
    expect(again.rows[1].blockedBy?.reason).toBe("rejected");
    expect(effectiveProposal(p, () => undefined, () => null)).toBe(p);
  });

  it("MPV-FR-EDDV: an edit of a draft changes its name and its prompt", () => {
    const next = effectiveRow(draftRow("d", "D", "P"), { name: "N", prompt: "Q" }, null);
    expect(next.kind === "new_draft" && next.fields).toEqual({ name: "N", body: "Q" });
  });
});
