// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { altHint, commandHint } from "./shortcutHint";

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("shortcut hints in the form of the platform (SNV-FR-OBPP)", () => {
  it("SNV-FR-OBPP: macOS shows the glyphs", () => {
    expect(commandHint("K", true)).toBe("⌘K");
    expect(commandHint("\\", true)).toBe("⌘\\");
    expect(altHint("↑", true)).toBe("⌥↑");
  });

  it("SNV-FR-OBPP: Windows and Linux show the key names", () => {
    expect(commandHint("K", false)).toBe("Ctrl+K");
    expect(commandHint("\\", false)).toBe("Ctrl+\\");
    expect(altHint("↓", false)).toBe("Alt+↓");
  });

  it("SNV-FR-OBPP: the platform comes from the window when the caller names none", () => {
    vi.stubGlobal("navigator", { ...navigator, platform: "MacIntel" });
    expect(commandHint("K")).toBe("⌘K");
    vi.stubGlobal("navigator", { ...navigator, platform: "Linux x86_64" });
    expect(commandHint("K")).toBe("Ctrl+K");
    vi.stubGlobal("navigator", { ...navigator, platform: "Win32" });
    expect(altHint("↑")).toBe("Alt+↑");
  });
});
