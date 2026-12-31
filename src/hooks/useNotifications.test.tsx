import { describe, expect, it } from "vitest";

import { resolveActivation, type ActivationContext } from "./useNotifications";
import { mintAddress } from "../state/notificationAddress";

/**
 * Activation routing (`NTF-notifications.md` NTF-FR-17 / NTF-FR-19), covering
 * NTF-FR-16, NTF-FR-17 through NTF-FR-20.
 */

const PROJECT = "/dev/acme";
const WORKTREE = "/dev/acme";

const context = (over: Partial<ActivationContext> = {}): ActivationContext => ({
  projectKey: PROJECT,
  worktree: WORKTREE,
  fileExists: () => true,
  taskExists: () => true,
  ...over,
});

const address = (
  target: Parameters<typeof mintAddress>[2],
  project = PROJECT,
  worktree = WORKTREE,
) => mintAddress(project, worktree, target);

describe("routing an address that resolves (NTF-FR-17)", () => {
  it("opens each target kind the grammar admits", () => {
    // NTF-FR-16, NTF-FR-17 / TAB-FR-17 / NTF-FR-18, SNV-FR-45, SNV-FR-47 / NTF-FR-25, GLS-FR-27, and the routing half of
    // NTF-FR-03, NTF-FR-17.
    const cases: [Parameters<typeof mintAddress>[2], unknown][] = [
      [{ kind: "dashboard" }, { kind: "dashboard" }],
      [
        { kind: "file", path: "specifications/ui/RUN-runs.md" },
        { kind: "file", path: "specifications/ui/RUN-runs.md" },
      ],
      [
        { kind: "task", taskId: "d-1" },
        { kind: "task", taskId: "d-1" },
      ],
      [
        { kind: "panel", surface: "comments" },
        { kind: "panel", surface: "comments" },
      ],
      [
        { kind: "bottom", surface: "git" },
        { kind: "bottom", surface: "git" },
      ],
      [
        { kind: "settings", scope: "global", section: null },
        { kind: "settings", scope: "global", section: null },
      ],
      [
        { kind: "settings", scope: "project", section: null },
        { kind: "settings", scope: "project", section: null },
      ],
    ];

    for (const [target, expected] of cases) {
      const outcome = resolveActivation(address(target), context());
      expect(outcome, JSON.stringify(target)).toEqual({
        kind: "open",
        target: expected,
      });
    }
  });
});

describe("routing an address that does not resolve (NTF-FR-19)", () => {
  const isRefusal = (outcome: ReturnType<typeof resolveActivation>) => {
    expect(outcome.kind).toBe("state");
    // The statement never leaks the address into what the author reads.
    if (outcome.kind === "state") {
      expect(outcome.message).not.toContain("synthesis://");
      expect(outcome.message.length).toBeGreaterThan(0);
    }
  };

  it("changes nothing when the address names another project", () => {
    // NTF-FR-19, NTF-FR-20: no project is switched, and the distinction is named so the
    // author knows why nothing happened.
    const outcome = resolveActivation(
      address({ kind: "dashboard" }, "/dev/other"),
      context(),
    );
    isRefusal(outcome);
    expect(outcome).toEqual({
      kind: "state",
      message: "That notification points into a different project.",
    });
  });

  it("changes nothing when the address names another worktree", () => {
    // NTF-FR-19, NTF-FR-20: distinct from the project case, because they are different
    // situations to be in.
    const outcome = resolveActivation(
      address({ kind: "dashboard" }, PROJECT, "/dev/acme-other"),
      context(),
    );
    isRefusal(outcome);
    expect(outcome).toEqual({
      kind: "state",
      message: "That notification points into a different worktree.",
    });
  });

  it("changes nothing when no project is open", () => {
    // NTF-FR-19: the Project picker is left exactly as it is.
    const outcome = resolveActivation(
      address({ kind: "dashboard" }),
      context({ projectKey: null, worktree: null }),
    );
    isRefusal(outcome);
  });

  it("names a file that is no longer in the project", () => {
    // NTF-FR-19, NTF-FR-20: and names it by basename, which is what the author would
    // recognise from the tab strip.
    const outcome = resolveActivation(
      address({ kind: "file", path: "specifications/ui/RUN-runs.md" }),
      context({ fileExists: () => false }),
    );
    isRefusal(outcome);
    if (outcome.kind === "state") {
      expect(outcome.message).toContain("RUN-runs.md");
      expect(outcome.message).not.toContain("specifications/ui");
    }
  });

  it("refuses a task that no longer exists", () => {
    const outcome = resolveActivation(
      address({ kind: "task", taskId: "gone" }),
      context({ taskExists: () => false }),
    );
    isRefusal(outcome);
  });

  it("treats an unparseable payload exactly as an unreachable one", () => {
    // NTF-FR-19, NTF-FR-20: the difference is not one the author can act on, so it is not
    // one they are told about.
    for (const payload of ["", "gibberish", "synthesis://p/w/nope"]) {
      isRefusal(resolveActivation(payload, context()));
    }
  });

  it("checks the root before the target, so a stale file elsewhere is a root problem", () => {
    // A file address naming another worktree must report the worktree rather
    // than "no longer in the project" — the file may well still be there, just
    // not in the root being read.
    const outcome = resolveActivation(
      address({ kind: "file", path: "a.md" }, PROJECT, "/dev/other"),
      context({ fileExists: () => false }),
    );
    expect(outcome).toEqual({
      kind: "state",
      message: "That notification points into a different worktree.",
    });
  });

  it("never consults existence for a target that has none", () => {
    // A panel, a bottom surface, the Dashboard, and the settings tabs always
    // exist while a project is open — asking a file predicate about them would
    // be a category error, and a `false`-returning one must not block them.
    const ctx = context({
      fileExists: () => false,
      taskExists: () => false,
    });
    for (const target of [
      { kind: "dashboard" } as const,
      { kind: "panel", surface: "drafts" } as const,
      { kind: "bottom", surface: "logs" } as const,
      { kind: "settings", scope: "global", section: null } as const,
    ]) {
      expect(resolveActivation(address(target), ctx).kind).toBe("open");
    }
  });
});

