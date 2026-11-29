/**
 * An Editor tab whose first read of its file fails (`EDT-editor.md`
 * EDT-FR-BBJK, EDT-FR-SRAH).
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

describe("a file whose first read fails", () => {
  it("EDT-FR-BBJK: shows the unreadable state with the reason in place of the editing surface", async () => {
    mount();
    const panel = await screen.findByTestId("unreadable-file");
    expect(panel).toHaveTextContent("This file could not be read");
    expect(panel).toHaveTextContent("invalid utf-8");
    expect(within(panel).getByRole("button", { name: "Retry" })).toBeInTheDocument();
    expect(screen.queryByLabelText("artifact body")).not.toBeInTheDocument();
    expect(screen.queryByTestId("editor-zoom-region")).not.toBeInTheDocument();
  });

  it("EDT-FR-BBJK: a Retry that succeeds adopts the file and shows the editing surface", async () => {
    const sessions = mount();
    await screen.findByTestId("unreadable-file");
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await screen.findByLabelText("artifact body");
    expect(screen.queryByTestId("unreadable-file")).not.toBeInTheDocument();
    expect(sessions.get("data.md")).toMatchObject({ buffer: BODY, baseline: "ck1", dirty: false });
    expect(calls("load_artifact_contents_by_id")).toHaveLength(2);
  });

  it("EDT-FR-BBJK: a Retry that fails keeps the state", async () => {
    mount();
    await screen.findByTestId("unreadable-file");
    failReads = 1;
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(calls("load_artifact_contents_by_id")).toHaveLength(2));
    expect(await screen.findByTestId("unreadable-file")).toBeInTheDocument();
    expect(screen.queryByLabelText("artifact body")).not.toBeInTheDocument();
  });

  it("EDT-FR-SRAH: Save on the unreadable tab writes nothing", async () => {
    const sessions = mount();
    await screen.findByTestId("unreadable-file");
    expect(await sessions.flush("data.md", { force: true })).toEqual({ ok: true });
    expect(calls("save_artifact_contents")).toHaveLength(0);
  });
});
