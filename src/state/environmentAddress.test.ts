import { afterEach, describe, expect, it, vi } from "vitest";

import { setWindowProjectId } from "../api/invoke";
import { addressOf, parseAddress, projectIsOnWindows, shownPath } from "./environmentAddress";

afterEach(() => {
  setWindowProjectId(null);
  vi.unstubAllGlobals();
});

describe("the address of a project in an environment", () => {
  it.each([
    ["remote://b01d/home/me/acme", { environment: "b01d", path: "/home/me/acme" }],
    ["/home/me/acme", null],
    ["C:\\work\\acme", null],
    ["remote://b01d", null],
    ["remote:///home/me", null],
  ])("RNC-FR-ADDR: %s", (address, parsed) => {
    expect(parseAddress(address)).toEqual(parsed);
    expect(shownPath(address)).toBe(parsed?.path ?? address);
    if (parsed) expect(addressOf(parsed.environment, parsed.path)).toBe(address);
  });

  it.each([
    ["Win32", "C:\\work\\acme", true],
    ["Win32", "remote://b01d/home/me/acme", false],
    ["MacIntel", "/work/acme", false],
  ])("RNU-FR-PLAT: a laptop with %s that shows %s", (platform, project, onWindows) => {
    vi.stubGlobal("navigator", { platform });
    setWindowProjectId(project);
    expect(projectIsOnWindows()).toBe(onWindows);
  });
});
