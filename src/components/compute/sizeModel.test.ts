import { describe, expect, it } from "vitest";

import { serverType } from "../../test/computeFixtures";
import { MOST_ROWS, NO_FILTER, rowsAt, shownRows, typeAt, type SizeFilter } from "./sizeModel";

const at = (hourly: number, offered = true, name = "fsn1") => ({ name, hourly, offered });
const types = [
  serverType("big", { cores: 32, memoryGb: 128, locations: [at(2)] }),
  serverType("gone", { locations: [at(0.001, false), at(1, true, "nbg1")] }),
  serverType("other-place", { locations: [at(0.001, true, "nbg1")] }),
  serverType("arm", { architecture: "arm64", cpu: "shared", locations: [at(0.02)] }),
  serverType("small", { cores: 2, memoryGb: 4, cpu: "burstable", locations: [at(0.01)] }),
];
const names = (rows: { type: { name: string } }[]) => rows.map(({ type }) => type.name);

describe("the list of server types", () => {
  it("RXU-FR-PKDG: has the cheapest offer first, and says where an absent type is", () => {
    const rows = rowsAt(types, "fsn1");
    expect(names(rows)).toEqual(["small", "arm", "big", "gone", "other-place"]);
    expect(rows.map(({ offered }) => offered)).toEqual([true, true, true, false, false]);
    expect(rows[3]).toMatchObject({ hourly: 0.001, elsewhere: ["nbg1"] });
    expect(rows[4]).toMatchObject({ hourly: null, elsewhere: ["nbg1"] });
  });

  it.each<[string, Partial<SizeFilter>, string, string[]]>([
    ["the name", { text: " BI" }, "", ["big"]],
    ["the processors", { cores: 4 }, "", ["arm", "big", "gone", "other-place"]],
    ["the memory", { memoryGb: 16 }, "", ["big"]],
    ["the architecture", { architecture: "arm64" }, "", ["arm"]],
    ["the kind of processors", { cpu: "burstable" }, "", ["small"]],
    ["a filter that the chosen type does not match", { cpu: "burstable" }, "big", ["big", "small"]],
  ])("RXU-FR-KZOI: filters by %s", (_, filter, chosen, expected) => {
    const { shown, others } = shownRows(rowsAt(types, "fsn1"), { ...NO_FILTER, ...filter }, chosen);
    expect(names(shown)).toEqual(expected);
    expect(others).toBe(0);
  });

  it("RXU-FR-KZOI: shows a part of a long list with the chosen type, and counts the others", () => {
    const many = Array.from({ length: MOST_ROWS + 10 }, (_, index) =>
      serverType(`t${index}`, { locations: [at(index)] }),
    );
    const rows = rowsAt(many, "fsn1");
    expect(shownRows(rows, NO_FILTER, "t0")).toMatchObject({ others: 10 });
    const { shown, others } = shownRows(rows, NO_FILTER, "t55");
    expect([shown.length, names(shown)[0], others]).toEqual([MOST_ROWS + 1, "t55", 9]);
  });

  it.each<[string, string, string, string]>([
    ["is offered", "small", "fsn1", "small"],
    ["is offered in another place alone", "other-place", "fsn1", "big"],
    ["is offered again in that place", "other-place", "nbg1", "other-place"],
    ["has no offered type of its architecture", "arm", "nbg1", "arm"],
    ["is not in the list", "text", "fsn1", "text"],
  ])("RXU-FR-SGQE: a type that %s", (_, wanted, location, expected) => {
    // The smaller type is cheaper, and it has too few processors.
    expect(typeAt(types, wanted, location)).toBe(expected);
  });
});
