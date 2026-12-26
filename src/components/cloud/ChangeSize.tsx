/**
 * Another size for a VM that exists
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-HAUO).
 */
import { useId, useRef, useState } from "react";

import * as api from "../../api";
import { useKeepsFocus } from "../../hooks/useKeepsFocus";
import { useModalFocus } from "../../hooks/useModalFocus";
import { logWarn } from "../../logging";
import { refreshCloudHosts } from "../../state/cloudHosts";
import type { CloudHost, HostOffer } from "../../types";
import { computeErrorCode, computeErrorMessage } from "../compute/computeText";
import { NeedPicker } from "./NeedPicker";
import { OfferRow } from "./Offers";
import { hourText, kindText, missText, sizeText } from "./needModel";
import { useNeed } from "./useNeed";

const MOST_ROWS = 20;

export function ChangeSize({ host, onClose }: { host: CloudHost; onClose: () => void }) {
  const { offer: now } = host;
  const state = useNeed({
    project: null,
    host: {
      id: host.id,
      need: {
        cpus: now.cores,
        memoryGb: Math.floor(now.memoryGb),
        diskGb: now.diskGb,
        area: "",
        architecture: now.architecture,
      },
    },
  });
  const [picked, setPicked] = useState<HostOffer | null>(null);
  const [busy, setBusy] = useState(false);
  /** Why the change waits for a second act: a run works there. */
  const [asks, setAsks] = useState("");
  const [error, setError] = useState("");
  const ref = useRef<HTMLDivElement>(null);
  const id = useId();
  useModalFocus(ref, busy ? null : onClose, { capture: true });
  useKeepsFocus(ref);

  const answer = state.answers?.[0];
  const offers = (answer?.offers ?? []).filter((one) => !isSame(one, now));
  const chosen = offers.find((one) => one.terms === picked?.terms) ?? offers[0] ?? null;

  const change = async (evenBusy: boolean) => {
    if (busy || !chosen) return;
    setBusy(true);
    setError("");
    try {
      await api.resizeCloudHost(host.id, chosen, evenBusy);
      void refreshCloudHosts();
      onClose();
    } catch (reason) {
      const code = computeErrorCode(reason);
      logWarn(["frontend", "remote"], "a cloud host was not resized", { code });
      if (code === "host_busy") setAsks(computeErrorMessage(reason));
      else setError(computeErrorMessage(reason));
      if (code === "spend_not_confirmed") state.again();
      setBusy(false);
    }
  };

  return (
    <div className="scrim env-dialog__scrim">
      <div
        ref={ref}
        className="modal env-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={`${id}-title`}
        tabIndex={-1}
      >
        <div className="modal__head">
          <div className="modal__title" id={`${id}-title`}>
            Change the size of {host.name}
          </div>
        </div>
        <div className="modal__body env-dialog__scroll move-body">
          {state.need && (
            <NeedPicker
              need={state.need}
              note={`Now ${sizeText(now)}`}
              onChange={(next) => {
                setPicked(null);
                state.change(next);
              }}
              isFixedPlace
              leastDiskGb={now.diskGb}
            />
          )}
          <div className="offers" aria-busy={state.reading}>
            <span className="offers__title" id={`${id}-offers`}>
              Matches in the same location
            </span>
            {offers.length > 0 ? (
              <div className="offers__list" role="radiogroup" aria-labelledby={`${id}-offers`}>
                {offers.slice(0, MOST_ROWS).map((offer) => (
                  <OfferRow
                    key={offer.terms}
                    group={id}
                    offer={offer}
                    text={kindText(offer)}
                    month={`now ${hourText(now)}`}
                    checked={offer.terms === chosen?.terms}
                    onChoose={() => setPicked(offer)}
                  />
                ))}
              </div>
            ) : (
              <p className="env-note" role="status">
                {state.answers === null
                  ? "Reading the machines and their prices…"
                  : (answer?.failure?.message ??
                    (answer?.nearest ? missText(answer) : "There is no other machine for this need."))}
              </p>
            )}
          </div>
          {state.error && <Alert text={state.error} />}
          <p className="env-note">
            The VM restarts, which takes some minutes. Your projects, runs, and settings stay. A disk
            can grow, but it cannot shrink.
          </p>
          {asks && <Alert text={asks} />}
          {error && <Alert text={error} />}
        </div>
        <div className="modal__actions">
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            disabled={busy}
            onClick={onClose}
          >
            Cancel
          </button>
          <button
            type="button"
            className="btn btn--primary btn--sm"
            disabled={!chosen || state.reading}
            aria-disabled={busy}
            onClick={() => void change(asks !== "")}
          >
            {!chosen
              ? "Change"
              : busy
                ? "Changing the size…"
                : `${asks ? "Change anyway, " : "Change to "}${hourText(chosen)}`}
          </button>
        </div>
      </div>
    </div>
  );
}

const isSame = (a: HostOffer, b: HostOffer) =>
  a.serverType === b.serverType && a.diskGb === b.diskGb;

const Alert = ({ text }: { text: string }) => (
  <p className="env-note env-note--error" role="alert">
    {text}
  </p>
);
