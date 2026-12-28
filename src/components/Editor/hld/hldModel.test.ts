/**
 * The pure model of the HLD editor (`HLE-hld-editor.md`).
 */
import { describe, expect, it } from "vitest";

import { factoryState, gaps, hldIndex, item } from "../../../test/factoryFixtures";
import {
  analyzeDraft,
  citedNote,
  decomposeDraft,
  duplicatesOf,
  featureAt,
  featureDot,
  featureRanges,
  gapBadges,
  hunkOffset,
  isSpecified,
  hunksByFeature,
  lineOf,
  outlineOf,
  titledLineAt,
  unplannedCount,
  type HunkPlace,
} from "./hldModel";

const HLD = [
  "# HLD",
  "",
  "### Factory",
  "",
  "- **FA-1 Capture.** The card is captured.",
  "  - It is tokenized.",
  "- **FA-2 Payouts.** Funds reach the merchant.",
  "",
  "Text after the list.",
  "",
  "#### FA-3 Alerts",
  "",
  "An alert is sent.",
  "",
  "##### Detail",
  "",
  "Still FA-3.",
  "",
  "### Risk",
  "",
  "```",
  "- **FA-9 Fenced.** Never a feature.",
  "```",
].join("\n");
const IDS = new Set(["FA-1", "FA-2", "FA-3", "FA-9"]);

const hunk = (id: string, over: Partial<HunkPlace> = {}): HunkPlace => ({
  id,
  state: "pending",
  before: "",
  lead: "",
  hint: 0,
  lost: false,
  ...over,
});

describe("featureRanges", () => {
  it("HLE-FR-PNUW, HLI-FR-MJIS: a list feature runs to the next item; a heading feature to the next heading of its level or higher", () => {
    const ranges = featureRanges(HLD, IDS);
    expect(ranges.map((r) => r.id)).toEqual(["FA-1", "FA-2", "FA-3"]);
    const text = (id: string) => {
      const r = ranges.find((x) => x.id === id)!;
      return HLD.slice(r.start, r.end);
    };
    expect(text("FA-1")).toContain("It is tokenized.");
    expect(text("FA-1")).not.toContain("FA-2");
    expect(text("FA-2")).not.toContain("Text after the list.");
    expect(text("FA-3")).toContain("Still FA-3.");
    expect(text("FA-3")).not.toContain("### Risk");
  });

  it("HLE-FR-PNUW: the caret offset names the feature that holds it, or none", () => {
    const ranges = featureRanges(HLD, IDS);
    expect(featureAt(ranges, HLD.indexOf("It is tokenized"))).toBe("FA-1");
    expect(featureAt(ranges, HLD.indexOf("Still FA-3"))).toBe("FA-3");
    expect(featureAt(ranges, HLD.indexOf("Text after the list"))).toBeNull();
    expect(featureAt(ranges, 0)).toBeNull();
    expect(lineOf(HLD, HLD.indexOf("FA-2"))).toBe(7);
  });
});

describe("hunks", () => {
  it("HLE-FR-NYCS: each pending hunk counts for the feature whose text it changes; decided and lost hunks do not count", () => {
    const ranges = featureRanges(HLD, IDS);
    const map = hunksByFeature(HLD, ranges, [
      hunk("h1", { before: "Funds reach the merchant." }),
      hunk("h2", { lead: "An alert is sent.", hint: HLD.indexOf("An alert") }),
      hunk("h3", { before: "The card is captured.", state: "discussing" }),
      hunk("h4", { before: "Funds reach the merchant.", state: "accepted" }),
      hunk("h5", { before: "Funds reach the merchant.", lost: true }),
    ]);
    expect(map.get("FA-2")).toEqual(["h1"]);
    expect(map.get("FA-3")).toEqual(["h2"]);
    expect(map.get("FA-1")).toEqual(["h3"]);
  });

  it("HLE-FR-NYCS: a hunk whose text is gone falls back to its hint", () => {
    expect(hunkOffset("abc", hunk("x", { before: "zzz", hint: 2 }))).toBe(2);
    expect(hunkOffset("abc", hunk("x", { hint: 99 }))).toBe(3);
  });
});

describe("hidden IDs and titled lines", () => {
  const DOC = [
    "### FA: Factory",
    "",
    "- **Capture.** <!-- id: FA-1 --> The card is captured.",
    "  - **Rule.** A nested point.",
    "- **Refunds.** The money goes back.",
    "",
    "  A second paragraph.",
    "",
    "Loose text.",
    "",
    "#### Alerts <!-- id: FA-3 -->",
    "",
    "An alert is sent.",
    "",
    "#### Reports",
    "",
    "A report is made.",
  ].join("\n");
  const ids = new Set(["FA-1", "FA-3"]);
  const at = (text: string) => DOC.indexOf(text);

  it("HLE-FR-TQZX, HLI-FR-PRNP: a feature with a hidden ID has a range", () => {
    expect(featureRanges(DOC, ids).map((r) => r.id)).toEqual(["FA-1", "FA-3"]);
    expect(featureAt(featureRanges(DOC, ids), at("nested point"))).toBe("FA-1");
    expect(featureAt(featureRanges(DOC, ids), at("money"))).toBeNull();
  });

  it.each([
    ["a list item", "money", 5, "Refunds"],
    ["a later paragraph of the item", "second", 5, "Refunds"],
    ["a heading with no feature in it", "report is", 15, "Reports"],
    ["text under a capability", "Loose", null, null],
  ])("HLE-FR-KWVJ: %s", (_name, text, line, title) => {
    const found = titledLineAt(DOC, at(text), ids);
    expect(found && [found.line, found.title]).toEqual(line === null ? null : [line, title]);
  });
});

