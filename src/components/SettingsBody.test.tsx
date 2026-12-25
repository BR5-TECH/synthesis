import { describe, expect, it } from "vitest";

import { resolveSelection, settingFocusOf } from "./SettingsBody";
import { PROJECT_SECTION_KEYS } from "../settingsWindow";

/**
 * Which section a section address presents
 * (`../../specifications/ui/SWN-settings-windows.md` SWN-FR-HZWD, SWN-FR-16).
 *
 * Pure, so the rule that decides what the window shows for a route is checked
 * without mounting the sections.
 */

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

describe("the setting that an address names (SES-FR-YVEZ, GRU-FR-QLRQ)", () => {
  it.each([
    ["a setting", "project/graduation:stage-time-limit", "project", "stage-time-limit"],
    ["the section alone", "project/graduation", "project", null],
    ["a setting of a group that is not offered", "project/graduation:stage-time-limit", "global", null],
    ["an item that is no setting", "project/agents:new", "project", null],
  ] as const)("%s", (_name, section, scope, item) => {
    expect(settingFocusOf({ section, nonce: 3 }, [scope])).toEqual(
      item === null ? null : { scope: "project", section: "graduation", item, nonce: 3 },
    );
  });
});
