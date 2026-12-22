import { describe, expect, it } from "vitest";

import {
  parseStreamDocKey,
  pathOfDocKey,
  redirectedLabel,
  redirectedTooltip,
  streamDocKey,
} from "./streamDocKey";

describe("the key of a stream document (EDR-FR-HVLA)", () => {
  it("EDR-FR-HVLA: the same file of the branch and of a stream have two keys, and the key gives the stream and the path back", () => {
    const key = streamDocKey("s1", "specs/EDT-editor.md");
    expect(key).not.toBe("specs/EDT-editor.md");
    expect(parseStreamDocKey(key)).toEqual({ streamId: "s1", path: "specs/EDT-editor.md" });
    expect(parseStreamDocKey("specs/EDT-editor.md")).toBeNull();
    expect(pathOfDocKey(key)).toBe("specs/EDT-editor.md");
    expect(pathOfDocKey("specs/a.md")).toBe("specs/a.md");
    expect(key.endsWith(".md")).toBe(true);
  });

  it("EDR-FR-XKWB: the label and the tooltip name the stream in words", () => {
    expect(redirectedLabel("a.md", "docs-pass")).toBe("a.md · on stream docs-pass");
    expect(redirectedTooltip("a.md", "docs-pass", "main")).toContain("edits go to the stream docs-pass, and not to main");
  });
});
