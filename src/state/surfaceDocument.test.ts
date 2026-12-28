import { describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { fileNameOf, isSavableName } from "./surfaceDocument";

describe("the names of a saved document", () => {
  it.each([
    ["Test coverage report", "test-coverage-report.md"],
    ["  Q3 / Q4: what's next?  ", "q3-q4-what-s-next.md"],
    ["Отчёт о покрытии", "отчёт-о-покрытии.md"],
    ["../../etc/passwd", "etc-passwd.md"],
    ["…!?", "document.md"],
    [`${"a".repeat(79)} b`, `${"a".repeat(79)}.md`],
    [`x${"😀b".repeat(5)}`, "x-b-b-b-b-b.md"],
  ])("SDV-FR-SHUN: %s", (title, name) => {
    expect(fileNameOf(title)).toBe(name);
  });

  it.each([
    ["report", true],
    ["report.md", true],
    ["  ", false],
    ["docs/report.md", false],
    ["docs\\report.md", false],
  ])("SDV-FR-HXGI: %s", (name, savable) => {
    expect(isSavableName(name)).toBe(savable);
  });
});
