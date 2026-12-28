import { describe, expect, it } from "vitest";

import { markedParts, searchSettings } from "./settingsSearch";
import type { SettingsScope } from "./settingsWindow";

/**
 * The matching of the settings search
 * (`../specifications/ui/SES-settings-search.md`).
 */

const both: SettingsScope[] = ["global", "project"];
/** The groups of a query as `scope/section:item,item`. */
const found = (query: string, scopes = both) =>
  searchSettings(query, scopes).map(
    ({ section, items }) =>
      `${section.scope}/${section.section}${items.length ? `:${items.join(",")}` : ""}`,
  );

describe("searchSettings", () => {
  it.each<[string, string, string[]]>([
    ["SES-FR-KMTG: no text is no search", "   ", []],
    ["SES-FR-ZNYB: a label, in any letter case", "PAGE margins", ["global/documents:margins"]],
    ["SES-FR-ZNYB: a search word", "dark mode", ["global/appearance:theme"]],
    ["SES-FR-ZNYB: a note", "testcontainers_host_override", ["project/docker:host-gateway"]],
    ["SES-FR-ZNYB: words in any order", "margins page", ["global/documents:margins"]],
    ["SES-FR-ZNYB: each word must match", "margins zebra", []],
    [
      "SES-FR-ZNYB: the name of the section gives each of its settings",
      "remote connectivity",
      ["global/remote:relay"],
    ],
    ["SES-FR-IXQY: a section with a list, by its name", "mcp servers", ["project/mcp"]],
    ["SES-FR-IXQY: a section with a list, by its search word", "bedrock", ["global/ai-agentic"]],
  ])("%s", (_name, query, expected) => {
    expect(found(query)).toEqual(expected);
  });

  it.each(["add a machine", "hetzner", "aws", "ssh"])(
    "SES-FR-ZNYB, RXU-FR-ACQN: %s finds both places that add a machine",
    (query) => {
      expect(found(query)).toEqual(
        expect.arrayContaining(["global/compute:add-machine", "project/execution:executors"]),
      );
    },
  );

  it("SES-FR-QCWQ: the start of a label or name, then a label, then the rest, in nav order", () => {
    const order = (query: string) =>
      searchSettings(query, ["project"]).map(({ section }) => section.section);
    // "Time limit for delegated work" and "Time per turn" start with it, in nav order.
    expect(order("time").slice(0, 2)).toEqual(["agents", "graduation"]);
    // OpenSpec stands before both in the nav, but names agents only in a note.
    const agents = order("agents");
    expect(agents).toContain("openspec");
    expect(agents.indexOf("openspec")).toBeGreaterThan(agents.indexOf("agents"));
    expect(agents.indexOf("openspec")).toBeGreaterThan(agents.indexOf("external-agents"));
  });

  it("SES-FR-OXRD: the groups of one scope stand together, the scope with the best match first", () => {
    const scopesOf = (query: string) =>
      searchSettings(query, both).map(({ section }) => section.scope);
    // Both groups match, and only a Project label starts with the word.
    const time = scopesOf("time");
    expect(time).toContain("global");
    expect(time[0]).toBe("project");
    for (const query of ["docker", "agent", "token", "time"]) {
      const scopes = scopesOf(query);
      const changes = scopes.filter((scope, i) => i > 0 && scope !== scopes[i - 1]).length;
      expect(changes, query).toBeLessThanOrEqual(1);
    }
  });

  it("SES-FR-PBOV: no Project section while the group is not offered", () => {
    expect(found("docker", ["global"]).every((group) => group.startsWith("global/"))).toBe(true);
    expect(found("line endings", ["global"])).toEqual([]);
  });
});

describe("markedParts", () => {
  it.each([
    ["Docker endpoint", ["docker"], ["[Docker]", " endpoint"]],
    ["Total time per run", ["time", "run"], ["Total ", "[time]", " per ", "[run]"]],
    ["RAM", ["memory"], ["RAM"]],
  ])("SES-FR-TXUQ: marks the matching parts of %s", (label, words, expected) => {
    expect(markedParts(label, words).map((p) => (p.marked ? `[${p.text}]` : p.text))).toEqual(
      expected,
    );
  });
});
