import { describe, expect, it } from "vitest";

import cases from "./hldLinks.cases.json";
import { hldMark, linksPart, refsOf } from "./hldLinks";

describe("the link entries of a ticket", () => {
  it.each(cases.entries)("HLI-FR-BTMZ: reads $entry", ({ entry, ids, name }) => {
    expect(refsOf(entry)).toEqual({ name, ids });
  });

  it("CRA-FR-VKDE: the HLD mark holds the requirement IDs alone, once", () => {
    expect(hldMark(["Export: TF-1", "TF-1, TF-2", "Replay"])).toBe("TF-1, TF-2");
    expect(hldMark(["Replay"])).toBe("");
  });

  it("HLI-FR-DNWK: a part is linked with no regard to case, emphasis, and a final period", () => {
    expect(linksPart(["**Self-service  refunds**."], "self-service refunds")).toBe(true);
    expect(linksPart(["Export: TF-1"], "Replay")).toBe(false);
  });
});
