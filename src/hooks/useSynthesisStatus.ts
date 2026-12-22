/**
 * The status of the `synthesis` branch store (`SSC-synthesis-status-chrome.md`
 * SSC-FR-HYVR, SSC-FR-XSEK): read once when the project window mounts, then
 * followed through `synthesis-status-changed`. The event of another project is
 * dropped by `listenProject`. No poll.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { getSynthesisStatus } from "../api";
import { onSynthesisStatusChanged } from "../events";
import { logWarn } from "../logging";
import type { SynthesisStatus } from "../types";

/** A status holds both parts. Anything else is no status, so the control stays silent. */
function isStatus(value: unknown): value is SynthesisStatus {
  const status = value as Partial<SynthesisStatus> | null | undefined;
  return (
    typeof status === "object" &&
    status !== null &&
    typeof status.migration === "object" &&
    status.migration !== null &&
    typeof status.sync === "object" &&
    status.sync !== null
  );
}

export function useSynthesisStatus(): {
  status: SynthesisStatus | null;
  /**
   * Call before an action. The returned function takes the status that the
   * action answered with, unless an event came in between and is newer.
   */
  begin: () => (status: SynthesisStatus) => void;
} {
  const [status, setStatus] = useState<SynthesisStatus | null>(null);

  const events = useRef(0);

  const begin = useCallback(() => {
    const before = events.current;
    return (next: SynthesisStatus) => {
      if (events.current === before && isStatus(next)) setStatus(next);
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    // An event that arrives before the read answers is newer than the read.
    let fromEvent = false;
    const unlisten = onSynthesisStatusChanged((next) => {
      if (cancelled || !isStatus(next)) return;
      fromEvent = true;
      events.current += 1;
      setStatus(next);
    });
    getSynthesisStatus()
      .then((first) => {
        if (!cancelled && !fromEvent && isStatus(first)) setStatus(first);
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

  return { status, begin };
}
