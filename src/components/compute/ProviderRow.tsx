/**
 * One compute provider: its settings, the connection test with the acts that it
 * asks for (RXU-FR-TEST, RXU-FR-SPND, RXU-FR-XJOD), what a machine that is
 * powered off costs (RXU-FR-WARN), and a new sign-in to AWS (RXU-FR-GEYG).
 */
import { useEffect, useRef, useState, type Ref } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import type { ComputeProvider } from "../../types/compute";
import {
  BILLING_WARNING,
  computeErrorCode,
  computeErrorMessage,
  formatHourly,
  KIND_LABELS,
  limitsText,
  RUNS_CONTINUE,
  testedSettings,
} from "./computeText";
import { ProviderCheck } from "./ProviderCheck";
import { fixFor } from "./providerFix";
import { signInAgain } from "./signInAgain";
import { sizeText } from "./sizeModel";
import { useAwsSignIn } from "./useAwsSignIn";
import { useProviderCheck } from "./useProviderCheck";

const CONFIRM_KEY = fixFor("host_key_unconfirmed")?.label;

interface ProviderRowProps {
  provider: ComputeProvider;
  onEdit: () => void;
  onChanged: () => void;
  /** So that the focus returns here when the form closes. */
  editRef: Ref<HTMLButtonElement>;
}

export function ProviderRow({ provider, onEdit, onChanged, editRef }: ProviderRowProps) {
  const check = useProviderCheck(provider, { onChanged });
  const [error, setError] = useState<string | null>(null);
  const [signedIn, setSignedIn] = useState(false);
  const [removing, setRemoving] = useState(false);
  /** The question of the key takes the place of the button that asked for it. */
  const [asksKey, setAsksKey] = useState(false);
  const ssh = provider.kind === "ssh";
  const aws = provider.aws;
  const signIn = useAwsSignIn();
  const testButton = useRef<HTMLButtonElement>(null);
  const signInButton = useRef<HTMLButtonElement>(null);

  const refused = (action: string, reason: unknown) => {
    logWarn(["frontend", "remote"], "compute provider action refused", {
      action,
      code: computeErrorCode(reason),
    });
    setError(computeErrorMessage(reason));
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

  /** RXU-FR-GEYG. */
  const renewSignIn = async () => {
    setError(null);
    setSignedIn(false);
    try {
      if (!(await signInAgain(provider, signIn.signIn))) return;
      setSignedIn(true);
      // The sign-in button goes away with its cause.
      if (document.activeElement === signInButton.current) testButton.current?.focus();
      onChanged();
    } catch (reason) {
      refused("sign_in", reason);
    }
  };

  // RXU-FR-XJOD: to read a price is no decision, so it is there to confirm. Other
  // settings have another price.
  const lacksPrice = !ssh && !provider.confirmedPrice && !provider.loginRequired;
  const settings = testedSettings(provider);
  useEffect(() => {
    if (lacksPrice) void check.run();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lacksPrice, settings]);

  const testing = check.doing === "test";
  const { result } = check;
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
          onClick={() => void check.run()}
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
          : provider.auth === "tailscale" || provider.auth === "automatic"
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
              if (!signIn.waiting) void renewSignIn();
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
      {!ssh && !provider.confirmedPrice && !result?.price && (
        <p className="t-ui-xs">
          The spend is not confirmed, so no VM starts.
          {testing && " Reading the price…"}
        </p>
      )}
      {ssh && !provider.hostFingerprint && !result && (
        <div className="compute-confirm">
          <p className="t-ui-xs">The host key is not confirmed, so no turn runs on this host.</p>
          {!check.refusal && (
            <button
              type="button"
              className="btn btn--default btn--sm"
              aria-label={`${CONFIRM_KEY}: ${provider.label}`}
              aria-disabled={testing}
              onClick={(event) => {
                // WebKit does not focus a clicked button.
                event.currentTarget.focus();
                setAsksKey(true);
                void check.run();
              }}
            >
              {CONFIRM_KEY}
            </button>
          )}
        </div>
      )}
      {signedIn && !provider.loginRequired && (
        <p className="t-ui-xs" role="status">
          You are signed in again. {RUNS_CONTINUE}
        </p>
      )}
      <ProviderCheck provider={provider} check={check} holdsFocus={asksKey} />
      {(error ?? signIn.error) && (
        <p className="docker-alert" role="alert">
          {error ?? signIn.error}
        </p>
      )}
    </li>
  );
}
