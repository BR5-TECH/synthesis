import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, renderHook, waitFor } from "@testing-library/react";

import { ORPHAN_MACHINES_KEY, useOrphanMachinesToast } from "./useOrphanMachinesToast";
import { resetToasts, visibleToasts } from "../state/toasts";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

afterEach(cleanup);

beforeEach(() => {
  resetToasts();
  invokeMock.mockReset();
  invokeMock.mockImplementation((command: string) => {
    if (command === "append_log_records") return Promise.resolve();
    if (command === "list_orphan_machines") return Promise.resolve([{}, {}]);
    return Promise.reject(new Error(`unexpected command ${command}`));
  });
});

describe("the toast of VMs with no record", () => {
  it("RXU-FR-ORPT: with a project open, it says how many and names the Compute section", async () => {
    const { rerender } = renderHook(({ project }) => useOrphanMachinesToast(project), {
      initialProps: { project: null as string | null },
    });
    expect(invokeMock.mock.calls.map(([name]) => name)).not.toContain("list_orphan_machines");

    rerender({ project: "/dev/acme" });

    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    expect(visibleToasts()[0]).toMatchObject({ key: ORPHAN_MACHINES_KEY, level: "Warn" });
    expect(visibleToasts()[0].body).toContain("2 VMs have no record");
    expect(visibleToasts()[0].body).toContain("Compute");
  });
});
