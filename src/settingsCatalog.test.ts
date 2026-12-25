import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

import { SETTINGS_SECTIONS, SETTINGS_TOPICS } from "./settingsCatalog";
import {
  GLOBAL_SECTION_KEYS,
  PROJECT_SECTION_KEYS,
  firstSectionOf,
  formatSectionAddress,
} from "./settingsWindow";

/**
 * The list of topics, sections and settings
 * (`../specifications/ui/SWN-settings-windows.md` SWN-FR-CQRQ,
 * `../specifications/ui/SES-settings-search.md` SES-FR-RFNC).
 */

/** The topic table of the specification, as `Topic: Section (G), Section (P)`. */
function specifiedTopics(): string[] {
  const text = readFileSync(
    join(__dirname, "../specifications/ui/SWN-settings-windows.md"),
    "utf8",
  );
  return text
    .slice(text.indexOf("| Topic |"))
    .split("\n")
    .slice(2)
    .filter((line, i, lines) => lines.slice(0, i + 1).every((l) => l.startsWith("|")))
    .map((line) => line.split("|").slice(1, 3).map((cell) => cell.trim()).join(": "));
}

/** The `setting` addresses that the components give to their rows. */
function rowAddresses(): Set<string> {
  const folder = join(__dirname, "components");
  const found = new Set<string>();
  for (const name of readdirSync(folder, { recursive: true }) as string[]) {
    if (!name.endsWith(".tsx") || name.endsWith(".test.tsx")) continue;
    const source = readFileSync(join(folder, name), "utf8");
    for (const [, address] of source.matchAll(
      /\bsetting(?:=|: )"((?:global|project)\/[a-z-]+:[a-z-]+)"/g,
    )) {
      found.add(address);
    }
  }
  return found;
}

/** The rows that a component builds from a list of its own. */
const FROM_A_LIST = [
  "global/appearance:font-ui",
  "global/appearance:font-rich",
  "global/appearance:font-source",
  "project/graduation:pass-budget",
  "project/graduation:stage-time-limit",
  "project/graduation:total-time-limit",
  "project/graduation:question-wait",
  "project/graduation:work-agent",
  "project/graduation:review-agent",
];

describe("the settings catalog", () => {
  it("SWN-FR-CQRQ: holds the topics and the sections of the specification, in order", () => {
    expect(
      SETTINGS_TOPICS.map(
        (topic) =>
          `${topic.label}: ${topic.sections
            .map((s) => `${s.label} (${s.scope === "global" ? "G" : "P"})`)
            .join(", ")}`,
      ),
    ).toEqual(specifiedTopics());
  });

  it("SWN-FR-CQRQ, GLS-FR-03, SET-FR-03: each section that a route can name is in one topic", () => {
    const keys = (scope: string) =>
      SETTINGS_SECTIONS.filter((s) => s.scope === scope)
        .map((s) => s.section)
        .sort();
    expect(keys("global")).toEqual([...GLOBAL_SECTION_KEYS].sort());
    expect(keys("project")).toEqual([...PROJECT_SECTION_KEYS].sort());
    // SWN-FR-MRNB: a request that names no section.
    expect(firstSectionOf("global")).toBe("appearance");
  });

  it("SES-FR-RFNC: each setting is a row of its section, and each row is a setting", () => {
    const catalog = SETTINGS_SECTIONS.flatMap((s) =>
      s.settings.map((setting) => formatSectionAddress(s.scope, s.section, setting.item)),
    );
    expect(new Set(catalog).size).toBe(catalog.length);
    expect([...rowAddresses(), ...FROM_A_LIST].sort()).toEqual([...catalog].sort());
  });

  it("SES-FR-MYIA: a condition names a setting of the same section", () => {
    for (const section of SETTINGS_SECTIONS) {
      const items = section.settings.map((s) => s.item);
      for (const setting of section.settings) {
        if (setting.when) expect(items, setting.label).toContain(setting.when.item);
      }
    }
  });
});
