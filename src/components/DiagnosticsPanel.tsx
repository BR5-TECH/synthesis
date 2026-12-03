/**
 * The Diagnostics panel (`specifications/ui/DGN-diagnostics.md`).
 *
 * A centred modal overlay in the shared `.scrim` / `.modal` chrome, on the
 * terms of the About panel (DGN-FR-VFQL). It runs the read-only checks of the
 * backend, shows each section with its rows, and copies a plain-text report.
 * The shell mounts it only while it is open, so each opening runs the checks
 * again and keeps no result after it closes (DGN-FR-WGRD).
 */
import { useCallback, useEffect, useRef, useState } from "react";

import { runDiagnostics } from "../api";
import { logDebug, logWarn } from "../logging";
import { showToast } from "../state/toasts";
import type { DiagnosticSection, DiagnosticStatus } from "../types";
import { Icon } from "./icons";

const FOCUSABLE = "button:not([disabled])";

/** DGN-FR-IELK: the word of each status. */
export const STATUS_WORD: Record<DiagnosticStatus, string> = {
  ok: "OK",
  warn: "Warning",
  fail: "Failed",
  info: "Info",
};

function StatusIcon({ status }: { status: DiagnosticStatus }) {
  switch (status) {
    case "ok":
      return <Icon.Check size={12} />;
    case "warn":
      return <Icon.AlertTriangle size={12} />;
    case "fail":
      return <Icon.ErrorCircle size={12} />;
    case "info":
      return <Icon.Info size={12} />;
  }
}

/** DGN-FR-GVHN: the plain-text report of a run. */
export function diagnosticsReport(sections: DiagnosticSection[], ranAt: Date): string {
  const lines = ["Synthesis diagnostics", ranAt.toISOString()];
  for (const section of sections) {
    lines.push("", section.title);
    for (const item of section.items) {
      lines.push(`${item.label}: ${item.value} [${STATUS_WORD[item.status]}]`);
    }
  }
  return `${lines.join("\n")}\n`;
}

type RunState =
  | { kind: "running" }
  | { kind: "failed" }
  | { kind: "done"; sections: DiagnosticSection[]; ranAt: Date };

interface DiagnosticsPanelProps {
  onClose: () => void;
}

export function DiagnosticsPanel({ onClose }: DiagnosticsPanelProps) {
  const dialogRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const [state, setState] = useState<RunState>({ kind: "running" });
  const live = useRef(true);

  // DGN-FR-ENCK, DGN-FR-ASPI, DGN-FR-SZXO: one call of the checks. A result
  // that arrives after the panel closed is dropped.
  const run = useCallback(() => {
    setState({ kind: "running" });
    runDiagnostics().then(
      (sections) => {
        if (live.current) setState({ kind: "done", sections, ranAt: new Date() });
      },
      (err: unknown) => {
        logWarn(["frontend"], "diagnostics could not run", { reason: String(err) });
        if (live.current) setState({ kind: "failed" });
      },
    );
  }, []);

  useEffect(() => {
    live.current = true;
    run();
    return () => {
      live.current = false;
    };
  }, [run]);

  // DGN-FR-NYER: focus moves into the panel and goes back on close, as the
  // About panel does it.
  useEffect(() => {
    const opener = document.activeElement;
    closeRef.current?.focus();
    return () => {
      const resting =
        document.activeElement === null || document.activeElement === document.body;
      if (resting && opener instanceof HTMLElement && opener.isConnected) opener.focus();
    };
  }, []);

  // DGN-FR-NYER: Escape closes the panel, and Tab stays inside it.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        onClose();
        return;
      }
      if (e.key !== "Tab") return;
      const dialog = dialogRef.current;
      if (!dialog) return;
      const items = Array.from(dialog.querySelectorAll<HTMLElement>(FOCUSABLE));
      if (items.length === 0) return;
      const first = items[0];
      const last = items[items.length - 1];
      const active = document.activeElement;
      if (!(active instanceof Node) || !dialog.contains(active)) {
        e.preventDefault();
        (e.shiftKey ? last : first).focus();
      } else if (e.shiftKey && active === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && active === last) {
        e.preventDefault();
        first.focus();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [onClose]);

  // DGN-FR-GVHN, DGN-FR-HSZD: the report goes to the clipboard. The record
  // names the number of rows and no value.
  const copy = async () => {
    if (state.kind !== "done") return;
    const rows = state.sections.reduce((n, s) => n + s.items.length, 0);
    const text = diagnosticsReport(state.sections, state.ranAt);
    try {
      if (!navigator.clipboard?.writeText) throw new Error("no clipboard");
      await navigator.clipboard.writeText(text);
      logDebug(["frontend"], "diagnostics report copied", { rows });
      showToast({ key: "diagnostics-copy", level: "Info", title: "Report copied.", body: "", address: null });
    } catch (err) {
      logWarn(["frontend"], "diagnostics report could not be copied", { rows, reason: String(err) });
      showToast({
        key: "diagnostics-copy",
        level: "Error",
        title: "The report could not be copied.",
        body: "",
        address: null,
      });
    }
  };

  const busy = state.kind === "running";

  return (
    <div className="scrim">
      <div
        ref={dialogRef}
        className="modal diagnostics-panel"
        role="dialog"
        aria-modal="true"
        aria-label="Diagnostics"
      >
        <div className="modal__head">
          <div className="modal__title">Diagnostics</div>
          <button
            ref={closeRef}
            className="btn btn--ghost btn--icon btn--sm"
            aria-label="Close"
            onClick={onClose}
          >
            <Icon.X size={12} />
          </button>
        </div>
        <div className="modal__body diagnostics-panel__body" aria-busy={busy}>
          {state.kind === "running" && (
            <p className="diagnostics-panel__state" role="status">
              Running checks…
            </p>
          )}
          {state.kind === "failed" && (
            <div className="diagnostics-panel__state" role="alert">
              <p>The checks could not run.</p>
              <button className="btn btn--default btn--sm" onClick={run}>
                Retry
              </button>
            </div>
          )}
          {state.kind === "done" &&
            state.sections.map((section) => (
              <section
                key={section.id}
                className="diagnostics-panel__section"
                aria-labelledby={`diagnostics-${section.id}`}
              >
                <h3 id={`diagnostics-${section.id}`} className="diagnostics-panel__title">
                  {section.title}
                </h3>
                <ul className="diagnostics-panel__rows">
                  {section.items.map((item, index) => (
                    <li
                      key={`${item.label}-${index}`}
                      className={`diagnostics-panel__row diagnostics-panel__row--${item.status}`}
                      aria-label={`${item.label}, ${item.value}, ${STATUS_WORD[item.status]}`}
                    >
                      <span className="diagnostics-panel__label">{item.label}</span>
                      <span className="diagnostics-panel__value">{item.value}</span>
                      <span className="diagnostics-panel__status">
                        <StatusIcon status={item.status} />
                        {STATUS_WORD[item.status]}
                      </span>
                    </li>
                  ))}
                </ul>
              </section>
            ))}
        </div>
        <div className="modal__actions">
          <button className="btn btn--default btn--sm" onClick={run} disabled={busy}>
            Run again
          </button>
          <button
            className="btn btn--primary btn--sm"
            onClick={() => void copy()}
            disabled={state.kind !== "done"}
          >
            Copy report
          </button>
        </div>
      </div>
    </div>
  );
}
