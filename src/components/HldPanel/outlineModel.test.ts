/** The rows, the names, the filter, and the marked heading of the HLD outline (`HPN-hld-panel.md`). */
import { describe, expect, it } from "vitest";

import type { HldFile, HldPart } from "../../types";
import type { OutlineEntry } from "../Editor/outline";
import { bufferRows, filteredRows, hldDocuments, idAndText, markedRow, needleOf, type HeadingRow } from "./outlineModel";

const section = (title: string, level: number | null, requirementId: string | null = null): HldPart => ({
  key: requirementId ?? title,
  kind: requirementId ? "requirement" : "section",
  requirementId,
  title,
  section: null,
  line: 1,
  level,
  textHash: "h",
  tickets: [],
});
const file = (path: string, parts: HldPart[]): HldFile => ({ path, component: null, missing: false, parts });
const entry = (level: OutlineEntry["level"], text: string, offset: number): OutlineEntry => ({ level, text, target: { kind: "source", offset } });
const row = (level: number, text: string): HeadingRow => ({ level, text, part: text, entry: null });

describe("names of the documents", () => {
  it("HPN-FR-XROK, HPN-FR-WXMB: the first level 1 heading names a document, else its file name, and equal names are told apart", () => {
    const docs = hldDocuments(
      [
        file("docs/HLD.md", [section("Scope", 2), section("**Payments** HLD", 1), section("Other", 1), section("Refund API", 2, "SV-1"), section("Capture", null, "FA-1")]),
        file("a/HLD.md", [section("Ledger", 2)]),
        file("b/HLD.md", []),
      ],
      null,
    );
    expect(docs.map((d) => [d.name, d.ambiguous])).toEqual([["Payments HLD", false], ["HLD.md", true], ["HLD.md", true]]);
    expect(docs[0].rows.map((r) => r.text)).toEqual(["Scope", "Payments HLD", "Other", "SV-1 Refund API"]);
    expect(idAndText("SV-1 Refund API")).toEqual({ id: "SV-1", rest: " Refund API" });
    expect(idAndText("Scope")).toEqual({ id: null, rest: "Scope" });
    expect(docs[0].title).toBe(docs[0].rows[1]);
  });

  it("HPN-FR-WXMB: the buffer of the active tab replaces the headings of the index, and a heading with no text is not listed", () => {
    const rows = bufferRows([entry(1, "New name", 0), entry(2, " ", 12), entry(2, "FA-1 Capture", 20)], [{ key: "FA-1", start: 20, end: 40 }]);
    expect(rows.map((r) => [r.level, r.text, r.part])).toEqual([[1, "New name", null], [2, "FA-1 Capture", "FA-1"]]);
    const files = [file("docs/HLD.md", [section("Old name", 1)]), file("b/HLD.md", [section("B", 1)])];
    expect(hldDocuments(files, { path: "docs/HLD.md", rows }).map((d) => d.name)).toEqual(["New name", "B"]);
  });
});

describe("the filter", () => {
  const rows = [row(2, "Capabilities"), row(3, "Checkout"), row(3, "Settlement"), row(4, "Settlement dates"), row(2, "Decisions"), row(3, "Settle in euros")];
  it.each([
    ["nothing", "  ", ["Capabilities", "Checkout", "Settlement", "Settlement dates", "Decisions", "Settle in euros"]],
    ["a match below others", " SETTLE", ["(Capabilities)", "Settlement", "Settlement dates", "(Decisions)", "Settle in euros"]],
    ["a parent alone", "capab", ["Capabilities"]],
    ["no match", "webhook", []],
  ])("HPN-FR-PYVQ: with %s", (_name, text, shown) => {
    expect(filteredRows(rows, needleOf(text)).map((r) => (r.muted ? `(${r.text})` : r.text))).toEqual(shown);
  });
});

describe("the marked heading", () => {
  const entries = [entry(1, "A", 0), entry(2, "B", 10), entry(2, "C", 50)];
  const ranges = [
    { key: "A", start: 0, end: 90 },
    { key: "item of B", start: 30, end: 40 },
    { key: "C", start: 50, end: 90 },
  ];
  it.each([
    ["the part of a heading", "C", "C"],
    ["a part below a heading", "item of B", "B"],
    ["no part", null, null],
    ["a part with no place", "gone", null],
  ])("HPN-FR-ZHWE: %s", (_name, selected, text) => {
    expect(markedRow(bufferRows(entries, ranges), ranges, selected)?.text ?? null).toBe(text);
  });
});
