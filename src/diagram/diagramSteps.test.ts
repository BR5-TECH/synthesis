import { describe, expect, it } from "vitest";

import { diagramStepCounts, stepCountWords, stepsOf } from "./diagramSteps";
import { mermaidTitle, readFlowchart } from "./flowchartSource";

const fence = (body: string, language = "mermaid") => `\`\`\`${language}\n${body}\n\`\`\`\n`;
const BASE = "flowchart TD\n  a[Ask] --> b{Paid?}\n  b -->|yes| c[Refund]";

describe("the steps that a diagram edit changes", () => {
  it.each([
    ["the same steps", BASE, "0 0 0"],
    ["a new step and the step it hangs on", `${BASE}\n  c --> d[Tell the shop]`, "1 1 0"],
    ["a label", BASE.replace("[Refund]", "[Refund a part]"), "0 1 0"],
    ["a shape", BASE.replace("c[Refund]", "c(Refund)"), "0 1 0"],
    ["a label of an edge", BASE.replace("|yes|", "|no|"), "0 2 0"],
    ["a line of an edge", BASE.replace("a[Ask] -->", "a[Ask] -.->"), "0 2 0"],
    ["a step that went", "flowchart TD\n  a[Ask] --> b{Paid?}", "0 1 1"],
    ["a new id for each step", "flowchart TD\n  x[Ask] --> y{Paid?}\n  y -->|yes| z[Refund]", "3 0 3"],
    // The order of the lines, the direction, the length of a link, and a style change no step.
    ["another form of the same", "graph LR;\nb -- yes --> c[Refund]; a[Ask] ---> b{Paid?}\nstyle a fill:#fff", "0 0 0"],
  ])("DCR-FR-GNJA: %s", (_name, after, expected) => {
    const counts = diagramStepCounts(fence(BASE), fence(after));
    expect(counts && `${counts.added} ${counts.changed} ${counts.removed}`).toBe(expected);
  });

  it.each([
    ["another Mermaid kind", fence("sequenceDiagram\n  A->>B: hi"), fence("sequenceDiagram\n  A->>B: ho")],
    ["a source with an unknown form", fence(BASE), fence("flowchart TD\n  a[Ask --> b")],
    ["an addition", null, fence(BASE)],
    ["a removal", fence(BASE), null],
    ["CALM that is not JSON", fence("{", "calm"), fence("{}", "calm")],
  ])("DCR-FR-ICVH: %s gives no counts", (_name, before, after) => {
    expect(diagramStepCounts(before, after)).toBeNull();
  });

  it("DCR-FR-GNJA: a CALM step is a node by its unique-id, in a fence and in an Architecture file", () => {
    const node = (id: string, name = id) => ({ "unique-id": id, "node-type": "service", name, description: "d" });
    const link = (id: string) => ({
      "unique-id": id,
      "relationship-type": { connects: { source: { node: "api" }, destination: { node: "db" } } },
    });
    const doc = (nodes: object[], relationships: object[]) => JSON.stringify({ nodes, relationships });
    // `db` keeps its edge under another relationship id, so it did not change.
    const before = doc([node("api"), node("db"), node("old")], [link("r1")]);
    const after = doc([node("api", "API"), node("db"), node("queue")], [link("r2")]);
    const expected = { added: 1, changed: 1, removed: 1 };
    expect(diagramStepCounts(before, after)).toEqual(expected);
    expect(diagramStepCounts(fence(before, "calm"), fence(after, "calm"))).toEqual(expected);
  });

  it.each([
    [{ added: 2, changed: 3, removed: 0 }, "2 steps new, 3 changed"],
    [{ added: 0, changed: 1, removed: 1 }, "1 step changed, 1 removed"],
    [{ added: 0, changed: 0, removed: 2 }, "2 steps removed"],
    [{ added: 0, changed: 0, removed: 0 }, "Diagram edit"],
    [null, "Diagram edit"],
  ])("DCR-FR-KDBG, DCR-FR-ICVH: %j reads %s", (counts, words) => {
    expect(stepCountWords(counts)).toBe(words);
  });
});

describe("the source of a flowchart", () => {
  it("DCR-FR-GNJA: reads the forms of a step and of a link", () => {
    const chart = readFlowchart(
      [
        "---",
        "title: Refunds",
        "---",
        "%%{init: {'theme':'base'}}%%",
        "flowchart LR",
        "  %% a comment",
        '  s([Start]) & s2(("Two<br/>lines")) ==> step-1["Check (the) amount"]:::hot',
        "  subgraph money [Money]",
        "    direction TB",
        "    step-1 -. maybe .-> db[(Ledger)] --o e1((End))",
        "  end",
        "  money --> note>Look]",
        '  note l1@--> db@{ shape: cyl, label: "The ledger" }',
        "  l1@{ animate: true }",
        "  classDef hot fill:#f00",
        "  click db call show()",
      ].join("\n"),
    );
    expect([...(chart?.nodes.values() ?? [])].map((n) => `${n.id}|${n.label}|${n.shape}`)).toEqual([
      "s|Start|stadium",
      "s2|Two lines|circle",
      "step-1|Check (the) amount|square",
      "db|The ledger|cyl",
      "e1|End|circle",
      "note|Look|flag",
    ]);
    expect(chart?.edges.map((e) => `${e.from} ${e.link} ${e.to} ${e.label}`.trim())).toEqual([
      "s => step-1",
      "s2 => step-1",
      "step-1 .> db maybe",
      "db -o e1",
      "money -> note",
      "note -> db",
    ]);
  });

  it("DCR-FR-JGBZ: a step with no text is named by its id, and a title is read", () => {
    expect(stepsOf("mermaid", "graph TD\n  a --> b")?.get("b")).toMatchObject({ id: "b", label: "b" });
    expect(mermaidTitle("---\ntitle: Refund steps\n---\nflowchart TD\n a")).toBe("Refund steps");
    expect(mermaidTitle("flowchart TD\n a")).toBeNull();
  });
});