describe("outline", () => {
  it("HLE-FR-RVOZ: live where a citing item runs, ok where an approved item cites it, none otherwise", () => {
    const state = factoryState({
      items: [
        item("a", "task", { hld: ["L-1"], status: "running" }),
        item("b", "feature", { hld: ["OK-1"], approval: "approved" }),
        item("c", "feature", { hld: ["P-1"], approval: "proposed" }),
      ],
    });
    expect(featureDot(state, "L-1")).toBe("live");
    expect(featureDot(state, "OK-1")).toBe("ok");
    expect(featureDot(state, "P-1")).toBeNull();
    expect(featureDot(null, "OK-1")).toBeNull();
  });

  it("HLE-FR-RVOZ: the gap badges come from load_hld_gaps", () => {
    expect(gapBadges(gaps(), "FA-3")).toEqual(["no plan"]);
    expect(gapBadges(gaps(), "SV-1")).toEqual(["changed"]);
    expect(gapBadges(gaps(), "FA-1")).toEqual([]);
    expect(gapBadges(null, "FA-3")).toEqual([]);
    // A specified feature is no gap.
    const specified = { ...gaps(), unplanned: [], specified: ["FA-3"] };
    expect(gapBadges(specified, "FA-3")).toEqual([]);
    expect(isSpecified(specified, "FA-3")).toBe(true);
    expect(isSpecified(null, "FA-3")).toBe(false);
  });

  it("HLE-FR-WXMB, HLE-FR-ESMW: capabilities in file order; with the Gaps filter only the features with a badge, and their capabilities", () => {
    const file = {
      path: "docs/HLD.md",
      component: null,
      missing: false,
      features: [
        { id: "A-1", title: "One", capability: "Core", line: 1, textHash: "" },
        { id: "A-2", title: "Two", capability: "Core", line: 2, textHash: "" },
        { id: "B-1", title: "Three", capability: "Risk", line: 3, textHash: "" },
      ],
    };
    const g = { ...gaps(), unplanned: ["B-1"], specified: ["A-1"], changedSincePlanned: [] };
    expect(outlineOf(file, g, false).map((c) => [c.name, c.features.map((f) => f.id)])).toEqual([
      ["Core", ["A-1", "A-2"]],
      ["Risk", ["B-1"]],
    ]);
    expect(outlineOf(file, g, true).map((c) => [c.name, c.features.map((f) => f.id)])).toEqual([["Risk", ["B-1"]]]);
  });

  it("HLE-FR-NKEA: each copy of a duplicated ID names the other places", () => {
    const index = hldIndex();
    index.duplicates = [{ id: "FA-1", path: "server/HLD.md", line: 7 }];
    expect(duplicatesOf(index, "FA-1", "docs/HLD.md", 3)).toEqual(["server/HLD.md:7"]);
    expect(duplicatesOf(index, "FA-1", "server/HLD.md", 7)).toEqual(["docs/HLD.md:3"]);
    expect(duplicatesOf(index, "FA-2", "docs/HLD.md", 9)).toEqual([]);
  });

  it("HLE-FR-MJHZ: the count of the unplanned features", () => {
    expect(unplannedCount(gaps())).toBe(1);
    expect(unplannedCount(null)).toBe(0);
  });
});

describe("texts", () => {
  it("HLE-FR-BUSC: the chip line names the count of the citing plan items; none where no item cites the feature", () => {
    const state = factoryState();
    expect(citedNote(state, "FA-1")).toBe("3 plan items cite FA-1. After you accept, they show as changed since planned.");
    expect(citedNote(state, "SV-1")).toBe("2 plan items cite SV-1. After you accept, they show as changed since planned.");
    expect(citedNote(state, "FA-3")).toBeNull();
    expect(citedNote(state, null)).toBeNull();
  });

  it("HLE-FR-RKBB: the draft names the selected features and the file", () => {
    expect(decomposeDraft(["FA-3"], "docs/HLD.md")).toBe("Propose the roadmap items for FA-3 of HLD.md.");
    expect(decomposeDraft([], "docs/HLD.md")).toContain("that are not planned");
  });

  it("HLE-FR-UDGS: the draft asks for a gap analysis of the selected feature, or of the file", () => {
    expect(analyzeDraft("FA-3", "docs/HLD.md")).toBe("Make a gap analysis of FA-3 of HLD.md against the specifications and the plan.");
    expect(analyzeDraft(null, "docs/HLD.md")).toBe("Make a gap analysis of HLD.md against the specifications and the plan.");
  });
});
