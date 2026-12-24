/**
 * The toasts of what the author must hear about the VMs (RXU-FR-ORPT). The main
 * window alone mounts this hook. The backend holds the notices, so the hook
 * reads them when a project opens and on each change, and misses none that came
 * before it.
 */
import { useEffect } from "react";

import { listComputeNotices, openSettingsWindow } from "../api";
import { onComputeNoticesChanged } from "../computeEvents";
import { logDebug, logWarn } from "../logging";
import { formatSectionAddress } from "../settingsWindow";
import { noticeKey, noticeText, reportFailedDestroy } from "../state/computeNotices";
import { showToast } from "../state/toasts";
import type { ComputeNotice } from "../types/compute";

function openComputeSettings(): void {
  void openSettingsWindow(formatSectionAddress("global", "compute")).catch((reason) => {
    logWarn(["frontend"], "compute settings could not be opened", { error: String(reason) });
  });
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
    link: { label: "Open Compute settings", onActivate: openComputeSettings },
  });
  if (notice.kind === "destroy_failed") reportFailedDestroy(notice);
}

export function useComputeNotices(projectKey: string | null): void {
  useEffect(() => {
    // The opening of a project clears every toast, so the hook waits for one.
    if (projectKey === null) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    const shown = new Set<string>();
    const read = () =>
      listComputeNotices()
        .then((notices) => {
          if (cancelled) return;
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
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [projectKey]);
}
