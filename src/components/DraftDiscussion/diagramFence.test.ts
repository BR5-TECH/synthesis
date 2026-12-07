/**
 * DCR-FR-JKVA / DCR-FR-ESIY: the source of the diagram in the fence text of a
 * diagram hunk.
 */
import { describe, expect, it } from "vitest";

import { diagramChangeOf, diagramFenceOf, diagramSourceOf } from "./diagramFence";

describe("diagramSourceOf", () => {
  it("DCR-FR-JKVA: reads the source between backtick fences", () => {
    expect(diagramSourceOf("```mermaid\nflowchart TD\n  A --> B\n```")).toBe(
      "flowchart TD\n  A --> B",
    );
  });

  it("DCR-FR-JKVA: reads the source between tilde fences", () => {
    expect(diagramSourceOf("~~~mermaid\nflowchart TD\n  A --> B\n~~~")).toBe(
      "flowchart TD\n  A --> B",
    );
  });

  it("DCR-FR-JKVA: removes the fence indent from each line of the source", () => {
    const text = "  ```mermaid\n  flowchart TD\n    A --> B\n  ```";
    expect(diagramSourceOf(text)).toBe("flowchart TD\n  A --> B");
  });

  it("DCR-FR-JKVA: keeps the source of a fence that has no closing fence", () => {
    expect(diagramSourceOf("```mermaid\nflowchart TD\n  A --> B")).toBe("flowchart TD\n  A --> B");
  });

  it("DCR-FR-JKVA: reads CRLF line breaks as one line break each", () => {
    expect(diagramSourceOf("```mermaid\r\nflowchart TD\r\n  A --> B\r\n```\r\n")).toBe(
      "flowchart TD\n  A --> B",
    );
  });

  it("DCR-FR-JKVA: drops the line breaks that follow the fence of a removal", () => {
    expect(diagramSourceOf("```mermaid\nflowchart TD\n```\n\n")).toBe("flowchart TD");
    expect(diagramSourceOf("```mermaid\nflowchart TD\n```\n")).toBe("flowchart TD");
  });

  it("DCR-FR-JKVA: reads the fence of an addition that starts with blank lines", () => {
    expect(diagramSourceOf("\n\n```mermaid\nflowchart TD\n```")).toBe("flowchart TD");
  });

  it("DCR-FR-JKVA: keeps a blank line inside the source and a longer fence", () => {
    expect(diagramSourceOf("````mermaid\nflowchart TD\n\n  A --> B\n````")).toBe(
      "flowchart TD\n\n  A --> B",
    );
  });

  it("DCR-FR-JKVA: a closing fence shorter than the opening one is source", () => {
    expect(diagramSourceOf("````mermaid\nflowchart TD\n```")).toBe("flowchart TD\n```");
  });

  it("DCR-FR-JKVA: an empty fence has an empty source", () => {
    expect(diagramSourceOf("```mermaid\n```")).toBe("");
  });

  it("DCR-FR-JKVA: a text that is not the fence of a Mermaid diagram has no source", () => {
    expect(diagramSourceOf("")).toBeNull();
    expect(diagramSourceOf(null)).toBeNull();
    expect(diagramSourceOf("plain text")).toBeNull();
    expect(diagramSourceOf("```js\nlet a = 1;\n```")).toBeNull();
    expect(diagramSourceOf("```mermaidish\nA\n```")).toBeNull();
    expect(diagramSourceOf("```calmer\n{}\n```")).toBeNull();
  });
});

describe("diagramFenceOf", () => {
  it("DCP-FR-QRVD, DCP-FR-HXNP: reads the kind of a Mermaid fence and of a CALM fence, without regard to case", () => {
    expect(diagramFenceOf("```mermaid\nflowchart TD\n```")).toEqual({
      kind: "mermaid",
      source: "flowchart TD",
    });
    expect(diagramFenceOf('```calm\n{"nodes": []}\n```')).toEqual({
      kind: "calm",
      source: '{"nodes": []}',
    });
    expect(diagramFenceOf('~~~CALM\n{"nodes": []}\n~~~')?.kind).toBe("calm");
  });
});

describe("diagramChangeOf", () => {
  const CALM_OLD = '```calm\n{"nodes": []}\n```';
  const CALM_NEW = '```calm\n{"nodes": [{"unique-id": "a"}]}\n```';

  it("DCR-FR-JKVA, DCR-FR-XNPE: a change of a CALM fence keeps its kind and both sources", () => {
    expect(diagramChangeOf({ kind: "replace", before: CALM_OLD, after: CALM_NEW })).toEqual({
      kind: "calm",
      oldSource: '{"nodes": []}',
      newSource: '{"nodes": [{"unique-id": "a"}]}',
    });
  });

  it("DCR-FR-JKVA: an addition takes the kind of its new fence, and a removal the kind of its old one", () => {
    expect(diagramChangeOf({ kind: "add", before: null, after: `\n\n${CALM_NEW}` })).toMatchObject({
      kind: "calm",
      oldSource: null,
    });
    expect(diagramChangeOf({ kind: "del", before: CALM_OLD, after: null })).toMatchObject({
      kind: "calm",
      newSource: null,
    });
    expect(diagramChangeOf({ kind: "del", before: "```mermaid\nA\n```" }).kind).toBe("mermaid");
  });

  it("PCP-FR-BPII: a change with no fence on either side is the whole of an Architecture file", () => {
    const before = '{"nodes": []}\n';
    const after = '{"nodes": [{"unique-id": "a"}]}\n';
    expect(diagramChangeOf({ kind: "replace", before, after })).toEqual({
      kind: "calm",
      oldSource: before,
      newSource: after,
    });
  });
});
