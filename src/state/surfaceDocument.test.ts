import { describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import {
  SURFACE_DOCUMENT_KEY,
  closeSurfaceDocument,
  fileNameOf,
  isSavableName,
  openSurfaceDocument,
  resetSurfaceDocumentForTest,
  surfaceDocumentSessions,
} from "./surfaceDocument";

describe("the names of a saved document", () => {
  it.each([
    ["Test coverage report", "test-coverage-report.md"],
    ["  Q3 / Q4: what's next?  ", "q3-q4-what-s-next.md"],
    ["Отчёт о покрытии", "отчёт-о-покрытии.md"],
    ["../../etc/passwd", "etc-passwd.md"],
    ["…!?", "document.md"],
    [`${"a".repeat(79)} b`, `${"a".repeat(79)}.md`],
    ["हिन्दी रिपोर्ट", "हिन्दी-रिपोर्ट.md"],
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

// SDV-FR-LGNV: all documents share one session, and none leaves anything in it.
it("SDV-FR-JEQZ, SDV-FR-LGNV: a second document shows its own text, in the rich view first", () => {
  resetSurfaceDocumentForTest();
  const session = () => surfaceDocumentSessions.get(SURFACE_DOCUMENT_KEY);
  openSurfaceDocument({ surfaceId: "a", componentId: "root", title: "A", source: "One." }, null);
  surfaceDocumentSessions.update(SURFACE_DOCUMENT_KEY, { mode: "text" });
  closeSurfaceDocument("close");
  openSurfaceDocument({ surfaceId: "b", componentId: "root", title: "B", source: "Two." }, null);
  expect([session()?.buffer, session()?.mode]).toEqual(["Two.", "wysiwyg"]);
  resetSurfaceDocumentForTest();
});
