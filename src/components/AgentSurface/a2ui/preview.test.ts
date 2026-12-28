import { describe, expect, it } from "vitest";

import { previewOf } from "./preview";

const words = (n: number) => "word ".repeat(n).trim();
const table = `| A | B |\n| --- | --- |\n${"| one | two |\n".repeat(400)}`;
const fence = `\`\`\`mermaid\nflowchart TD\n${Array.from({ length: 200 }, (_, i) => `  a${i} --> a${i + 1}`).join("\n")}\n\`\`\``;

describe("the preview of a document card", () => {
  // ASF-FR-CXJD: whole blocks, up to the one that reaches the size.
  it.each([
    ["a short text", "One.\n\nTwo.", "T", 2, false],
    ["one block longer than the size", words(400), "T", 1, false],
    ["short blocks count together", Array.from({ length: 5 }, () => words(101)).join("\n\n"), "T", 3, true],
    ["blocks after the size", `${words(400)}\n\nMore.`, "T", 1, true],
    ["a long list stays whole", `Intro.\n\n${"- item of the list\n".repeat(200)}\nMore.`, "T", 2, true],
    ["a long table stays whole", `Intro.\n\n${table}\nMore.`, "T", 2, true],
    ["a long fence stays whole", `Intro.\n\n${fence}\n\nMore.`, "T", 2, true],
    ["frontmatter goes", "---\na: 1\n---\nOne.", "T", 1, false],
    ["a first heading that repeats the title goes", "# The **Plan**\n\nOne.", "the plan ", 1, false],
    ["another first heading stays", "# Summary\n\nOne.", "The plan", 2, false],
    ["the title as a later heading stays", "One.\n\n# The plan", "The plan", 2, false],
  ])("ASF-FR-CXJD: %s", (_, source, title, count, cut) => {
    const preview = previewOf(source, title);
    expect([preview.nodes.length, preview.cut]).toEqual([count, cut]);
  });
});
