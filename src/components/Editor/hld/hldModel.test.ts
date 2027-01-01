/**
 * The pure model of the HLD editor (`HLE-hld-editor.md`): the hunk note and
 * the names of parts.
 */
import { describe, expect, it } from "vitest";

import { gaps, hldIndex } from "../../../test/factoryFixtures";
import {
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
  ])("HPN-FR-HCWD: %s", (_name, name, key) => {
    expect(findPart(hldIndex(), name)?.part.key ?? null).toBe(key);
  });

});
