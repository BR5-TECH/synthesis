/**
 * The status of the `synthesis` branch store (`SSC-synthesis-status-chrome.md`
 * SSC-FR-HYVR, SSC-FR-XSEK): read once when the project window mounts, then
 * followed through `synthesis-status-changed`. The event of another project is
 * dropped by `listenProject`. No poll.
 */
import { useCallback, useEffect, useState } from "react";
import { getSynthesisStatus } from "../api";
import { onSynthesisStatusChanged } from "../events";
import { logWarn } from "../logging";
import type { SynthesisStatus } from "../types";

export function useSynthesisStatus(): {
  status: SynthesisStatus | null;
  /** Take a status an action answered with, unless an event is newer. */
  apply: (status: SynthesisStatus) => void;
} {
  const [status, setStatus] = useState<SynthesisStatus | null>(null);

  const apply = useCallback((next: SynthesisStatus) => setStatus(next), []);

  useEffect(() => {
    let cancelled = false;
    // An event that arrives before the read answers is newer than the read.
    let fromEvent = false;
    const unlisten = onSynthesisStatusChanged((next) => {
      if (cancelled) return;
      fromEvent = true;
      setStatus(next);
    });
    getSynthesisStatus()
      .then((first) => {
        if (!cancelled && !fromEvent) setStatus(first);
      })
      .catch(() => {
        // SSC-FR-XSEK: no text, and a record with no path and no content.
        logWarn(["frontend", "backend"], "synthesis status could not be read", {});
      });
    return () => {
      cancelled = true;
      void unlisten.then((fn) => fn()).catch(() => undefined);
    };
  }, []);

  return { status, apply };
}
