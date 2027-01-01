/**
 * The parts of the body of a feature (`RMP-roadmap-proposal.md` RMP-FR-BTBA,
 * RMP-FR-UUAH, RMP-FR-ZBFI): the summary, the value line, the stories with
 * their Gherkin scenarios, and the sections Requirements, Qualities, Out of
 * scope, and Open questions.
 *
 * RMP-FR-KILY: the body is Markdown in one form. A story is a level 3 heading
 * `### S<n> <title>`. A scenario is a line of a Gherkin fence that starts with
 * `Scenario:`. A line `Value: …`, `After: …`, or `Open HLD decision: …` gives
 * the muted line of the card. A body with no story heading does not follow the
 * form: it shows as text, with no story or scenario count.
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

export type MoreName = "Requirements" | "Qualities" | "Out of scope" | "Open questions";

export interface FeatureSection {
  name: MoreName;
  parts: TextPart[];
  /** The list items of the section: the count of open questions. */
  items: number;
}

export interface FeatureDoc {
  /** RMP-FR-KILY: the body follows the form, so its stories and scenarios are counted. */
  form: boolean;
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
const STORY = /^(S\d+)\s+(.*)$/;
/** RMP-FR-KILY: the heading level of a story. */
const STORY_LEVEL = 3;
const FENCE_OPEN = /^\s*(```|~~~)\s*([\w-]*)/;
const SCENARIO = /^\s*(Scenario):\s*(.*)$/;
const MORE: Readonly<Record<string, MoreName>> = {
  requirements: "Requirements",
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

/** RMP-FR-KILY: a `Value:`, `After:`, or `Open HLD decision:` line of the body. */
const FACT_LINE = /^\s*(?:[-*]\s+)?(?:\*\*)?(value|after|open hld decision)(?:\*\*)?\s*:/i;

/**
 * RMP-FR-KILY: each fact line is a paragraph of its own. Markdown joins the
 * lines of one paragraph, so a blank line goes before and after each fact
 * line outside a fence. A list item stays as it is: it is a line of its own.
 */
export function separateFactLines(text: string): string {
  const lines = text.split("\n");
  const out: string[] = [];
  let inFence = false;
  lines.forEach((line, i) => {
    if (FENCE_OPEN.test(line)) inFence = !inFence;
    const fact = !inFence && FACT_LINE.test(line) && !/^\s*[-*]\s+/.test(line);
    if (fact && out.length > 0 && out[out.length - 1].trim() !== "") out.push("");
    out.push(line);
    const next = lines[i + 1];
    if (fact && next !== undefined && next.trim() !== "") out.push("");
  });
  return out.join("\n");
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
      const story = level === STORY_LEVEL ? STORY.exec(text) : null;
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
  const firstParagraph = (text: string) =>
    text
      .split(/\n\s*\n/)
      .map((p) => p.trim())
      .find((p) => p !== "" && !HEADING.test(p) && !/^\s*(?:\*\*)?(value|after|open hld decision)/i.test(p)) ?? "";
  const facts = {
    value: lineValue(lines, "value"),
    after: lineValue(lines, "after"),
    openDecision: lineValue(lines, "open HLD decision"),
    lines: body === "" ? 0 : lines.length,
  };
  // RMP-FR-KILY: a body with no story heading shows as text, with no count.
  if (stories.length === 0) {
    return {
      form: false,
      summary: body.trim() === "" ? [] : [{ kind: "markdown", text: separateFactLines(body) }],
      summaryLine: firstParagraph(body).replace(/\s*\n\s*/g, " "),
      ...facts,
      stories: [],
      more: [],
      scenarios: 0,
    };
  }
  let index = 0;
  const summaryParts = splitScenarios(separateFactLines(summary.join("\n")), index);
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
  return {
    form: true,
    summary: summaryParts,
    summaryLine: firstParagraph(summary.join("\n")).replace(/\s*\n\s*/g, " "),
    ...facts,
    stories: storyDocs,
    more: moreDocs,
    scenarios: index,
  };
}
