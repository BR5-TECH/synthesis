import { describe, expect, it } from "vitest";

import { resolveSelection } from "./SettingsBody";
import { GLOBAL_SECTIONS } from "./GlobalSettings";
import { PROJECT_SECTIONS } from "./Settings";
import {
  GLOBAL_SECTION_KEYS,
  PROJECT_SECTION_KEYS,
  firstSectionOf,
} from "../settingsWindow";

/**
 * Which section a section address presents
 * (`../../specifications/ui/SWN-settings-windows.md` SWN-FR-QXTV, SWN-FR-MRNB,
 * SWN-FR-HZWD, SWN-FR-16).
 *
 * Pure, so the rule that decides what the window shows for a route is checked
 * without mounting the sections.
 */

describe("the section vocabulary", () => {
  it("SWN-FR-QXTV, GLS-FR-03: the Global group lists 17 sections, the Project group 16, in the keys a route names", () => {
    expect(GLOBAL_SECTIONS.map(([key]) => key)).toEqual([...GLOBAL_SECTION_KEYS]);
    expect(PROJECT_SECTIONS.map(([key]) => key)).toEqual([...PROJECT_SECTION_KEYS]);
    expect(GLOBAL_SECTIONS).toHaveLength(17);
    expect(PROJECT_SECTIONS).toHaveLength(16);
  });

  it("SET-FR-AECJ, EXU-FR-JUZX: External agents follows MCP servers and says who decides", () => {
    const at = PROJECT_SECTIONS.findIndex(([key]) => key === "external-agents");
    expect(PROJECT_SECTIONS[at - 1][0]).toBe("mcp");
    expect(PROJECT_SECTIONS[at].slice(1)).toEqual([
      "External agents",
      "Connect an agent outside Synthesis, such as Claude Code, to this project. It can read the project and propose changes. You decide each proposal in Synthesis.",
    ]);
  });

  it("SET-FR-03: Delivery follows GitHub Project settings, then Factory, then Agent adapters", () => {
    const keys = PROJECT_SECTIONS.map(([key]) => key);
    const github = keys.indexOf("github-polling");
    expect(keys[github + 1]).toBe("delivery");
    expect(keys[github + 2]).toBe("factory");
    expect(keys[github + 3]).toBe("adapters");
    expect(PROJECT_SECTIONS[github + 1][1]).toBe("Delivery");
    expect(PROJECT_SECTIONS[github + 2][1]).toBe("Factory");
  });

  it("GLS-FR-03: Isolation sits directly after Docker and before Remote connectivity", () => {
    const keys = GLOBAL_SECTIONS.map(([key]) => key);
    const docker = keys.indexOf("docker");
    expect(keys[docker + 1]).toBe("isolation");
    expect(keys[docker + 2]).toBe("remote");
    expect(GLOBAL_SECTIONS[docker + 1]).toEqual(["isolation", "Isolation"]);
  });

  it("GLS-FR-03, SET-FR-03: Indexing follows Voice AI in the Global group and ends the Project group", () => {
    const global = GLOBAL_SECTIONS.map(([key]) => key);
    expect(global[global.indexOf("voice-ai") + 1]).toBe("indexing");
    expect(GLOBAL_SECTIONS[global.indexOf("indexing")]).toEqual(["indexing", "Indexing"]);
    expect(PROJECT_SECTIONS[PROJECT_SECTIONS.length - 1][0]).toBe("indexing");
  });

  it("SWN-FR-MRNB: the first section of the Global group is Appearance", () => {
    expect(firstSectionOf("global")).toBe("appearance");
    expect(firstSectionOf("project")).toBe("project");
  });
});

describe("resolving an address (SWN-FR-HZWD / SWN-FR-16)", () => {
  const both = ["global", "project"] as const;
  const globalOnly = ["global"] as const;

  it("SWN-FR-HZWD: names a scope and a section, with or without an item", () => {
    expect(resolveSelection("global/github", both)).toEqual({
      scope: "global",
      section: "github",
    });
    expect(resolveSelection("project/graduation", both)).toEqual({
      scope: "project",
      section: "graduation",
    });
    expect(resolveSelection("global/agents:new", both)).toEqual({
      scope: "global",
      section: "agents",
    });
  });

  it("SWN-FR-HZWD: a section that exists in both groups resolves to the group named", () => {
    expect(resolveSelection("global/docker", both)?.scope).toBe("global");
    expect(resolveSelection("project/docker", both)?.scope).toBe("project");
  });

  it("SWN-FR-HZWD: an address that names nothing the window has names nothing", () => {
    expect(resolveSelection(null, both)).toBeNull();
    expect(resolveSelection("agents", both)).toBeNull();
    expect(resolveSelection("global/graduation", both)).toBeNull();
    expect(resolveSelection("project/appearance", both)).toBeNull();
    expect(resolveSelection("team/agents", both)).toBeNull();
  });

  it("SWN-FR-16: no address presents a Project section while the Project group is absent", () => {
    for (const key of PROJECT_SECTION_KEYS) {
      expect(resolveSelection(`project/${key}`, globalOnly), key).toBeNull();
    }
    expect(resolveSelection("global/agents", globalOnly)).toEqual({
      scope: "global",
      section: "agents",
    });
  });
});
