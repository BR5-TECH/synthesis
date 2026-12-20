/**
 * The parts of the body of a feature (`RMP-roadmap-proposal.md` RMP-FR-BTBA,
 * RMP-FR-UUAH, RMP-FR-ZBFI): the summary, the value line, the stories with
 * their Gherkin scenarios, and the sections Qualities, Out of scope, and Open
 * questions.
 *
 * The body is Markdown. A story is a heading whose text starts with `S` and a
 * number (`### S1 Hand over`). A scenario is a `Scenario:` line of a Gherkin
 * fence. A line `Value: …`, `After: …`, or `Open HLD decision: …` gives the
 * muted line of the card. Text that follows none of these rules shows in the
 * summary or in the section that holds it, so nothing of the body is lost.
 */

/** One part of the text of a section: Markdown, or one Gherkin scenario. */
export type TextPart =
  | { kind: "markdown"; text: string }
  | { kind: "scenario"; text: string; index: number; title: string };

export interface FeatureStory {
  id: string;
  title: string;
  parts: TextPart[];
  scenarios: number;
}

export type MoreName = "Qualities" | "Out of scope" | "Open questions";

export interface FeatureSection {
  name: MoreName;
  parts: TextPart[];
  /** The list items of the section: the count of open questions. */
  items: number;
}

export interface FeatureDoc {
  summary: TextPart[];
  /** The first paragraph of the summary, for the card. */
  summaryLine: string;
  value: string | null;
  after: string | null;
  openDecision: string | null;
  stories: FeatureStory[];
  more: FeatureSection[];
  scenarios: number;
  lines: number;
}

const HEADING = /^(#{1,6})\s+(.*?)\s*#*\s*$/;
const STORY = /^(S\d+)\b[\s.:-]*(.*)$/;
const FENCE_OPEN = /^\s*(```|~~~)\s*([\w-]*)/;
const SCENARIO = /^\s*(Scenario(?: Outline| Template)?|Example):\s*(.*)$/;
const MORE: Readonly<Record<string, MoreName>> = {
  qualities: "Qualities",
  "out of scope": "Out of scope",
  "open questions": "Open questions",
};

/** The value of a `Name: value` line of the body, or null. */
function lineValue(lines: readonly string[], name: string): string | null {
  const pattern = new RegExp(`^\\s*(?:[-*]\\s+)?(?:\\*\\*)?${name}(?:\\*\\*)?\\s*:\\s*(?:\\*\\*)?\\s*(.+)$`, "i");
  for (const line of lines) {
    const m = pattern.exec(line);
    if (m) return m[1].trim();
  }
  return null;
}

/** Split Markdown into Markdown parts and one part for each scenario of a Gherkin fence. */
export function splitScenarios(text: string, start = 0): TextPart[] {
  const parts: TextPart[] = [];
  let markdown: string[] = [];
  let index = start;
  const lines = text.split("\n");
  for (let i = 0; i < lines.length; i += 1) {
    const open = FENCE_OPEN.exec(lines[i]);
    if (!open || !/^(gherkin|feature)$/i.test(open[2])) {
      markdown.push(lines[i]);
      continue;
    }
    const fence = open[1];
    const body: string[] = [];
    let j = i + 1;
    while (j < lines.length && !lines[j].trim().startsWith(fence)) body.push(lines[j++]);
    i = j;
    const scenarios: { title: string; lines: string[] }[] = [];
    let lead: string[] = [];
    for (const line of body) {
      const m = SCENARIO.exec(line);
      if (m) scenarios.push({ title: m[2].trim(), lines: [...lead, line] });
      else if (scenarios.length === 0) lead.push(line);
      else scenarios[scenarios.length - 1].lines.push(line);
      if (m) lead = [];
    }
    if (scenarios.length === 0) {
      markdown.push(lines[i - body.length - 1] ?? "", ...body, fence);
      continue;
    }
    if (markdown.join("\n").trim() !== "") parts.push({ kind: "markdown", text: markdown.join("\n") });
    markdown = [];
    for (const s of scenarios) {
      parts.push({ kind: "scenario", text: s.lines.join("\n"), index: index++, title: s.title });
    }
  }
  if (markdown.join("\n").trim() !== "") parts.push({ kind: "markdown", text: markdown.join("\n") });
  return parts;
}

const scenarioCount = (parts: readonly TextPart[]) => parts.filter((p) => p.kind === "scenario").length;

/** RMP-FR-BTBA / RMP-FR-UUAH: the parts of a feature body. */
export function parseFeatureBody(body: string): FeatureDoc {
  const lines = body.split("\n");
  const summary: string[] = [];
  const stories: { id: string; title: string; level: number; lines: string[] }[] = [];
  const more: { name: MoreName; level: number; lines: string[] }[] = [];
  let current: { level: number; lines: string[] } | null = null;
  let inFence = false;
  for (const line of lines) {
    if (FENCE_OPEN.test(line)) inFence = !inFence;
    const heading = inFence ? null : HEADING.exec(line);
    if (heading) {
      const level = heading[1].length;
      const text = heading[2];
      const story = STORY.exec(text);
      const section = MORE[text.toLowerCase().replace(/[.:]$/, "")];
      if (story) {
        current = { id: story[1], title: story[2], level, lines: [] } as (typeof stories)[number];
        stories.push(current as (typeof stories)[number]);
        continue;
      }
      if (section) {
        current = { name: section, level, lines: [] } as (typeof more)[number];
        more.push(current as (typeof more)[number]);
        continue;
      }
      if (current && level <= current.level) current = null;
    }
    (current ? current.lines : summary).push(line);
  }
  let index = 0;
  const summaryParts = splitScenarios(summary.join("\n"), index);
  index += scenarioCount(summaryParts);
  const storyDocs = stories.map((s) => {
    const parts = splitScenarios(s.lines.join("\n"), index);
    index += scenarioCount(parts);
    return { id: s.id, title: s.title, parts, scenarios: scenarioCount(parts) };
  });
  const moreDocs = more.map((m) => {
    const parts = splitScenarios(m.lines.join("\n"), index);
    index += scenarioCount(parts);
    return { name: m.name, parts, items: m.lines.filter((l) => /^\s*([-*+]|\d+[.)])\s+/.test(l)).length };
  });
  const firstParagraph =
    summary
      .join("\n")
      .split(/\n\s*\n/)
      .map((p) => p.trim())
      .find((p) => p !== "" && !HEADING.test(p) && !/^\s*(?:\*\*)?(value|after|open hld decision)/i.test(p)) ?? "";
  return {
    summary: summaryParts,
    summaryLine: firstParagraph.replace(/\s*\n\s*/g, " "),
    value: lineValue(lines, "value"),
    after: lineValue(lines, "after"),
    openDecision: lineValue(lines, "open HLD decision"),
    stories: storyDocs,
    more: moreDocs,
    scenarios: index,
    lines: body === "" ? 0 : lines.length,
  };
}
