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
import { flushLogs, resetLogBufferForTest } from "../logging";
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
const MISSING_FAILURE = "file not found at /Users/someone/project/data.md";

let backend: Backend;
let failReads = 0;
/** The reason that each failed read gives. */
let failure = UTF8_FAILURE;

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  backend = { load: { body: BODY, checksum: "ck1" }, threads: [], calls: [] };
  wireBackend(invokeMock, backend);
  const answer = invokeMock.getMockImplementation()!;
  failReads = 1;
  failure = UTF8_FAILURE;
  invokeMock.mockImplementation(async (cmd: string, args: unknown) => {
    if (cmd === "load_artifact_contents_by_id" && failReads > 0) {
      failReads -= 1;
      backend.calls.push({ cmd, args });
      throw failure;
    }
    return answer(cmd, args);
  });
});
afterEach(() => cleanup());

const calls = (cmd: string) => backend.calls.filter((c) => c.cmd === cmd);

function mount(artifactId = "data.md", sessions = new EditSessionStore()) {
  render(<Editor artifactId={artifactId} artifactName={artifactId} sessions={sessions} />);
  return sessions;
}

interface LogRecord {
  level: string;
  message: string;
  fields?: Record<string, unknown>;
}

/** The log records with this message, read after a flush. */
function logged(message: string): LogRecord[] {
  flushLogs();
  return calls("append_log_records")
    .flatMap((c) => (c.args as { records: LogRecord[] }).records)
    .filter((r) => r.message === message);
}

/**
 * Open the file with a read that answers, then close its tab with state kept,
 * so the next open is the revalidating load of a reopen (EDT-FR-29).
 */
async function openThenClose(): Promise<EditSessionStore> {
  failReads = 0;
  const sessions = mount();
  await screen.findByLabelText("artifact body");
  // A kept disclosure is retained edit state, so the close keeps the record.
  sessions.update("data.md", { resolvedOpen: true });
  sessions.closeTab("data.md");
  cleanup();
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

  it("EDT-FR-BBJK: a Retry that fails with a different reason shows the new reason", async () => {
    mount();
    const panel = await screen.findByTestId("unreadable-file");
    expect(panel).toHaveTextContent("invalid utf-8");
    failReads = 1;
    failure = MISSING_FAILURE;
    fireEvent.click(within(panel).getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(screen.getByTestId("unreadable-file")).toHaveTextContent("file not found"));
    expect(screen.getByTestId("unreadable-file")).not.toHaveTextContent("invalid utf-8");
    expect(screen.queryByLabelText("artifact body")).not.toBeInTheDocument();
  });

  it("EDT-FR-BBJK: the failure is logged with the artifact and the kind, and without the path", async () => {
    mount();
    await screen.findByTestId("unreadable-file");
    const records = logged("an artifact could not be read");
    expect(records.map((r) => r.level)).toEqual(["ERROR"]);
    expect(records[0].fields).toEqual({ artifact: "data.md", kind: "invalid utf-8" });
    expect(JSON.stringify(records)).not.toContain("/Users/someone");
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

describe("a failed read of a file that was read before (EDT-FR-BBJK, EDT-FR-29, EDT-FR-71)", () => {
  it("EDT-FR-BBJK, EDT-FR-29: a failed reopen keeps the retained buffer and attaches the error to the tab", async () => {
    const sessions = await openThenClose();
    failReads = 1;
    mount("data.md", sessions);

    expect(await screen.findByRole("alert")).toHaveTextContent("invalid utf-8");
    expect(screen.getByLabelText("artifact body")).toBeInTheDocument();
    expect(screen.queryByTestId("unreadable-file")).not.toBeInTheDocument();
    expect(sessions.get("data.md")).toMatchObject({ buffer: BODY, adopted: true });
    // The reopen read the file again, and that read failed.
    expect(calls("load_artifact_contents_by_id")).toHaveLength(2);
  });

  it("EDT-FR-BBJK, EDT-FR-29: a failed reopen logs a WARN without the path, and no unreadable ERROR", async () => {
    const sessions = await openThenClose();
    failReads = 1;
    mount("data.md", sessions);
    await screen.findByRole("alert");

    const records = logged("an artifact could not be read again on reopen");
    expect(records.map((r) => r.level)).toEqual(["WARN"]);
    expect(records[0].fields).toEqual({ artifact: "data.md", kind: "invalid utf-8" });
    expect(JSON.stringify(records)).not.toContain("/Users/someone");
    expect(logged("an artifact could not be read")).toHaveLength(0);
  });

  it("EDT-FR-BBJK, EXC-FR-WDAV: a failed Load from filesystem keeps the buffer and attaches the error to the tab", async () => {
    const sessions = await openThenClose();
    // The file moved while no tab showed it, so the reopen raises the modal.
    backend.load = { body: "# Theirs\n", checksum: "ck2" };
    mount("data.md", sessions);
    await screen.findByRole("dialog");

    failReads = 1;
    fireEvent.click(screen.getByRole("button", { name: "Load from filesystem" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("invalid utf-8");
    expect(screen.getByLabelText("artifact body")).toBeInTheDocument();
    expect(screen.queryByTestId("unreadable-file")).not.toBeInTheDocument();
    expect(sessions.get("data.md")).toMatchObject({ buffer: BODY, adopted: true });
    const records = logged("an artifact could not be loaded from the filesystem");
    expect(records.map((r) => r.level)).toEqual(["ERROR"]);
    expect(JSON.stringify(records)).not.toContain("/Users/someone");
  });
});
