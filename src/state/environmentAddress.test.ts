import { afterEach, describe, expect, it, vi } from "vitest";

import contract from "../test/contracts/environmentAddress.json";
import { setWindowProjectId } from "../api/invoke";
import { addressOf, parseAddress, projectIsOnWindows, shownPath } from "./environmentAddress";

afterEach(() => {
  setWindowProjectId(null);
  vi.unstubAllGlobals();
});

describe("the address of a project in an environment", () => {
  // The backend reads the same cases (`environment/address.rs`).
  it.each(contract)("RNC-FR-ADDR: $address", ({ address, environment, path }) => {
    const parsed = environment && path ? { environment, path } : null;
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
