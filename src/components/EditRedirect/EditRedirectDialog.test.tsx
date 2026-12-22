import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";

import { EditRedirectHost } from ".";
import { requestEditRedirectChoice } from "../../state/editRedirectRequests";
import { resetMainBranchWriteForTest } from "../../state/mainBranchWrite";
import { resetEditRedirectForTest } from "../../state/editRedirect";
import { otherCommand } from "../../test/invokeMocks";
import type { EditRedirect, WorkStreamSummary } from "../../types";

const STREAM = {
  id: "s1",
  name: "docs-pass",
  branch: "synthesis-work/stream/docs-pass",
  isMissing: false,
  busyRunId: null,
};
const BUSY = { ...STREAM, id: "s2", name: "ui-polish", branch: "synthesis-work/stream/ui", busyRunId: "r1" };
const GONE = { ...STREAM, id: "s3", name: "old", isMissing: true };

const state = vi.hoisted(() => ({
  streams: [] as unknown[],
  set: null as null | ((choice: unknown) => Promise<unknown>),
  calls: [] as Array<[string, unknown]>,
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => {
    if (cmd === "list_work_streams") return Promise.resolve(state.streams);
    if (cmd === "set_edit_redirect") {
      state.calls.push([cmd, args]);
      return state.set!((args as { choice: unknown }).choice);
    }
    return otherCommand(cmd);
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const summary = (stream: object) =>
  ({ stream, queuedRunCount: 0, aheadOfBase: 0, behindBase: 0, branchMissing: false }) as unknown as WorkStreamSummary;

const redirected: EditRedirect = {
  kind: "stream",
  streamId: "s1",
  streamName: "docs-pass",
  streamBranch: "synthesis-work/stream/docs-pass",
};

beforeEach(() => {
  resetMainBranchWriteForTest();
  resetEditRedirectForTest();
  state.calls.length = 0;
  state.streams = [summary(STREAM), summary(BUSY), summary(GONE)];
  state.set = () => Promise.resolve(redirected);
});
afterEach(cleanup);

function open() {
  render(
    <>
      <button>opener</button>
      <EditRedirectHost />
    </>,
  );
  let answer: Awaited<ReturnType<typeof requestEditRedirectChoice>> | undefined;
  let done = false;
  act(() => {
    void requestEditRedirectChoice({ branch: "main", fileName: "EDT-editor.md" }).then((a) => {
      answer = a;
      done = true;
    });
  });
  return { answer: () => answer, done: () => done };
}

describe("the choice dialog of the edit redirect (EDR-edit-redirect.md)", () => {
  it("EDR-FR-BKLM, EDR-FR-TOHN, EDR-FR-BNWF: the dialog names the branch, offers three choices and Cancel, starts the name with the file name, and takes focus on its first choice", async () => {
    open();
    const dialog = await screen.findByRole("dialog", { name: "Where does this edit go?" });
    expect(dialog).toHaveTextContent("You are on main. You stay on it");
    expect(screen.getByRole("radio", { name: "New stream" })).toHaveFocus();
    expect(screen.getByRole("radio", { name: "In-flight stream" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Write to main" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Stream name" })).toHaveValue("EDT-editor");
  });

  it("EDR-FR-TOHN: Create stream invokes the choice with the name and answers the redirect", async () => {
    const asked = open();
    await screen.findByRole("dialog");
    fireEvent.change(screen.getByRole("textbox", { name: "Stream name" }), {
      target: { value: "my-stream" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Create stream" }));
    await waitFor(() => expect(asked.done()).toBe(true));
    expect(state.calls).toEqual([
      ["set_edit_redirect", { choice: { kind: "new_stream", name: "my-stream" } }],
    ]);
    expect(asked.answer()).toEqual({ kind: "stream", redirect: redirected });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("EDR-FR-VCPA, EDR-FR-AGJX: a refusal shows inline in words, announced, with the name as typed and the dialog open", async () => {
    state.set = () => Promise.reject("stream_name_taken");
    const asked = open();
    await screen.findByRole("dialog");
    fireEvent.change(screen.getByRole("textbox", { name: "Stream name" }), {
      target: { value: "taken" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Create stream" }));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).not.toContain("stream_name_taken");
    expect(alert.textContent?.length).toBeGreaterThan(10);
    expect(screen.getByRole("textbox", { name: "Stream name" })).toHaveValue("taken");
    expect(asked.done()).toBe(false);
  });

  it("EDR-FR-LSYD, EDR-FR-KTNE: In-flight stream lists the live streams with the run state in words, and a stream with no working copy is not offered", async () => {
    const asked = open();
    await screen.findByRole("dialog");
    fireEvent.click(screen.getByRole("radio", { name: "In-flight stream" }));
    expect(await screen.findByText("docs-pass")).toBeInTheDocument();
    expect(screen.getByText("ui-polish")).toBeInTheDocument();
    expect(screen.queryByText("old")).toBeNull();
    expect(screen.getByText("a run holds this stream")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("radio", { name: /ui-polish/ }));
    fireEvent.click(screen.getByRole("button", { name: "Use stream" }));
    await waitFor(() => expect(asked.done()).toBe(true));
    expect(state.calls).toEqual([["set_edit_redirect", { choice: { kind: "stream", streamId: "s2" } }]]);
  });

  it("EDR-FR-GQKW: with no live stream, In-flight stream is unavailable and says so", async () => {
    state.streams = [];
    open();
    await screen.findByRole("dialog");
    expect(await screen.findByText(/no stream yet/)).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "In-flight stream" })).toBeDisabled();
  });

  it("EDR-FR-MZNT: Write to the branch closes the dialog and answers a direct choice, and records nothing", async () => {
    const asked = open();
    await screen.findByRole("dialog");
    fireEvent.click(screen.getByRole("radio", { name: "Write to main" }));
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    await waitFor(() => expect(asked.answer()).toEqual({ kind: "direct" }));
    expect(state.calls).toEqual([]);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("EDR-FR-YEHB: Cancel, Escape and the backdrop close the dialog with no choice", async () => {
    for (const how of ["cancel", "escape", "backdrop"] as const) {
      const asked = open();
      const dialog = await screen.findByRole("dialog");
      if (how === "cancel") fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
      else if (how === "escape") fireEvent.keyDown(document, { key: "Escape" });
      else fireEvent.mouseDown(dialog.parentElement!);
      await waitFor(() => expect(asked.done()).toBe(true));
      expect(asked.answer()).toBeNull();
      expect(screen.queryByRole("dialog")).toBeNull();
      cleanup();
    }
    expect(state.calls).toEqual([]);
  });

  it("EDR-FR-BNWF: focus stays inside the dialog and goes back to the opener when it closes", async () => {
    render(
      <>
        <button>opener</button>
        <EditRedirectHost />
      </>,
    );
    const opener = screen.getByRole("button", { name: "opener" });
    opener.focus();
    act(() => {
      void requestEditRedirectChoice({ branch: "main", fileName: "a.md" });
    });
    await screen.findByRole("dialog");
    const dialog = screen.getByRole("dialog");
    expect(dialog.contains(document.activeElement)).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(opener).toHaveFocus());
  });
});
