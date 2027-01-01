import { describe, expect, it } from "vitest";

import { paginate, type BlockKind, type FlowBlock } from "./paginate";

/** A page with room for 10 lines of 10 pixels, and 50 pixels between pages. */
const SIZE = { text: 100, pitch: 150 };

type Spec = [kind: BlockKind, height: number, extra?: Partial<FlowBlock>];

/** Blocks one below the other, each line 10 pixels tall. */
function flow(specs: readonly Spec[]): FlowBlock[] {
  let top = 0;
  return specs.map(([kind, height, extra]) => {
    const start = top;
    top += height;
    const lines = kind === "text" || kind === "code" ? height / 10 : 0;
    return {
      kind,
      top: start,
      bottom: top,
      lineBottoms: lines
        ? () => Array.from({ length: lines }, (_, i) => start + (i + 1) * 10)
        : undefined,
      ...extra,
    };
  });
}

const heading: Partial<FlowBlock> = { keepNext: true };

describe("paginate", () => {
  it.each<[name: string, specs: Spec[], starts: string[], pages: number]>([
    // Each start is "block.line@page"; line 0 is the whole block.
    ["PGV-FR-IQWV: an empty document is one page", [], [], 1],
    ["PGV-FR-HVRC: text that fills a page exactly stays on it", [["text", 100]], [], 1],
    ["PGV-FR-UPXM: a paragraph breaks between two lines", [["text", 60], ["text", 80]], ["1.4@1"], 2],
    ["PGV-FR-UPXM: two lines stay before a break", [["text", 90], ["text", 50]], ["1.0@1"], 2],
    ["PGV-FR-UPXM: two lines stay after a break", [["text", 60], ["text", 50]], ["1.3@1"], 2],
    ["PGV-FR-UPXM: a paragraph of three lines moves as a whole", [["text", 80], ["text", 30]], ["1.0@1"], 2],
    ["PGV-FR-UPXM: a code block breaks after one line", [["text", 90], ["code", 50]], ["1.1@1"], 2],
    ["PGV-FR-UPXM: a paragraph of many pages breaks on each", [["text", 250]], ["0.10@1", "0.20@2"], 3],
    ["PGV-FR-LGZW: a row moves as a whole", [["solid", 60], ["solid", 30], ["solid", 30]], ["2.0@1"], 2],
    ["PGV-FR-SAQK: a heading goes with the block after it", [["text", 70], ["text", 20, heading], ["solid", 30]], ["1.0@1"], 2],
    ["PGV-FR-SAQK: two headings go together", [["text", 50], ["text", 20, heading], ["text", 20, heading], ["solid", 30]], ["1.0@1"], 2],
    ["PGV-FR-SAQK: a heading stays when the next block can start below it", [["text", 50], ["text", 20, heading], ["text", 60]], ["2.3@1"], 2],
    ["PGV-FR-SAQK: a heading at the top of a page stays there", [["text", 20, heading], ["solid", 90]], ["1.0@1"], 2],
    ["PGV-FR-CTYB: a block taller than a page starts a page and runs on", [["text", 20], ["solid", 180], ["text", 20]], ["1.0@1", "2.0@3"], 4],
    ["PGV-FR-CTYB: the last block can run on", [["solid", 180]], [], 2],
    ["PGV-FR-XDIF: V1 ends its page", [["text", 20], ["pageBreak", 0], ["text", 20]], ["2.0@1"], 2],
    ["PGV-FR-XDIF: each of two V1 breaks ends a page", [["text", 20], ["pageBreak", 0], ["pageBreak", 0], ["text", 20]], ["2.0@1", "3.0@2"], 3],
    ["PGV-FR-XDIF: V1 at the start makes no page", [["space", 30], ["pageBreak", 0], ["text", 20]], [], 1],
    ["PGV-FR-XDIF: V1 at the end makes no page", [["text", 20], ["pageBreak", 0], ["space", 30]], [], 1],
    ["PGV-FR-XDIF: V1 after a block that runs on", [["solid", 180], ["pageBreak", 0], ["text", 20]], ["2.0@2"], 3],
    ["PGV-FR-HVRC: the space between lines hangs below the last line", [["text", 60], ["text", 50, { hang: 10 }]], [], 1],
    ["PGV-FR-HVRC: the box of a code block keeps its space", [["code", 200, { hang: -3 }]], ["0.9@1", "0.18@2"], 3],
  ])("%s", (_name, specs, starts, pages) => {
    const result = paginate(flow(specs), SIZE);
    expect(result.breaks.map((at) => `${at.block}.${at.line}@${at.page}`)).toEqual(starts);
    expect(result.pages).toBe(pages);
  });

  it("PGV-FR-HVRC: a page starts at the text, and not at the space above it", () => {
    const blocks = flow([["text", 90], ["solid", 30]]);
    blocks[1].top += 15;
    blocks[1].bottom += 15;
    expect(paginate(blocks, SIZE).breaks).toEqual([{ block: 1, line: 0, at: 105, page: 1 }]);
  });
});
