/**
 * The export of the memory to one file (`MMU-memory-ui.md` MMU-FR-MMEF, MMU-FR-BRWB). The
 * file is made by the backend (`OKF-okf-exchange.md`).
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { memoryErrorMessage } from "../../api/memory";
import { logInfo, logWarn } from "../../logging";
import type { MemoryScope } from "../../types";
import { SettingsError } from "../settings/SettingsRow";
import { Modal } from "../TasksPanelParts";

const FILE = { author: "synthesis-memory.zip", project: "synthesis-project-memory.zip" };

export function MemoryExport({
  scope,
  returnFocus,
  onClose,
  onDone,
}: {
  scope: MemoryScope;
  returnFocus: HTMLElement | null;
  onClose: () => void;
  onDone: (done: { path: string; count: number }) => void;
}) {
  const [counts, setCounts] = useState<{ active: number; others: number } | null>(null);
  const [withOthers, setWithOthers] = useState(false);
  const [destination, setDestination] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const action = useRef<HTMLButtonElement>(null);
  // The button is disabled while it works, and so it loses the focus.
  useEffect(() => {
    if (error && !busy) action.current?.focus();
  }, [error, busy]);

  useEffect(() => {
    let live = true;
    api.listAgentMemory(scope, null, "").then(
      (all) => {
        const active = (all ?? []).filter(({ entry }) => entry.status === "active").length;
        if (live) setCounts({ active, others: (all ?? []).length - active });
      },
      (e) => live && setError(memoryErrorMessage(e)),
    );
    return () => {
      live = false;
    };
  }, [scope]);

  const choose = async () => {
    try {
      const picked = await api.browseForSavePath(FILE[scope]);
      if (picked === "cancelled") return;
      const { path } = picked.selected;
      setDestination(/\.zip$/i.test(path) ? path : `${path}.zip`);
      setError(null);
    } catch (e) {
      logWarn(["frontend"], "the save dialog could not open", { failure: "browse_failed" });
      setError(`The save dialog could not open: ${String(e)}`);
    }
  };
  const run = () => {
    if (destination === null || busy) return;
    setBusy(true);
    setError(null);
    api.exportAgentMemory(scope, withOthers, destination).then(
      (done) => {
        logInfo(["frontend"], "the memory was exported", { scope, entries: done.count });
        onDone(done);
      },
      (e) => {
        setError(memoryErrorMessage(e));
        setBusy(false);
      },
    );
  };
  const count = counts && counts.active + (withOthers ? counts.others : 0);
  const label = scope === "author" ? "Export memory" : "Export project memory";
  return (
    <Modal
      label={label}
      className="mem-dialog"
      returnFocus={returnFocus}
      closeOnScrim={false}
      onClose={() => !busy && onClose()}
    >
      <div className="modal__head">
        <span className="modal__title">{label}</span>
      </div>
      <div className="modal__body">
        <p>
          One file in the Open Knowledge Format
          {count !== null && `, with ${count === 1 ? "1 entry" : `${count} entries`}`}. Each entry is
          a Markdown text that any editor can open.
        </p>
        {counts !== null && counts.others > 0 && (
          <label className="mem-check">
            <input
              type="checkbox"
              checked={withOthers}
              disabled={busy}
              onChange={(e) => setWithOthers(e.target.checked)}
            />
            <span>
              Include replaced and forgotten entries ({counts.others})
            </span>
          </label>
        )}
        <div className="mem-field">
          <span id="memory-export-place">Destination</span>
          <div className="mem-field__line">
            <span
              className="mem-field__path"
              aria-labelledby="memory-export-place"
              title={destination ?? undefined}
            >
              {destination ?? "No destination chosen"}
            </span>
            <button
              type="button"
              className="btn btn--default btn--sm"
              disabled={busy}
              onClick={() => void choose()}
            >
              Choose…
            </button>
          </div>
        </div>
        <p>
          The file holds the text of the memory, and the names and GitHub account numbers of people.
          Anyone who has the file can read it.
        </p>
        {error && <SettingsError>{error}</SettingsError>}
      </div>
      <div className="modal__actions">
        <button type="button" className="btn btn--ghost" disabled={busy} onClick={onClose}>
          Cancel
        </button>
        <button
          ref={action}
          type="button"
          className="btn btn--primary"
          disabled={destination === null || busy}
          title={destination === null ? "Choose a destination first" : undefined}
          onClick={run}
        >
          Export
        </button>
      </div>
    </Modal>
  );
}