// ---------------------------------------------------------------------------
// The hook itself (NTF-FR-16 / NTF-FR-17 / NTF-FR-18), not just its decision
// function. The dispatch switch is where a routed target actually reaches a
// surface, and NTF-FR-17, NTF-FR-18, SNV-FR-45, SNV-FR-47's "the vertical panel is untouched" is a claim about
// which handlers DON'T run.
// ---------------------------------------------------------------------------

import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, vi } from "vitest";
import { useNotifications, type ActivationHandlers } from "./useNotifications";
import { dismissToast, resetToasts, visibleToasts } from "../state/toasts";
import { NOTIFICATION_ACTIVATED } from "../events";
import {
  configureNotifications,
  postedAddresses,
  raiseNotification,
  resetNotifications,
  setNotificationPermissionGranted,
  setNotificationsEnabled,
} from "../state/notifications";

const listeners: ((e: { payload: unknown }) => void)[] = [];

vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, cb: (e: { payload: unknown }) => void) => {
    if (name === "notification-activated") listeners.push(cb);
    return Promise.resolve(() => {
      const i = listeners.indexOf(cb);
      if (i >= 0) listeners.splice(i, 1);
    });
  },
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string) =>
    Promise.resolve(cmd === "post_notification" ? { id: "notif-0" } : undefined),
}));

const fire = async (payload: string) => {
  await act(async () => {
    for (const l of [...listeners]) l({ payload: { id: "n1", key: "k", payload } });
  });
};

const handlers = (): ActivationHandlers & { calls: string[] } => {
  const calls: string[] = [];
  return {
    calls,
    openFile: (p) => calls.push(`file:${p}`),
    openTask: (d) => calls.push(`task:${d}`),
    openDashboard: () => calls.push("dashboard"),
    openPanelSurface: (s) => calls.push(`panel:${s}`),
    openBottomSurface: (s) => calls.push(`bottom:${s}`),
    openSettings: (address) => calls.push(`settings:${address}`),
    openRun: (r) => calls.push(`run:${r}`),
    openDiscussion: (d) => calls.push(`discussion:${d}`),
  };
};

beforeEach(() => {
  listeners.length = 0;
  resetToasts();
});
afterEach(cleanup);

