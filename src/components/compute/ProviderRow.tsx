/**
 * One compute provider: its settings, the connection test, the host key
 * confirmation and the spend confirmation (RXU-FR-TEST, RXU-FR-SPND,
 * RXU-FR-WARN).
 */
import { useState, type Ref } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import type { ComputeProvider, ComputeProviderTest } from "../../types/compute";
import {
  computeErrorCode,
  computeErrorMessage,
  formatHourly,
  POWERED_OFF_BILLING,
} from "./computeText";

interface ProviderRowProps {
  provider: ComputeProvider;
  onEdit: () => void;
  onChanged: () => void;
  /** So that the focus returns here when the form closes. */
  editRef: Ref<HTMLButtonElement>;
}

/** The settings that a connection test tests. */
const testedSettings = (p: ComputeProvider) =>
  JSON.stringify([
    p.host,
    p.port,
    p.user,
    p.serverType,
    p.location,
    p.image,
    p.maskedHint,
    p.destroyWhen,
    p.idleTimeoutMinutes,
    p.maxLifetimeMinutes,
    p.maxMachines,
  ]);

export function ProviderRow({ provider, onEdit, onChanged, editRef }: ProviderRowProps) {
  const [tested, setTested] = useState<{ settings: string; result: ComputeProviderTest } | null>(
    null,
  );
  // RXU-FR-SPND: a test of earlier settings gives no price to confirm.
  const test = tested?.settings === testedSettings(provider) ? tested.result : null;
  const [testing, setTesting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [removing, setRemoving] = useState(false);
  const ssh = provider.kind === "ssh";

  const refused = (action: string, reason: unknown) => {
    logWarn(["frontend", "remote"], "compute provider action refused", {
      action,
      code: computeErrorCode(reason),
    });
    setError(computeErrorMessage(reason));
  };

  const runTest = async () => {
    if (testing) return;
    setTesting(true);
    setError(null);
    setTested(null);
    const settings = testedSettings(provider);
    try {
      setTested({ settings, result: await api.testComputeProvider(provider.id) });
      logInfo(["frontend", "remote"], "compute provider tested", { kind: provider.kind });
    } catch (reason) {
      refused("test", reason);
    } finally {
      setTesting(false);
    }
  };

  const confirmKey = async (fingerprint: string) => {
    setError(null);
    try {
      await api.confirmComputeHostKey(provider.id, fingerprint);
      onChanged();
      await runTest();
    } catch (reason) {
      refused("confirm_host_key", reason);
    }
  };

  const confirmSpend = async () => {
    if (!test?.price) return;
    setError(null);
    try {
      await api.confirmComputeSpend(provider.id, test.price);
      onChanged();
    } catch (reason) {
      refused("confirm_spend", reason);
    }
  };

  const remove = async () => {
    if (!removing) {
      setRemoving(true);
      return;
    }
    setRemoving(false);
    setError(null);
    try {
      await api.removeComputeProvider(provider.id);
      onChanged();
    } catch (reason) {
      refused("remove", reason);
    }
  };

  const ends: Record<typeof provider.destroyWhen, string> = {
    merged: "when the pull request of its run is merged, ",
    work_done: "when the work of its run is done, ",
    limits_only: "",
  };
  const limits = `A VM ends ${ends[provider.destroyWhen]}after ${provider.idleTimeoutMinutes} minutes with no turn, and after ${provider.maxLifetimeMinutes} minutes at most. At most ${provider.maxMachines} VMs exist at one time.`;

  return (
    <li className="compute-card" aria-label={provider.label}>
      <div className="compute-card__head">
        <span className="compute-card__name">{provider.label}</span>
        <span className="compute-card__kind">{ssh ? "SSH host" : "Hetzner"}</span>
        <span className="spacer" />
        <button
          type="button"
          className="btn btn--default btn--sm compute-card__test"
          // Not `disabled`, so the button keeps the focus during the test.
          aria-disabled={testing}
          onClick={() => void runTest()}
        >
          {testing ? "Testing…" : "Test connection"}
        </button>
        <button type="button" ref={editRef} className="btn btn--ghost btn--sm" onClick={onEdit}>
          Edit
        </button>
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          onClick={() => void remove()}
          onBlur={() => setRemoving(false)}
        >
          {removing ? "Confirm removal" : "Remove"}
        </button>
      </div>
      <p className="compute-card__facts">
        {ssh
          ? `${provider.user}@${provider.host}:${provider.port}`
          : [provider.serverType, provider.architecture, provider.location, provider.image]
              .filter(Boolean)
              .join(" · ")}
        {" · "}
        {ssh ? "key" : "token"} {provider.maskedHint}
      </p>
      {!ssh && <p className="compute-card__warn">{POWERED_OFF_BILLING}</p>}
      {!ssh && provider.confirmedPrice && (
        <p className="t-ui-xs">
          Spend confirmed at {formatHourly(provider.confirmedPrice.hourly, provider.confirmedPrice.currency)}. {limits}
        </p>
      )}
      {!ssh && !provider.confirmedPrice && !test?.price && (
        <p className="t-ui-xs">
          The spend is not confirmed, so no VM starts. Test the connection to read the price.
        </p>
      )}
      {ssh && !provider.hostFingerprint && !test && (
        <p className="t-ui-xs">
          The host key is not confirmed, so no turn runs on this host. Test the connection to read it.
        </p>
      )}
      <div role="status">
        {test && ssh && !test.confirmed && test.fingerprint && (
          <div className="compute-confirm">
            <p className="t-ui-xs">Compare this host key fingerprint with the one of your host.</p>
            <code className="compute-confirm__key">{test.fingerprint}</code>
            <button
              type="button"
              className="btn btn--primary btn--sm"
              onClick={() => void confirmKey(test.fingerprint as string)}
            >
              Confirm this host key
            </button>
          </div>
        )}
        {test && ssh && test.confirmed && (
          <p className="t-ui-xs">
            Connected to {test.system}.{" "}
            {test.missing.length === 0
              ? "tmux, git and Docker are present."
              : `Missing: ${test.missing.join(", ")}. Install it on the host before a run.`}
          </p>
        )}
        {test?.price && (
          <div className="compute-confirm">
            <p className="t-ui-xs">
              The token works. One VM costs {formatHourly(test.price.hourly, test.price.currency)},
              with its IPv4 address
              {test.architecture ? `, and has the architecture ${test.architecture}` : ""}.
              {!provider.confirmedPrice && ` ${limits}`}
            </p>
            {!provider.confirmedPrice && (
              <button type="button" className="btn btn--primary btn--sm" onClick={() => void confirmSpend()}>
                Confirm the spend
              </button>
            )}
          </div>
        )}
      </div>
      {error && (
        <p className="docker-alert" role="alert">
          {error}
        </p>
      )}
    </li>
  );
}
