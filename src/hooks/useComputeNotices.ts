/**
 * The toasts of what the author must hear about the VMs (RXU-FR-ORPT). The main
 * window alone mounts this hook. The backend holds the notices, so the hook
 * reads them when a project opens and on each change, and misses none that came
 * before it.
 */
import { useEffect } from "react";

import {
  cancelComputeSignIn,
  listComputeNotices,
  listComputeProviders,
  listNoticesOfLaptop,
  onCloudHostsChanged,
  openSettingsWindow,
  startComputeSignIn,
} from "../api";
import { computeErrorCode, computeErrorMessage, RUNS_CONTINUE } from "../components/compute/computeText";
import { signInAgain } from "../components/compute/signInAgain";
import { onComputeNoticesChanged } from "../computeEvents";
import { logDebug, logWarn } from "../logging";
import { formatSectionAddress } from "../settingsWindow";
import { windowEnvironment } from "../state/environmentAddress";
import { noticeKey, noticeText, reportFailedDestroy } from "../state/computeNotices";
import { dismissToast, showToast, type ToastLink } from "../state/toasts";
import type { ComputeNotice } from "../types/compute";

function openSection(section: "compute" | "environments"): void {
  void openSettingsWindow(formatSectionAddress("global", section)).catch((reason) => {
    logWarn(["frontend"], "compute settings could not be opened", { error: String(reason) });
  });
}

/** RXU-FR-XJOD: the link of a missing sign-in is the sign-in itself. */
async function signInFrom(notice: ComputeNotice, providerId: string): Promise<void> {
  const key = `compute-sign-in:${providerId}`;
  const link = {
    label: "Sign in again",
    onActivate: () => void signInFrom(notice, providerId),
  };
  try {
    const provider = (await listComputeProviders()).find((one) => one.id === providerId);
    if (!provider) throw new Error("provider_missing: This provider does not exist any more.");
    showToast(
      {
        key,
        level: "Info",
        title: "Approve the sign-in in your browser",
        body: provider.label,
        address: null,
        link: {
          label: "Cancel the sign-in",
          onActivate: () => void cancelComputeSignIn().catch(() => {}),
        },
      },
      { priority: true },
    );
    await signInAgain(provider, startComputeSignIn);
    dismissToast(noticeKey(notice));
    showToast(
      {
        key,
        level: "Info",
        title: `You are signed in to ${provider.label} again`,
        body: RUNS_CONTINUE,
        address: null,
      },
      { priority: true },
    );
  } catch (reason) {
    const code = computeErrorCode(reason);
    logWarn(["frontend", "remote"], "a sign-in from a notice did not complete", { code });
    if (code === "cancelled") dismissToast(key);
    else
      showToast(
        {
          key,
          level: "Error",
          title: "The sign-in did not complete",
          body: computeErrorMessage(reason),
          address: null,
          link,
        },
        { priority: true },
      );
  }
}

function linkOf(notice: ComputeNotice): ToastLink {
  const { kind, providerId } = notice;
  if (kind === "login_required" && providerId)
    return { label: "Sign in again", onActivate: () => void signInFrom(notice, providerId) };
  // CLH-FR-QMTU: the VMs of the author are with the environments.
  return kind === "host_unused"
    ? { label: "Open Environments settings", onActivate: () => openSection("environments") }
    : { label: "Open Compute settings", onActivate: () => openSection("compute") };
}

function show(notice: ComputeNotice): void {
  logWarn(["frontend", "remote"], "compute notice shown", {
    kind: notice.kind,
    count: notice.names.length,
  });
  showToast({
    key: noticeKey(notice),
    ...noticeText(notice),
    address: null,
    link: linkOf(notice),
  });
  if (notice.kind === "destroy_failed") reportFailedDestroy(notice);
}

/** CLH-FR-QMTU: the VMs of the author belong to this computer, and the others to the environment. */
async function readNotices(): Promise<ComputeNotice[]> {
  const notices = await listComputeNotices();
  if (windowEnvironment() === null) return notices;
  const own = await listNoticesOfLaptop();
  return [...notices, ...own.filter(({ kind }) => kind === "host_unused")];
}

export function useComputeNotices(projectKey: string | null): void {
  useEffect(() => {
    // The opening of a project clears every toast, so the hook waits for one.
    if (projectKey === null) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    const shown = new Set<string>();
    /** The last read. An earlier answer would show a notice that ended. */
    let latest = 0;
    const read = () => {
      const turn = ++latest;
      return readNotices()
        .then((notices) => {
          if (cancelled || turn !== latest) return;
          // A notice that ended shows again when its cause comes back.
          const held = new Set(notices.map((notice) => notice.id));
          for (const id of [...shown]) if (!held.has(id)) shown.delete(id);
          for (const notice of notices) {
            if (shown.has(notice.id)) continue;
            shown.add(notice.id);
            show(notice);
          }
        })
        .catch((reason) =>
          logDebug(["frontend", "remote"], "compute notices not read", { error: String(reason) }),
        );
    };
    onComputeNoticesChanged(() => void read())
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch((reason) =>
        logDebug(["frontend", "remote"], "compute notice events not available", {
          error: String(reason),
        }),
      );
    void read();
    // A window of an environment does not hear the notices of this computer.
    let stopHosts: (() => void) | undefined;
    if (windowEnvironment() !== null)
      onCloudHostsChanged(() => void read())
        .then((stop) => {
          if (cancelled) stop();
          else stopHosts = stop;
        })
        .catch((reason) =>
          logDebug(["frontend", "remote"], "cloud host events not available", {
            error: String(reason),
          }),
        );
    return () => {
      cancelled = true;
      stopHosts?.();
      unlisten?.();
    };
  }, [projectKey]);
}
