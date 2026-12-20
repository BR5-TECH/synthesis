/**
 * The link dialog of the change request tab (`CRA-change-request-approval.md`
 * CRA-FR-HCKK, CRA-FR-GIPY): the author links a task that has no change
 * request to an active draft of the project, or, in OpenSpec mode, to an
 * OpenSpec change by its name.
 *
 * The dialog reads `"list drafts"` and the OpenSpec status when it opens.
 * **Link** invokes `"link change request (item_id, change_request)"`. A
 * refusal stays in the dialog, in words. The dialog is one of the floating
 * overlays of SNV-FR-56 through the shared `Modal`.
 */
import { useEffect, useState } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { showFactoryDone } from "../../../state/factoryToasts";
import type { ChangeRequestRef, DraftSummary } from "../../../types";
import { Modal } from "../../DraftsPanelParts";
import { linkRefusal } from "./craModel";

const OPENSPEC = "\u0000openspec";

export function LinkChangeRequestDialog({
  itemId,
  itemLabel,
  onClose,
  onLinked,
  returnFocus,
}: {
  itemId: string;
  /** The task id and name, for the title. */
  itemLabel: string;
  onClose: () => void;
  /** CRA-FR-GIPY: the tab reads the state again, so the task shows its change request. */
  onLinked: () => void;
  returnFocus?: HTMLElement | null;
}) {
  const [drafts, setDrafts] = useState<DraftSummary[] | null>(null);
  const [draftsError, setDraftsError] = useState(false);
  const [openspec, setOpenspec] = useState(false);
  const [choice, setChoice] = useState<string | null>(null);
  const [change, setChange] = useState("");
  const [refusal, setRefusal] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  // CRA-FR-HCKK: the active drafts, and the OpenSpec mode, read once on open.
  useEffect(() => {
    let live = true;
    api.listDrafts().then(
      (hierarchy) => {
        if (!live) return;
        setDrafts(hierarchy.drafts.filter((d) => d.status === "active" && !d.inconsistent));
      },
      (e: unknown) => {
        if (!live) return;
        logWarn(["frontend"], "change request link could not list drafts", { code: factoryErrorCode(e) });
        setDrafts([]);
        setDraftsError(true);
      },
    );
    api.getOpenspecStatus().then(
      (status) => {
        if (live) setOpenspec(status?.active === true);
      },
      (e: unknown) => {
        // A status that cannot be read is not the OpenSpec mode.
        logWarn(["frontend"], "change request link could not read the openspec status", { code: factoryErrorCode(e) });
      },
    );
    return () => {
      live = false;
    };
  }, []);

  const ref: ChangeRequestRef | null =
    choice === null
      ? null
      : choice === OPENSPEC
        ? change.trim() === ""
          ? null
          : { kind: "openspec", change: change.trim() }
        : { kind: "draft", draftId: choice };

  const link = async () => {
    if (!ref || busy) return;
    setBusy(true);
    setRefusal(null);
    try {
      await api.linkChangeRequest(itemId, ref);
      logInfo(["frontend"], "change request linked", { itemId, kind: ref.kind, outcome: "linked" });
      showFactoryDone("Change request linked");
      onLinked();
      onClose();
    } catch (e) {
      // CRA-FR-GIPY: a refused link keeps the dialog open and names the refusal.
      logWarn(["frontend"], "change request link refused", { itemId, kind: ref.kind, outcome: factoryErrorCode(e) });
      setRefusal(linkRefusal(e));
      setBusy(false);
    }
  };

  const title = `Link change request to ${itemLabel}`;
  return (
    <Modal label={title} onClose={onClose} returnFocus={returnFocus} closeOnScrim={false}>
      <div data-testid="cra-link-dialog">
        <div className="modal__head">
          <h2 className="modal__title">{title}</h2>
        </div>
        <div className="modal__body fac-link__body">
          <fieldset className="fac-link__choices">
            <legend className="picker-field__label">Change request</legend>
            {drafts === null && <p className="fac-link__note">Reading the drafts…</p>}
            {draftsError && <p className="fac-link__note">The drafts could not be read.</p>}
            {drafts !== null && !draftsError && drafts.length === 0 && (
              <p className="fac-link__note">The project has no active draft.</p>
            )}
            {(drafts ?? []).map((d) => (
              <label key={d.id} className="fac-link__choice">
                <input
                  type="radio"
                  name="cra-link-choice"
                  checked={choice === d.id}
                  onChange={() => setChoice(d.id)}
                />
                <span className="fac-link__name">{d.name}</span>
                <span className="fac-link__id">{d.id}</span>
              </label>
            ))}
            {openspec && (
              <label className="fac-link__choice">
                <input
                  type="radio"
                  name="cra-link-choice"
                  checked={choice === OPENSPEC}
                  onChange={() => setChoice(OPENSPEC)}
                />
                <span className="fac-link__name">OpenSpec change</span>
              </label>
            )}
          </fieldset>
          {openspec && (
            <div className="picker-field">
              <label className="picker-field__label" htmlFor="cra-link-change">
                OpenSpec change name
              </label>
              <input
                id="cra-link-change"
                className="input input--mono"
                value={change}
                spellCheck={false}
                autoComplete="off"
                onFocus={() => setChoice(OPENSPEC)}
                onChange={(e) => {
                  setChange(e.target.value);
                  setChoice(OPENSPEC);
                }}
              />
            </div>
          )}
          {refusal && (
            <p className="fac-link__error" role="alert" data-testid="cra-link-refusal">
              {refusal}
            </p>
          )}
        </div>
        <div className="modal__actions">
          <button type="button" className="btn btn--ghost" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn btn--primary" disabled={!ref || busy} onClick={() => void link()}>
            Link
          </button>
        </div>
      </div>
    </Modal>
  );
}
