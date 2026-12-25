/**
 * One compute provider: its settings, the connection test, the host key
 * confirmation and the spend confirmation (RXU-FR-TEST, RXU-FR-SPND,
 * RXU-FR-WARN), and a new sign-in to AWS (RXU-FR-GEYG).
 */
import { useEffect, useRef, useState, type Ref } from "react";

import * as api from "../../api";
import { onComputeApprovalChanged } from "../../computeEvents";
import { logInfo, logWarn } from "../../logging";
import type { ComputeProvider, ComputeProviderTest } from "../../types/compute";
import {
  BILLING_WARNING,
  computeErrorCode,
  computeErrorMessage,
  EXTRA_COST,
  formatHourly,
  KIND_LABELS,
  limitsText,
  testedSettings,
} from "./computeText";
import { ApprovalNotice } from "../environments/ApprovalNotice";
import { initialInput } from "./formFields";
import { sizeText } from "./sizeModel";
import { useAwsSignIn } from "./useAwsSignIn";

interface ProviderRowProps {
  provider: ComputeProvider;
  onEdit: () => void;
  onChanged: () => void;
  /** So that the focus returns here when the form closes. */
  editRef: Ref<HTMLButtonElement>;
}

export function ProviderRow({ provider, onEdit, onChanged, editRef }: ProviderRowProps) {
  const [tested, setTested] = useState<{ settings: string; result: ComputeProviderTest } | null>(
    null,
  );
  // RXU-FR-SPND: a test of earlier settings gives no price to confirm.
  const test = tested?.settings === testedSettings(provider) ? tested.result : null;
  const [testing, setTesting] = useState(false);
  const [approval, setApproval] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [removing, setRemoving] = useState(false);
  const ssh = provider.kind === "ssh";
  const aws = provider.aws;
  const signIn = useAwsSignIn();
  const testButton = useRef<HTMLButtonElement>(null);
  const signInButton = useRef<HTMLButtonElement>(null);

  // CPV-FR-CLDC: the host of this test can ask the author.
  useEffect(() => {
    if (!testing) return;
    let stop: (() => void) | undefined;
    let gone = false;
    void onComputeApprovalChanged((change) => {
      if (change.providerId === provider.id) setApproval(change.address);
    })
      .then((fn) => {
        if (gone) fn();
        else stop = fn;
      })
      .catch(() => {});
    return () => {
      gone = true;
      stop?.();
      setApproval(null);
    };
  }, [testing, provider.id]);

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

  /** RXU-FR-GEYG: a new sign-in with the settings that the provider has. */
  const signInAgain = async () => {
    if (!aws) return;
    setError(null);
    const done = await signIn.signIn(aws.startUrl, aws.ssoRegion);
    if (!done) return;
    try {
      await api.saveComputeProvider({
        ...initialInput(provider.kind, provider),
        signInId: done.signInId,
      });
      // The sign-in button goes away with its cause.
      if (document.activeElement === signInButton.current) testButton.current?.focus();
      onChanged();
    } catch (reason) {
      refused("sign_in", reason);
    }
  };

  const limits = limitsText(provider);

  return (
    <li className="compute-card" aria-label={provider.label}>
      <div className="compute-card__head">
        <span className="compute-card__name">{provider.label}</span>
        <span className="compute-card__kind">{KIND_LABELS[provider.kind]}</span>
        <span className="spacer" />
        <button
          ref={testButton}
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
          : [sizeText(provider), provider.architecture, provider.location, provider.image]
              .filter(Boolean)
              .join(" · ")}
        {" · "}
        {aws
          ? `account ${aws.accountName} (${aws.accountId}) · role ${aws.roleName}`
          : provider.auth === "tailscale"
            ? provider.maskedHint
            : `${ssh ? "key" : "token"} ${provider.maskedHint}`}
      </p>
      {(provider.loginRequired || signIn.waiting) && (
        <div className="compute-sign-in">
          <p
            className={signIn.waiting ? "compute-card__warn" : "compute-machine__failure"}
            role="status"
          >
            {signIn.waiting
              ? "Approve the sign-in in your browser."
              : "The AWS sign-in ended. The application starts and destroys no VM before you sign in again."}
          </p>
          <button
            ref={signInButton}
            type="button"
            className="btn btn--primary btn--sm"
            aria-disabled={signIn.waiting}
            onClick={() => {
              if (!signIn.waiting) void signInAgain();
            }}
          >
            Sign in again
          </button>
          {signIn.waiting && (
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              onClick={() => {
                signInButton.current?.focus();
                signIn.cancel();
              }}
            >
              Cancel the sign-in
            </button>
          )}
        </div>
      )}
      {BILLING_WARNING[provider.kind] && (
        <p className="compute-card__warn">{BILLING_WARNING[provider.kind]}</p>
      )}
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
        {approval && <ApprovalNotice name={provider.label} address={approval} />}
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
              {aws ? "The sign-in works." : "The token works."} One VM costs{" "}
              {formatHourly(test.price.hourly, test.price.currency)}, with its{" "}
              {provider.disk ? "disk and IPv4 address" : "IPv4 address"}
              {test.architecture ? `, and has the architecture ${test.architecture}` : ""}.
              {test.extraCost && ` ${EXTRA_COST}`}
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
      {(error ?? signIn.error) && (
        <p className="docker-alert" role="alert">
          {error ?? signIn.error}
        </p>
      )}
    </li>
  );
}
