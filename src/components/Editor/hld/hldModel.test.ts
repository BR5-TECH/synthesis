/**
 * The pure model of the HLD editor (`HLE-hld-editor.md`): the hunk note, the
 * names of parts, the groups of the Gaps view, and the drafts.
 */
import { describe, expect, it } from "vitest";

import { gaps, hldIndex } from "../../../test/factoryFixtures";
import { DECIDED_GROUP, gapCount, gapGroups } from "./gapsModel";
import {
  analyzeDraft,
  decomposeDraft,
  findPart,
  hunkOffset,
  linkNote,
  partRanges,
  sourceCandidates,
  type HunkPlace,
} from "./hldModel";

const SOURCE = [
  "- **FA-1 Capture.** The card is captured.",
  "- **FA-2 Payouts.** Funds reach the merchant.",
  "- **FA-3 Alerts.** An alert is sent.",
].join("\n");

const hunk = (over: Partial<HunkPlace> = {}): HunkPlace => ({
  id: "h",
  state: "pending",
  before: "",
  lead: "",
  hint: 0,
  lost: false,
  ...over,
});

describe("the hunk note", () => {
  const ranges = partRanges(sourceCandidates(SOURCE), hldIndex().files[0].parts);
  const linked = {
    ...gaps(),
    linked: [
      { featureId: "FA-1", itemIds: ["f1", "t1"] },
      { featureId: "FA-2", itemIds: ["f3"] },
    ],
  };

  it.each([
    ["two items", { before: "captured" }, "2 plan items link FA-1. After you accept, they show as changed."],
    ["one item", { before: "Funds" }, "1 plan item links FA-2. After you accept, it shows as changed."],
    ["a discussed hunk", { before: "Funds", state: "discussing" }, "1 plan item links FA-2. After you accept, it shows as changed."],
    ["a part with no link", { before: "An alert" }, null],
    ["a decided hunk", { before: "Funds", state: "accepted" }, null],
    ["a lost hunk", { before: "Funds", lost: true }, null],
  ])("HLE-FR-BUSC: %s", (_name, over, note) => {
    expect(linkNote(SOURCE, ranges, linked, hunk(over))).toBe(note);
  });

  it("HLE-FR-BUSC: a hunk whose text is gone falls back to its hint", () => {
    expect(hunkOffset("abc", hunk({ before: "zzz", hint: 2 }))).toBe(2);
    expect(hunkOffset("abc", hunk({ hint: 99 }))).toBe(3);
  });
});

describe("names", () => {
  it.each([
    ["the name", "fa-1.", "FA-1"],
    ["a title that one part has", "**Refund  API**", "SV-1"],
    ["no part", "Gone", null],
  ])("HLE-FR-HCWD: %s", (_name, name, key) => {
    expect(findPart(hldIndex(), name)?.part.key ?? null).toBe(key);
  });

  it("HLE-FR-ZNFJ, HLI-FR-DNWK: a decision stored as a section and a title that is unique now finds its part", () => {
    const index = hldIndex();
    index.files[0].parts.push({ key: "Export", kind: "feature", requirementId: null, title: "Export", section: "Views", line: 20, level: null, textHash: "h9", tickets: [] });
    expect(findPart(index, "views > **Export**.")?.part.key).toBe("Export");
    const data = { ...gaps(), decisions: [{ part: "Views > Export", decision: "no_ticket" as const }] };
    const decided = gapGroups(data, index, (id) => id).find((g) => g.title === DECIDED_GROUP);
    expect(decided?.rows.map((r) => [r.name, r.offers, r.target?.key])).toEqual([["Views > Export", "remove_decision", "Export"]]);
  });
});

describe("the Gaps view", () => {
  it("HLE-FR-QMTB, HLE-FR-ESMW: the groups hold the whole analysis, leave out an empty one, and count their rows", () => {
    const index = { ...hldIndex(), duplicates: [{ id: "FA-1", path: "server/HLD.md", line: 7 }] };
    const groups = gapGroups(
      {
        ...gaps(),
        unknownCitations: [{ featureId: "Old name", itemIds: ["f1"] }],
        missingDecisions: ["Old name", "Gone", "FA-2"],
        findings: [{ kind: "partial", part: "FA-2", ticket: "t4", text: "No retry." }],
        changedSections: ["Risk"],
      },
      index,
      (id) => `name of ${id}`,
    );
    expect(groups.map((g) => [g.title, g.rows.map((r) => [r.name, r.details, r.offers, r.target?.key ?? null])])).toEqual([
      ["No ticket", [["FA-3", [], "no_ticket", "FA-3"]]],
      ["Changed", [["SV-1", ["name of f2"], null, "SV-1"]]],
      [
        "Not in the HLD",
        [
          ["Old name", ["name of f1"], "remove_decision", null],
          ["Gone", [], "remove_decision", null],
        ],
      ],
      ["From the last check", [["FA-2", ["Partial: No retry.", "name of t4"], null, "FA-2"]]],
      ["Sections changed since the check", [["Risk", [], null, null]]],
      ["Duplicate IDs", [["FA-1", ["docs/HLD.md:3", "server/HLD.md:7"], null, "FA-1"]]],
    ]);
    expect(gapCount(groups)).toBe(7);
  });

  it("HLE-FR-QMTB: no analysis gives no group", () => {
    expect(gapGroups(null, hldIndex(), (id) => id)).toEqual([]);
  });
});

describe("drafts", () => {
  it.each([
    ["HLE-FR-RKBB: a selected part", decomposeDraft("FA-3", "docs/HLD.md"), "Propose the roadmap items for FA-3 of HLD.md."],
    ["HLE-FR-RKBB: no selection", decomposeDraft(null, "docs/HLD.md"), "Propose the roadmap items for the gaps of HLD.md."],
    ["HLE-FR-UDGS: a selected part", analyzeDraft("FA-3", "docs/HLD.md"), "Make a gap analysis of FA-3 of HLD.md against the specifications and the plan."],
    ["HLE-FR-UDGS: the file", analyzeDraft(null, "docs/HLD.md"), "Make a gap analysis of HLD.md against the specifications and the plan."],
  ])("%s", (_name, draft, text) => {
    expect(draft).toBe(text);
  });
});
