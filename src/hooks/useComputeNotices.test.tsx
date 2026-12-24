import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, renderHook, waitFor } from "@testing-library/react";

import { useComputeNotices } from "./useComputeNotices";
import { failedDestroyRaise, noticeKey, onFailedDestroy } from "../state/computeNotices";
import { resetLogBufferForTest } from "../logging";
import { resetToasts, visibleToasts } from "../state/toasts";
import type { ComputeNotice } from "../types/compute";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
let changed: () => void;
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: () => void) => {
    if (name === "compute-notices-changed") changed = handler;
    return Promise.resolve(() => {});
  },
}));

const notice = (over: Partial<ComputeNotice>): ComputeNotice => ({
  id: "OrphansFound:a,b",
  kind: "orphans_found",
  names: ["a", "b"],
  projectName: "",
  hourly: 0.024,
  currency: "EUR",
  ...over,
});

let notices: ComputeNotice[];

afterEach(cleanup);

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  notices = [notice({})];
  invokeMock.mockReset();
  invokeMock.mockImplementation((command: string) => {
    if (command === "append_log_records" || command === "open_settings_window") {
      return Promise.resolve();
    }
    if (command === "list_compute_notices") return Promise.resolve(notices);
    return Promise.reject(new Error(`unexpected command ${command}`));
  });
});

describe("the notices of the VMs", () => {
  it("RXU-FR-ORPT, CPV-FR-AGSD: with a project open, each notice shows one time with a link, and a failed delete is reported to the raising surface", async () => {
    const failed: ComputeNotice[] = [];
    const stop = onFailedDestroy((reported) => failed.push(reported));
    const { rerender } = renderHook(({ project }) => useComputeNotices(project), {
      initialProps: { project: null as string | null },
    });
    expect(invokeMock.mock.calls.map(([name]) => name)).not.toContain("list_compute_notices");

    rerender({ project: "/dev/acme" });

    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    expect(visibleToasts()[0].body).toContain("2 VMs with no record here cost EUR 0.0240/h");
    visibleToasts()[0].link?.onActivate();
    expect(invokeMock).toHaveBeenCalledWith("open_settings_window", { section: "global/compute" });

    notices = [
      ...notices,
      notice({ id: "DestroyFailed:c", kind: "destroy_failed", names: ["c"], hourly: 0.012 }),
    ];
    changed();
    await waitFor(() => expect(visibleToasts()).toHaveLength(2));
    expect(visibleToasts().map((toast) => toast.revision)).toEqual([0, 0]);
    expect(failed.map((reported) => reported.names)).toEqual([["c"]]);
    // The raise replaces the toast, and a click on it opens the same section.
    const raise = failedDestroyRaise(failed[0], "/dev/acme", "/dev/acme");
    expect(visibleToasts().map((toast) => toast.key)).toContain(raise.key);
    expect(raise.level).toBe("Error");
    expect(raise.address).toContain("settings/global/compute");
    stop();

    // A notice that ended shows again when its cause comes back.
    const login = notice({ id: "LoginRequired:d", kind: "login_required", names: ["d"] });
    const toast = () => visibleToasts().find((shown) => shown.key === noticeKey(login));
    const asked = () => invokeMock.mock.calls.filter(([n]) => n === "list_compute_notices").length;
    notices = [login];
    changed();
    await waitFor(() => expect(toast()?.revision).toBe(0));
    expect(toast()?.body).toContain("cannot reach 1 VM at AWS");
    notices = [];
    const before = asked();
    changed();
    await waitFor(() => expect(asked()).toBe(before + 1));
    notices = [login];
    changed();
    await waitFor(() => expect(toast()?.revision).toBe(1));
  });
});
