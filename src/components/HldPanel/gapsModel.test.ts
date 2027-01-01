/** The groups of the Gaps view of the HLD panel (`HPN-hld-panel.md`), and its filter. */
import { describe, expect, it } from "vitest";

import { gaps, hldIndex } from "../../test/factoryFixtures";
import { findPart } from "../Editor/hld/hldModel";
import { DECIDED_GROUP, filteredGroups, gapCount, gapGroups } from "./gapsModel";

describe("the Gaps view", () => {
  it("HPN-FR-QMTB, HPN-FR-ACCN, HPN-FR-ZNFJ, HPN-FR-ESMW: the groups hold the whole analysis, leave out an empty one, and count their rows", () => {
    const index = { ...hldIndex(), duplicates: [{ id: "FA-1", path: "server/HLD.md", line: 7 }] };
    const groups = gapGroups(
      {
        ...gaps(),
        unknownCitations: [{ featureId: "Old name", itemIds: ["f1"] }],
        missingDecisions: ["Old name", "Gone", "FA-2"],
        unplanned: ["FA-1", "FA-3"],
        findings: [
          { kind: "partial", part: "FA-2", ticket: "t4", text: "No retry." },
          { kind: "no_ticket", part: "FA-3", text: "No ticket delivers it." },
          { kind: "no_ticket", part: "A text", text: "No ticket delivers it." },
        ],
        changedSections: ["Risk"],
      },
      index,
      (id) => `name of ${id}`,
    );
    expect(groups.map((g) => [g.title, g.rows.map((r) => [r.name, r.details, r.offers, r.target?.key ?? null])])).toEqual([
      // FA-3 stands with the text of its finding, and not a second time here.
      ["No ticket", [["FA-1", [], "no_ticket", "FA-1"]]],
      ["Changed", [["SV-1", ["name of f2"], null, "SV-1"]]],
      [
        "Not in the HLD",
        [
          ["Old name", ["name of f1"], "remove_decision", null],
          ["Gone", [], "remove_decision", null],
        ],
      ],
      [
        "From the last check",
        [
          ["FA-2", ["Partial: No retry.", "name of t4"], null, "FA-2"],
          ["FA-3", ["No ticket: No ticket delivers it."], "no_ticket", "FA-3"],
          ["A text", ["No ticket: No ticket delivers it."], null, null],
        ],
      ],
      ["Sections changed since the check", [["Risk", [], null, null]]],
      ["Duplicate IDs", [["FA-1", ["docs/HLD.md:3", "server/HLD.md:7"], null, "FA-1"]]],
    ]);
    expect(gapCount(groups)).toBe(9);
  });

  it("HPN-FR-QMTB: no analysis gives no group", () => {
    expect(gapGroups(null, hldIndex(), (id) => id)).toEqual([]);
  });

  it("HPN-FR-YERB, HLI-FR-DNWK: a decision stored as a section and a title that is unique now finds its part", () => {
    const index = hldIndex();
    index.files[0].parts.push({ key: "Export", kind: "feature", requirementId: null, title: "Export", section: "Views", line: 20, level: null, textHash: "h9", tickets: [] });
    expect(findPart(index, "views > **Export**.")?.part.key).toBe("Export");
    const data = { ...gaps(), decisions: [{ part: "Views > Export", decision: "no_ticket" as const }] };
    const decided = gapGroups(data, index, (id) => id).find((g) => g.title === DECIDED_GROUP);
    expect(decided?.rows.map((r) => [r.name, r.offers, r.target?.key])).toEqual([["Views > Export", "remove_decision", "Export"]]);
  });

  it("HPN-FR-ACCN, HPN-FR-YERB: a part on the shelf offers to leave it, and a decision on the same part comes first", () => {
    const onShelf = (featureId: string) => ({ target: { kind: "hld_feature" as const, featureId }, note: null, until: null, at: "2026-12-20T09:00:00Z" });
    const data = { ...gaps(), decisions: [{ part: "FA-2", decision: "no_ticket" as const }] };
    const groups = gapGroups(data, hldIndex(), (id) => id, [onShelf("FA-1"), onShelf("FA-2")]);
    expect(groups.find((g) => g.title === DECIDED_GROUP)?.rows.map((r) => [r.name, r.details, r.offers])).toEqual([
      ["FA-2", ["No ticket needed", "On the shelf"], "remove_decision"],
      ["FA-1", ["On the shelf"], "take_off_shelf"],
    ]);
  });

  it.each([
    ["nothing typed", "", ["FA-3", "SV-1"]],
    ["a name", "fa-3", ["FA-3"]],
    ["a title", "refund", ["SV-1"]],
    ["a detail", "item f2", ["SV-1"]],
    ["the name of a document", "server design", ["SV-1"]],
    ["nothing that stands in a row", "zzz", []],
  ])("HPN-FR-FCID: the filter with %s", (_name, needle, names) => {
    const groups = gapGroups(gaps(), hldIndex(), (id) => `item ${id}`);
    const shown = filteredGroups(groups, needle, (row) => (row.target?.path === "server/HLD.md" ? "Server design" : null));
    expect(shown.flatMap((g) => g.rows.map((r) => r.name))).toEqual(names);
    // A group with no row goes away.
    expect(shown.every((g) => g.rows.length > 0)).toBe(true);
  });
});
