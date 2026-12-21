import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";

import { setWindowProjectId } from "../api/invoke";
import { flushLogs, resetLogBufferForTest } from "../logging";
import {
  QUIET,
  createBus,
  createInvoke,
  withSync,
} from "../test/synthesisStatusHarness";

const bus = createBus();
let backend = createInvoke(QUIET);
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => backend.mock(cmd, args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: (e: { payload: unknown }) => void) =>
    bus.listen(name, handler),
  emit: () => Promise.resolve(),
}));

import { SynthesisStatusControl } from "./SynthesisStatusControl";

beforeEach(() => {
  resetLogBufferForTest();
  bus.reset();
  setWindowProjectId("p1");
});
afterEach(() => {
  cleanup();
  setWindowProjectId(null);
});

describe("SynthesisStatusControl events (SSC-FR-HYVR)", () => {
  it("SSC-FR-HYVR: reads the status on mount and follows the event of its own project", async () => {
    backend = createInvoke(QUIET);
    render(<SynthesisStatusControl />);
    await waitFor(() => expect(bus.count("synthesis-status-changed")).toBe(1));
    expect(backend.calls("get_synthesis_status")).toBe(1);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();

    act(() =>
      bus.emit("synthesis-status-changed", {
        ...withSync({ state: "pending", pendingCommits: 2 }),
        projectId: "p1",
      }),
    );
    expect(await screen.findByRole("status")).toHaveTextContent(
      "2 draft changes not pushed",
    );
  });

  it("SSC-FR-HYVR: ignores an event of another project", async () => {
    backend = createInvoke(QUIET);
    render(<SynthesisStatusControl />);
    await waitFor(() => expect(bus.count("synthesis-status-changed")).toBe(1));
    await act(async () => {});

    act(() =>
      bus.emit("synthesis-status-changed", {
        ...withSync({ state: "failed" }),
        projectId: "p2",
      }),
    );
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("SSC-FR-HYVR: an event that arrives before the read answers is not overwritten by it", async () => {
    let release: (value: unknown) => void = () => {};
    backend = createInvoke(QUIET);
    backend.answer("get_synthesis_status", () => new Promise((r) => (release = r)));
    render(<SynthesisStatusControl />);
    await waitFor(() => expect(bus.count("synthesis-status-changed")).toBe(1));

    act(() =>
      bus.emit("synthesis-status-changed", {
        ...withSync({ state: "pushing" }),
        projectId: "p1",
      }),
    );
    await act(async () => release(QUIET));
    expect(await screen.findByRole("status")).toHaveTextContent("Pushing drafts");
  });

  it("SSC-FR-XSEK: an answer that is not a status leaves the control silent", async () => {
    backend = createInvoke(QUIET);
    backend.answer("get_synthesis_status", () => Promise.resolve(undefined));
    render(<SynthesisStatusControl />);
    await waitFor(() => expect(backend.calls("get_synthesis_status")).toBe(1));
    await act(async () => {});
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("SSC-FR-HYVR: stops listening when it unmounts", async () => {
    backend = createInvoke(QUIET);
    const { unmount } = render(<SynthesisStatusControl />);
    await waitFor(() => expect(bus.count("synthesis-status-changed")).toBe(1));
    unmount();
    await waitFor(() => expect(bus.count("synthesis-status-changed")).toBe(0));
  });
});

describe("SynthesisStatusControl read failure (SSC-FR-XSEK)", () => {
  it("SSC-FR-XSEK: a failed read shows no text and logs without the error content", async () => {
    backend = createInvoke(new Error("failed at /Users/someone/secret-project"));
    render(<SynthesisStatusControl />);
    await waitFor(() => expect(backend.calls("get_synthesis_status")).toBe(1));
    await act(async () => {});
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();

    flushLogs();
    const sent = backend.mock.mock.calls.filter((c) => c[0] === "append_log_records");
    expect(sent).toHaveLength(1);
    const logged = JSON.stringify(sent[0][1]);
    expect(logged).toContain("synthesis status could not be read");
    expect(logged).not.toContain("secret-project");
    expect(logged).not.toContain("/Users/");
  });
});
