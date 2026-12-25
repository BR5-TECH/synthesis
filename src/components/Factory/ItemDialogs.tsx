/**
 * The two small dialogs of a plan item: **Put on the shelf…**
 * (`RMP-roadmap-proposal.md` RMP-FR-XJCP, `WQU-work-queue.md` WQU-FR-MMNV,
 * `HLE-hld-editor.md` HLE-FR-VWFZ) and **Waits for another project…**
 * (WQU-FR-LVUN).
 */
import { useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { factoryErrorCode, factoryErrorMessage } from "../../state/factoryErrors";
import { showFactoryDone, showFactoryRefusal } from "../../state/factoryToasts";
import type { FactoryState, ShelfEntry, ShelfTarget } from "../../types";
import { Modal } from "../DraftsPanelParts";

/** FOR-FR-YVJQ: the longest note, in characters. */
const MAX_NOTE = 200;

/** The entry of a target, or null where it is not on the shelf itself. */
export function shelfEntryOf(shelf: readonly ShelfEntry[], target: ShelfTarget): ShelfEntry | null {
  const same = (t: ShelfTarget) =>
    t.kind === "item"
      ? target.kind === "item" && t.itemId === target.itemId
      : target.kind === "hld_feature" && t.featureId === target.featureId;
  return shelf.find((e) => same(e.target)) ?? null;
}

/** The note and the date of an entry, in words. */
export function shelfWords(entry: ShelfEntry): string {
  return [entry.note, entry.until ? `look again on ${entry.until}` : null].filter(Boolean).join(" · ");
}

/** FOR-FR-YVJQ: take a target off the shelf. */
export async function takeOffShelf(target: ShelfTarget, onState?: (state: FactoryState) => void): Promise<void> {
  try {
    const next = await api.setFactoryShelf(target, null);
    logInfo(["frontend"], "factory shelf changed", { on: false, target: target.kind });
    onState?.(next);
    showFactoryDone("Off the shelf", target.kind === "item" ? "Approved work continues." : undefined);
  } catch (e) {
    logWarn(["frontend"], "factory shelf refused", { on: false, code: factoryErrorCode(e) });
    showFactoryRefusal("Still on the shelf", e);
  }
}

export function ShelfDialog({
  target,
  name,
  onClose,
  onState,
  returnFocus,
}: {
  target: ShelfTarget;
  name: string;
  onClose: () => void;
  onState?: (state: FactoryState) => void;
  /** What takes the focus back, where the opener is a menu that closed. */
  returnFocus?: HTMLElement | null;
}) {
  // FOR-FR-RUMU: only an entry of a plan item holds work.
  const ofHld = target.kind === "hld_feature";
  const [note, setNote] = useState("");
  const [until, setUntil] = useState("");
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  const put = async () => {
    if (busy) return;
    setBusy(true);
    setRefusal(null);
    try {
      const next = await api.setFactoryShelf(target, { note: note.trim() || null, until: until || null });
      logInfo(["frontend"], "factory shelf changed", { on: true, target: target.kind });
      onState?.(next);
      showFactoryDone("On the shelf", ofHld ? "It is no gap of the plan now." : "Nothing of it starts. A run that works now goes on.");
      onClose();
    } catch (e) {
      logWarn(["frontend"], "factory shelf refused", { on: true, code: factoryErrorCode(e) });
      setRefusal(factoryErrorMessage(e));
      setBusy(false);
    }
  };
  const title = `Put ${name} on the shelf`;
  return (
    <Modal label={title} onClose={onClose} returnFocus={returnFocus} closeOnScrim={false}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void put();
        }}
      >
        <div className="modal__head">
          <h2 className="modal__title">{title}</h2>
        </div>
        <div className="modal__body fac-dialog">
          <p className="fac-dialog__lead">
            {ofHld
              ? "It is no gap of the plan, and nothing reminds you of it before the date. Work that is in the plan already goes on."
              : "Nothing of it starts, and it asks you nothing. It keeps its approval."}
          </p>
          <label className="fac-dialog__field">
            <span>Note (optional)</span>
            <input className="input" value={note} maxLength={MAX_NOTE} autoFocus onChange={(e) => setNote(e.target.value)} />
          </label>
          <label className="fac-dialog__field">
            <span>Remind me on (optional)</span>
            <input className="input" type="date" value={until} onChange={(e) => setUntil(e.target.value)} />
          </label>
          {refusal && (
            <p className="fac-dialog__error" role="alert">
              {refusal}
            </p>
          )}
        </div>
        <div className="modal__actions">
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn--primary" disabled={busy}>
            Put on the shelf
          </button>
        </div>
      </form>
    </Modal>
  );
}

/** WQU-FR-LVUN: apply one external blocker, on the plan as it is now. */
async function applyBlocker(kind: "add_external_blocker" | "remove_external_blocker", itemId: string, url: string): Promise<FactoryState> {
  const { planRevision } = await api.getFactoryState();
  const next = await api.applyQueueChange([{ kind, itemId, url }], planRevision);
  logInfo(["frontend"], "external blocker changed", { kind });
  return next;
}

export async function removeExternalBlocker(itemId: string, url: string, onState?: (state: FactoryState) => void): Promise<void> {
  try {
    onState?.(await applyBlocker("remove_external_blocker", itemId, url));
    showFactoryDone("The wait for the other project is removed");
  } catch (e) {
    logWarn(["frontend"], "external blocker refused", { kind: "remove", code: factoryErrorCode(e) });
    showFactoryRefusal("The wait was not removed", e);
  }
}

export function ExternalBlockerDialog({
  itemId,
  name,
  onClose,
  onState,
  returnFocus,
}: {
  itemId: string;
  name: string;
  onClose: () => void;
  onState?: (state: FactoryState) => void;
  /** What takes the focus back, where the opener is a menu that closed. */
  returnFocus?: HTMLElement | null;
}) {
  const [url, setUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  const add = async () => {
    if (busy || url.trim() === "") return;
    setBusy(true);
    setRefusal(null);
    try {
      onState?.(await applyBlocker("add_external_blocker", itemId, url.trim()));
      showFactoryDone(`${name} waits for the other project`);
      onClose();
    } catch (e) {
      logWarn(["frontend"], "external blocker refused", { kind: "add", code: factoryErrorCode(e) });
      setRefusal(factoryErrorMessage(e));
      setBusy(false);
    }
  };
  const title = `${name} waits for another project`;
  return (
    <Modal label={title} onClose={onClose} returnFocus={returnFocus} closeOnScrim={false}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void add();
        }}
      >
        <div className="modal__head">
          <h2 className="modal__title">{title}</h2>
        </div>
        <div className="modal__body fac-dialog">
          <p className="fac-dialog__lead">It starts after the issue closes. GitHub shows the issue as a blocker.</p>
          <label className="fac-dialog__field">
            <span>Address of the issue</span>
            <input
              className="input"
              type="url"
              value={url}
              autoFocus
              placeholder="Paste the GitHub address"
              onChange={(e) => setUrl(e.target.value)}
            />
          </label>
          {refusal && (
            <p className="fac-dialog__error" role="alert">
              {refusal}
            </p>
          )}
        </div>
        <div className="modal__actions">
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn--primary" disabled={busy || url.trim() === ""}>
            Add
          </button>
        </div>
      </form>
    </Modal>
  );
}
