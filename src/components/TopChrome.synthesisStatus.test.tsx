import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetAppPreferencesCache } from "../state/appPreferences";
import { resetLogBufferForTest } from "../logging";
import { resetToasts } from "../state/toasts";
import { createEventBus } from "../test/searchEvents";
import { Harness, topChromeInvoke } from "../test/topChromeHarness";
import { QUIET, withSync } from "../test/synthesisStatusHarness";
import type { SynthesisStatus } from "../types";

// SNV-FR-59 / SSC-FR-AXMD: the synthesis status control sits in the trailing
// cluster of the top chrome, immediately before the agents control.
const bus = createEventBus();
const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: (ev: { payload: unknown }) => void) =>
    bus.listen(name, handler),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: async () => null }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    setResizable: async () => {},
    setMaximizable: async () => {},
    setSize: async () => {},
    isMaximized: async () => false,
    unmaximize: async () => {},
  }),
  LogicalSize: class {
    constructor(
      public width: number,
      public height: number,
    ) {}
  },
}));

function answerWith(status: SynthesisStatus) {
  const base = topChromeInvoke([]);
  invokeMock.mockImplementation((cmd: string) =>
    cmd === "get_synthesis_status" ? Promise.resolve(status) : base(cmd),
  );
}

beforeEach(() => {
  resetAppPreferencesCache();
  resetLogBufferForTest();
  resetToasts();
  bus.reset();
  invokeMock.mockReset();
});
afterEach(cleanup);

describe("top chrome synthesis status (SNV-FR-59, SSC-FR-AXMD)", () => {
  it("SSC-FR-AXMD: the control comes immediately before the agents control in the trailing cluster", async () => {
    answerWith(withSync({ state: "failed" }));
    render(<Harness />);
    const status = await screen.findByTestId("chrome-synthesis-status");
    const agents = screen.getByTestId("chrome-agents-control");
    // The agents control sits in its own wrapper, so compare the wrappers.
    const wrapper = agents.parentElement as HTMLElement;
    expect(status.nextElementSibling).toBe(wrapper);
    expect(status.parentElement).toBe(wrapper.parentElement);
    expect(status.parentElement?.className).toBe("top-chrome__right");
  });

  it("SSC-FR-AXMD: with nothing to say the cluster holds no element of the control", async () => {
    answerWith(QUIET);
    render(<Harness />);
    await screen.findByTestId("chrome-agents-control");
    await waitFor(() =>
      expect(invokeMock.mock.calls.some((c) => c[0] === "get_synthesis_status")).toBe(true),
    );
    expect(screen.queryByTestId("chrome-synthesis-status")).not.toBeInTheDocument();
  });

  it("SSC-FR-KDZY: opening the panel tells the shell that an overlay opens", async () => {
    answerWith(withSync({ state: "failed" }));
    const opening = vi.fn();
    render(<Harness onOverlayOpening={opening} />);
    const button = await screen.findByRole("button", {
      name: "Drafts not pushed, will retry",
    });
    await userEvent.click(button);
    expect(await screen.findByRole("dialog", { name: "Synthesis branch status" })).toBeInTheDocument();
    expect(opening).toHaveBeenCalled();
  });
});
