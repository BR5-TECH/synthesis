/**
 * What the settings show of a cloud host
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-JOLB,
 * RNU-FR-OZZP).
 */
import { useCallback, useEffect, useId, useState, type MouseEvent } from "react";

import * as api from "../../api";
import { useProvidersOnLaptop } from "../../hooks/useProvidersOnLaptop";
import { logWarn } from "../../logging";
import { refreshCloudHosts, useCloudHosts } from "../../state/cloudHosts";
import type { CloudHost } from "../../types";
import { ComputeFix } from "../compute/ComputeFix";
import { computeErrorCode, computeErrorMessage } from "../compute/computeText";
import { placeName } from "../compute/places";
import { ChangeSize } from "./ChangeSize";
import { idleText, isBusyState, priceNow, stateText } from "./cloudHostText";
import { DeleteVm, MoveBack } from "./MoveBack";
import { hourText, machineText, sizeText } from "./needModel";

/** The name of each provider of this laptop, by its id. */
export function useProviderNames(): (id: string) => string {
  useProvidersOnLaptop();
  const [names, setNames] = useState<ReadonlyMap<string, string>>(new Map());
  useEffect(() => {
    let live = true;
    void api
      .listComputeProviders()
      .then((list) => live && setNames(new Map((list ?? []).map((one) => [one.id, one.label]))))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);
  return useCallback((id: string) => names.get(id) ?? "the provider", [names]);
}

function useAct() {
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<{ code: string; message: string } | null>(null);
  const act = async (what: string, work: () => Promise<unknown>) => {
    if (busy) return;
    setBusy(true);
    setFailure(null);
    try {
      await work();
    } catch (reason) {
      const code = computeErrorCode(reason);
      logWarn(["frontend", "remote"], "an act on a cloud host was refused", { what, code });
      setFailure({ code, message: computeErrorMessage(reason) });
    } finally {
      setBusy(false);
      void refreshCloudHosts();
    }
  };
  return { busy, failure, act, clear: () => setFailure(null) };
}

/** RNU-FR-IXJM: what the menu of the badge says of the VM. */
export function CloudHostFacts({ host }: { host: CloudHost }) {
  const provider = useProviderNames()(host.providerId);
  return (
    <>
      <dt>Machine</dt>
      <dd>
        {provider}, {sizeText(host.offer)}
      </dd>
      <dt>Cost</dt>
      <dd>{hourText(host.offer)}</dd>
      <dt>When idle</dt>
      <dd>{idleText(host)}</dd>
    </>
  );
}

type Open = "size" | "back" | "delete" | null;

export function CloudHostCard({ host }: { host: CloudHost }) {
  const provider = useProviderNames()(host.providerId);
  const { busy, failure, act, clear } = useAct();
  const [open, setOpen] = useState<Open>(null);
  const id = useId();
  const { offer, state } = host;
  const isBusy = busy || isBusyState(state);
  const isOff = state === "stopped";
  // WebKit does not focus a clicked button, and a dialog gives the focus back to
  // the element that had it.
  const show = (next: Open) => (event: MouseEvent<HTMLButtonElement>) => {
    event.currentTarget.focus();
    clear();
    setOpen(next);
  };
  const isRefused = failure?.code === "host_busy";
  const shownFailure = failure ?? host.failure ?? null;

  return (
    <div className="cloud-host" role="group" aria-label={`VM of ${host.name}`}>
      <dl className="cloud-host__facts">
        <div>
          <dt>Machine</dt>
          <dd>{machineText(offer)}</dd>
        </div>
        <div>
          <dt>Where</dt>
          <dd>
            {provider}, {placeName(offer.location)}
          </dd>
        </div>
        <div>
          <dt>State</dt>
          <dd role="status">{stateText(host, Date.now())}</dd>
        </div>
        {state !== "gone" && (
          <div>
            <dt>While it works</dt>
            <dd>{hourText(offer)}</dd>
          </div>
        )}
        <div>
          <dt>Now</dt>
          <dd>{priceNow(host)}</dd>
        </div>
      </dl>
      {offer.stopsWhenIdle && state !== "gone" && (
        <div className="cloud-host__idle">
          <div>
            <label className="env-choice__name" htmlFor={`${id}-idle`}>
              Stop when idle
            </label>
            <span className="env-choice__note" id={`${id}-idle-note`}>
              After 30 minutes with no run, no terminal activity, and no connected computer.
            </span>
          </div>
          <input
            id={`${id}-idle`}
            type="checkbox"
            role="switch"
            className="set-switch"
            checked={host.idleStop}
            disabled={busy}
            aria-describedby={`${id}-idle-note`}
            onChange={(event) => {
              const on = event.target.checked;
              void act("idle_stop", () => api.setCloudHostIdleStop(host.id, on));
            }}
          />
        </div>
      )}
      {shownFailure && (
        <div className="cloud-host__failure" role="alert">
          <p className="env-note env-note--error">{shownFailure.message}</p>
          {isRefused ? (
            <button
              type="button"
              className="btn btn--danger btn--sm"
              onClick={() => void act("stop", () => api.stopCloudHost(host.id, true))}
            >
              Stop anyway
            </button>
          ) : (
            <ComputeFix
              providerId={host.providerId}
              label={provider}
              code={shownFailure.code === "login_required" ? shownFailure.code : null}
              onFixed={() => {
                clear();
                void refreshCloudHosts();
              }}
            />
          )}
        </div>
      )}
      <div className="env-actions">
        {state === "gone" ? (
          <button
            type="button"
            className="btn btn--default btn--sm"
            aria-disabled={busy}
            onClick={() => void act("forget", () => api.forgetCloudHost(host.id))}
          >
            Remove from this computer
          </button>
        ) : (
          <>
            <button
              type="button"
              className="btn btn--default btn--sm"
              aria-disabled={isBusy}
              onClick={() => {
                if (isBusy) return;
                if (isOff) void act("start", () => api.startCloudHost(host.id));
                else void act("stop", () => api.stopCloudHost(host.id));
              }}
            >
              {isOff ? "Start" : "Stop"}
            </button>
            <button
              type="button"
              className="btn btn--default btn--sm"
              disabled={isBusy}
              onClick={show("size")}
            >
              Change size…
            </button>
            {host.environment && (
              <button
                type="button"
                className="btn btn--default btn--sm"
                disabled={isBusy}
                onClick={show("back")}
              >
                Move projects back…
              </button>
            )}
            <button
              type="button"
              className="btn btn--danger btn--sm"
              disabled={isBusy}
              onClick={show("delete")}
            >
              Delete VM…
            </button>
          </>
        )}
      </div>
      {open === "size" && <ChangeSize host={host} onClose={() => setOpen(null)} />}
      {open === "back" && host.environment && (
        <MoveBack host={host} environment={host.environment} onClose={() => setOpen(null)} />
      )}
      {open === "delete" && (
        <DeleteVm host={host} provider={provider} onClose={() => setOpen(null)} />
      )}
    </div>
  );
}

/** RNU-FR-OZZP: a VM with no environment: half made, or with no record. */
export function OtherVms() {
  const hosts = useCloudHosts().filter(
    (host) => !host.environment || host.unrecorded || host.state === "incomplete",
  );
  return hosts.map((host) => <OtherVm key={host.id} host={host} />);
}

function OtherVm({ host }: { host: CloudHost }) {
  const provider = useProviderNames()(host.providerId);
  const { busy, failure, act } = useAct();
  const [asks, setAsks] = useState(false);
  const isHalf = host.state === "incomplete";
  const why = failure ?? host.failure;
  return (
    <section className="compute-card env-card" aria-label={host.name}>
      <div className="compute-card__head">
        <span className="compute-card__name">{host.name}</span>
        <span className="env-list__state">{host.detail ?? stateText(host, Date.now())}</span>
        <span className="env-dialog__gap" />
        {isHalf && (
          <button
            type="button"
            className="btn btn--default btn--sm"
            aria-disabled={busy}
            onClick={() => void act("continue", () => api.continueCloudHostCreation(host.id))}
          >
            Continue
          </button>
        )}
        <button
          type="button"
          className="btn btn--danger btn--sm"
          disabled={isBusyState(host.state)}
          onClick={(event) => {
            event.currentTarget.focus();
            setAsks(true);
          }}
        >
          Delete VM…
        </button>
      </div>
      <p className="env-note">
        {host.unrecorded
          ? `Synthesis made this VM at ${provider}, and this computer has no record of it. It costs ${priceNow(host)}.`
          : `${machineText(host.offer)} at ${provider}. It costs ${priceNow(host)}.`}
      </p>
      {why && (
        <p className="env-note env-note--error" role="alert">
          {why.message}
        </p>
      )}
      {asks && <DeleteVm host={host} provider={provider} onClose={() => setAsks(false)} />}
    </section>
  );
}