describe("the hook dispatches an activation (NTF-FR-17 / NTF-FR-18)", () => {
  it("routes each target to exactly its own handler and no other", async () => {
    // NTF-FR-17, NTF-FR-18, SNV-FR-45, SNV-FR-47: "the vertical panel is untouched" / "the bottom panel is
    // untouched" are assertions about what did NOT run, which is why every case
    // checks the whole call list rather than just its own entry.
    const cases: [Parameters<typeof mintAddress>[2], string][] = [
      [{ kind: "dashboard" }, "dashboard"],
      [{ kind: "file", path: "a.md" }, "file:a.md"],
      [{ kind: "task", taskId: "d1" }, "task:d1"],
      [{ kind: "panel", surface: "comments" }, "panel:comments"],
      [{ kind: "bottom", surface: "git" }, "bottom:git"],
      // SWN-FR-HZWD: an address that names a scope and no section lands on the
      // first section of that scope; one that names a section lands on it.
      [
        { kind: "settings", scope: "global", section: null },
        "settings:global/appearance",
      ],
      [
        { kind: "settings", scope: "project", section: null },
        "settings:project/project",
      ],
      [
        { kind: "settings", scope: "global", section: "notifications" },
        "settings:global/notifications",
      ],
    ];
    for (const [target, expected] of cases) {
      listeners.length = 0;
      const h = handlers();
      const { result, unmount } = renderHook(() =>
        useNotifications(context(), h),
      );
      await act(async () => {});
      await fire(address(target));
      expect(h.calls, expected).toEqual([expected]);
      expect(visibleToasts()).toEqual([]);
      unmount();
    }
  });

  it("invokes no handler at all when the address cannot be reached", async () => {
    // NTF-FR-19: "changes nothing" is the requirement, so the observable is an
    // empty call list alongside the statement.
    const h = handlers();
    renderHook(() => useNotifications(context({ fileExists: () => false }), h));
    await act(async () => {});
    await fire(address({ kind: "file", path: "gone.md" }));
    expect(h.calls).toEqual([]);
    expect(visibleToasts()).toHaveLength(1);
    expect(visibleToasts()[0].title).toContain("gone.md");
  });

  it("NTF-FR-20, NTF-FR-HZNF: shows one Warn toast with no address and replaces it rather than stacking", async () => {
    const h = handlers();
    renderHook(() =>
      useNotifications(context({ projectKey: null, worktree: null }), h),
    );
    await act(async () => {});
    await fire(address({ kind: "dashboard" }));
    expect(visibleToasts()).toHaveLength(1);
    expect(visibleToasts()[0]).toMatchObject({
      key: "unreachable-address",
      level: "Warn",
      address: null,
    });
    const first = visibleToasts()[0].title;

    await fire("not an address at all");
    expect(visibleToasts()).toHaveLength(1);
    expect(visibleToasts()[0].title).not.toBe(first);
    dismissToast("unreachable-address");
    expect(visibleToasts()).toEqual([]);
  });

  it("keeps one subscription across a project change rather than resubscribing", async () => {
    // The comment in the hook calls this load-bearing: an activation landing
    // while the listener was being torn down and rebuilt would be lost, and a
    // notification clicked once has no second chance.
    const h = handlers();
    const { rerender } = renderHook(
      ({ key }: { key: string }) =>
        useNotifications(context({ projectKey: key, worktree: key }), h),
      { initialProps: { key: "/dev/a" } },
    );
    await act(async () => {});
    expect(listeners).toHaveLength(1);

    rerender({ key: "/dev/b" });
    await act(async () => {});
    expect(listeners).toHaveLength(1);

    // And it routes against the CURRENT project, not the one it subscribed with.
    await fire(mintAddress("/dev/b", "/dev/b", { kind: "dashboard" }));
    expect(h.calls).toEqual(["dashboard"]);
  });

  it("NTF-FR-LBYK: a discussion address reveals that discussion", async () => {
    const h = handlers();
    renderHook(() => useNotifications(context(), h));
    await act(async () => {});
    await fire(address({ kind: "discussion", discussionId: "d1" }));
    expect(h.calls).toEqual(["discussion:d1"]);
  });

  it("stops tracking the notification the activation consumed", async () => {
    // NTD-FR-10 already withdrew it backend-side, so the facility must forget
    // it too — otherwise NTF-FR-14 would later ask the backend to withdraw an
    // id that is long gone the next time the author reached that target.
    const addr = address({ kind: "dashboard" });
    resetNotifications();
    configureNotifications({
      snapshot: () => ({
        focused: false,
        mainFocused: false,
        projectKey: PROJECT,
        worktree: WORKTREE,
        activeTarget: null,
        visiblePanelSurface: null,
        visibleBottomSurface: null,
    visibleRun: null,
    // SWN-FR-05 / NTF-FR-08: no settings child window is open.
    settingsWindowOpen: false,
      }),
      resolveTab: () => null,
    });
    setNotificationsEnabled(true);
    setNotificationPermissionGranted(true);
    await raiseNotification({
      key: "k",
      level: "Info",
      title: "t",
      body: "b",
      address: addr,
    });
    expect(postedAddresses()).toEqual([addr]);

    const h = handlers();
    renderHook(() => useNotifications(context(), h));
    await act(async () => {});
    await fire(addr);
    expect(h.calls).toEqual(["dashboard"]);
    expect(postedAddresses()).toEqual([]);
  });

  it("tears the subscription down on unmount", async () => {
    const h = handlers();
    const { unmount } = renderHook(() => useNotifications(context(), h));
    await act(async () => {});
    expect(listeners).toHaveLength(1);
    unmount();
    expect(listeners).toHaveLength(0);
  });
});
