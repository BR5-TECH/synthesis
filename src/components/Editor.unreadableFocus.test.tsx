/**
 * The focus and the toolbar of an Editor tab whose first read of its file
 * fails (`EDT-editor.md` EDT-FR-BBJK).
 *
 * The real Editor is mounted on a strict backend whose first read fails.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

import { Editor } from "./Editor";
import { EditSessionStore } from "../state/editSessions";
import { resetLogBufferForTest } from "../logging";
import { BODY, wireBackend } from "../test/editorCommentsFixtures";
import type { Backend } from "../test/editorCommentsFixtures";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}));

const UTF8_FAILURE = "invalid utf-8 at /Users/someone/project/data.md: invalid utf-8 sequence";

let backend: Backend;
let failReads = 0;

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  backend = { load: { body: BODY, checksum: "ck1" }, threads: [], calls: [] };
  wireBackend(invokeMock, backend);
  const answer = invokeMock.getMockImplementation()!;
  failReads = 1;
  invokeMock.mockImplementation(async (cmd: string, args: unknown) => {
    if (cmd === "load_artifact_contents_by_id" && failReads > 0) {
      failReads -= 1;
      backend.calls.push({ cmd, args });
      throw UTF8_FAILURE;
    }
    return answer(cmd, args);
  });
});
afterEach(() => cleanup());

const calls = (cmd: string) => backend.calls.filter((c) => c.cmd === cmd);

function mount(artifactId = "data.md") {
  const sessions = new EditSessionStore();
  render(<Editor artifactId={artifactId} artifactName={artifactId} sessions={sessions} />);
  return sessions;
}

describe("the focus and the band of an unreadable tab", () => {
  it("EDT-FR-BBJK: the band holds no formatting controls while the file is unreadable", async () => {
    mount();
    await screen.findByTestId("unreadable-file");
    expect(screen.queryByTitle("Bold")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await screen.findByLabelText("artifact body");
    expect(await screen.findByTitle("Bold")).toBeInTheDocument();
  });

  it("EDT-FR-BBJK: a keyboard Retry that reads the file moves the focus to the editing surface", async () => {
    mount();
    await screen.findByTestId("unreadable-file");
    const retry = screen.getByRole("button", { name: "Retry" });
    retry.focus();
    fireEvent.click(retry);
    const body = await screen.findByLabelText("artifact body");
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("contenteditable")).toBe("true"),
    );
    expect(body.contains(document.activeElement)).toBe(true);
    expect(document.activeElement).not.toHaveAccessibleName(/Page width/);
  });
});
