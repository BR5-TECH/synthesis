import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, renderHook, waitFor } from "@testing-library/react";

import { useComputeNotices } from "./useComputeNotices";
import { failedDestroyRaise, noticeKey, onFailedDestroy } from "../state/computeNotices";
import { setWindowProjectId } from "../api/invoke";
import { resetLogBufferForTest } from "../logging";
import { resetToasts, visibleToasts } from "../state/toasts";
import { awsProvider } from "../test/computeFixtures";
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
let signIn: () => Promise<unknown>;

afterEach(() => {
  cleanup();
  setWindowProjectId(null);
});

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
    if (command === "list_compute_providers") return Promise.resolve([awsProvider()]);
    if (command === "start_compute_sign_in") return signIn();
    if (command === "save_compute_provider") return Promise.resolve(awsProvider());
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

  it("CLH-FR-QMTU: a window of an environment also shows the VMs of this computer", async () => {
    const own = notice({ id: "HostUnused:e", kind: "host_unused", names: ["acme-vm"], hourly: 0.48 });
    invokeMock.mockImplementation((command: string, args?: { onLaptop?: boolean }) =>
      command === "list_compute_notices"
        ? Promise.resolve(args?.onLaptop ? [notice({ id: "OrphansFound:own" }), own] : [])
        : Promise.resolve(),
    );
    setWindowProjectId("remote://c10d/home/s/acme");
    renderHook(() => useComputeNotices("remote://c10d/home/s/acme"));
    await waitFor(() => expect(visibleToasts().map((one) => one.title)).toEqual(["acme-vm has no project"]));
    const [vm] = visibleToasts();
    expect(vm.body).toContain("costs EUR 0.48/h");
    vm.link?.onActivate();
    expect(invokeMock).toHaveBeenCalledWith("open_settings_window", { section: "global/environments" });
  });

  it("RXU-FR-ORPT, RXU-FR-XJOD, RXU-FR-FYIR, CPV-FR-RMJP: the link of a missing sign-in signs in, and says what goes on", async () => {
    const login = notice({ id: "LoginRequired:d", kind: "login_required", names: ["d"], providerId: "cp-aws" });
    notices = [login];
    signIn = () => Promise.reject("sign_in_failed: The sign-in was refused.");
    renderHook(() => useComputeNotices("/dev/acme"));
    const toast = (title: string) => visibleToasts().find((shown) => shown.title === title);
    await waitFor(() => expect(toast("Sign in to AWS again")).toBeDefined());

    toast("Sign in to AWS again")?.link?.onActivate();
    await waitFor(() => expect(toast("The sign-in did not complete")).toBeDefined());
    // The notice stays while its cause does.
    expect(toast("Sign in to AWS again")).toBeDefined();

    signIn = () => Promise.resolve({ signInId: "s1", accounts: [] });
    toast("The sign-in did not complete")?.link?.onActivate();
    await waitFor(() => expect(toast("You are signed in to Amazon again")).toBeDefined());
    expect(toast("You are signed in to Amazon again")?.body).toBe(
      "The runs that stopped there continue by themselves.",
    );
    expect(toast("Sign in to AWS again")).toBeUndefined();
    const saved = invokeMock.mock.calls.find(([name]) => name === "save_compute_provider");
    expect(saved?.[1].provider).toMatchObject({ id: "cp-aws", signInId: "s1" });
  });
});
