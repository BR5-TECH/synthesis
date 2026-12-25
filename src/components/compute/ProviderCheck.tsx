/**
 * What a connection test found, with the act that ends it
 * (`../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-TEST,
 * RXU-FR-SPND, RXU-FR-XJOD, RXU-FR-VHTN, RXU-FR-PEMA, RXU-FR-FYIR).
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { isFocusLost } from "../../hooks/lostFocus";
import { useWindowHost } from "../../state/windowHost";
import type { ComputeProvider, ComputeProviderTest } from "../../types/compute";
import { ApprovalNotice } from "../environments/ApprovalNotice";
import { isKeyWarning, keyQuestion } from "../environments/environmentText";
import { HostSignIn } from "../hosts/HostSignIn";
import { InstallTools } from "../hosts/InstallTools";
import { EXTRA_COST, formatHourly, limitsText, RUNS_CONTINUE } from "./computeText";
import { MissingPermission } from "./MissingPermission";
import { useProviderCheck, type ProviderCheckState } from "./useProviderCheck";

interface ProviderCheckProps {
  provider: ComputeProvider;
  check: ProviderCheckState;
}

export function ProviderCheck({
  provider,
  check,
  holdsFocus = false,
}: ProviderCheckProps & {
  /** The author started the test with a button that goes away. */
  holdsFocus?: boolean;
}) {
  const from = useWindowHost();
  const { result, doing, approval, refusal, corrected } = check;
  const box = useRef<HTMLDivElement>(null);
  const hadFocus = useRef(false);
  // A button goes away with its question. The focus goes to the answer and not to
  // the next button, so that a held Enter key confirms nothing.
  useEffect(() => {
    if ((holdsFocus || hadFocus.current) && isFocusLost(box.current)) box.current?.focus();
  }, [doing, result, refusal, corrected, holdsFocus]);
  const isSsh = provider.kind === "ssh";
  const isLocked = refusal?.code === "ssh_key_locked";
  return (
    <div
      ref={box}
      className="compute-check"
      tabIndex={-1}
      onFocus={() => (hadFocus.current = true)}
    >
      <div role="status">
        {approval && <ApprovalNotice name={provider.label} address={approval} />}
        {result && isSsh && !result.confirmed && result.fingerprint && (
          <KeyQuestion provider={provider} check={check} fingerprint={result.fingerprint} />
        )}
        {result && isSsh && result.confirmed && (
          <p className="t-ui-xs">
            Connected to {result.system}.
            {result.missing.length === 0 && " tmux, git and Docker are present."}
          </p>
        )}
        {result?.price && <SpendQuestion provider={provider} check={check} price={result.price} />}
        {corrected && <p className="t-ui-xs">{RUNS_CONTINUE}</p>}
      </div>
      {result && isSsh && result.confirmed && result.missing.length > 0 && (
        <InstallTools
          primary
          host={provider.label}
          tools={result.missing}
          byHand={!result.install?.possible && !result.install?.needsPassword}
          password={result.install?.needsPassword ? "needed" : "no"}
          command={result.install?.command}
          busy={doing !== null}
          onInstall={(password) => void check.install(password)}
          onCheck={() => void check.checkAgain()}
        />
      )}
      {refusal &&
        (isSsh && (isLocked || refusal.code === "ssh_auth_failed") ? (
          <HostSignIn
            key={refusal.code}
            host={provider}
            locked={isLocked}
            from={from}
            busy={doing !== null}
            onTry={(input) => void check.signIn(input)}
          >
            <p className="docker-alert" role="alert">
              {refusal.message}
            </p>
          </HostSignIn>
        ) : refusal.code === "permission_missing" ? (
          <MissingPermission
            kind={provider.kind}
            message={refusal.message}
            busy={doing !== null}
            onCheck={() => void check.checkAgain()}
          />
        ) : (
          <p className="docker-alert" role="alert">
            {refusal.message}
          </p>
        ))}
      {result?.jumpRefused && (
        <JumpSignIn key={result.jumpRefused.code} jump={result.jumpRefused} check={check} />
      )}
    </div>
  );
}

interface JumpSignInProps {
  jump: NonNullable<ComputeProviderTest["jumpRefused"]>;
  check: ProviderCheckState;
}

/** CPV-FR-NYBS: the fields of the jump host that refused, on its own record. */
function JumpSignIn({ jump, check }: JumpSignInProps) {
  const from = useWindowHost();
  const [host, setHost] = useState<ComputeProvider | null>(null);
  const { id } = jump.host;
  useEffect(() => {
    let live = true;
    void api
      .listComputeProviders()
      .then((all) => live && setHost(all.find((one) => one.id === id) ?? null))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [id]);
  const message = (
    <p className="docker-alert" role="alert">
      {jump.message}
    </p>
  );
  if (!host) return message;
  return (
    <HostSignIn
      host={host}
      locked={jump.code === "ssh_key_locked"}
      from={from}
      busy={check.doing !== null}
      onTry={(input) => void check.signIn(input, host)}
    >
      {message}
    </HostSignIn>
  );
}

function KeyQuestion({
  provider,
  check,
  fingerprint,
}: ProviderCheckProps & { fingerprint: string }) {
  const keyHost = check.result?.keyHost ?? { id: provider.id, label: provider.label };
  const hadAnother = keyHost.id === provider.id && Boolean(provider.hostFingerprint);
  const question = {
    code: hadAnother ? "host_key_mismatch" : "host_key_unconfirmed",
    keyDiffers: check.result?.keyDiffers,
    keyHost,
  };
  const warns = isKeyWarning(question);
  return (
    <div className="compute-confirm">
      <p className={warns ? "env-note env-note--error" : "env-note"}>
        {keyQuestion(question, keyHost.label)}{" "}
        {warns
          ? "Confirm the new key only if you know why it changed."
          : "Check that this is the key of the host:"}
      </p>
      <code className="compute-confirm__key">{fingerprint}</code>
      <button
        type="button"
        className="btn btn--primary btn--sm"
        onClick={() => void check.confirmKey(fingerprint, keyHost.id)}
      >
        {warns ? "Trust the new key" : "Confirm this host key"}
      </button>
    </div>
  );
}

function SpendQuestion({
  provider,
  check,
  price,
}: ProviderCheckProps & { price: { hourly: number; currency: string } }) {
  const { result } = check;
  return (
    <div className="compute-confirm">
      <p className="t-ui-xs">
        {provider.aws ? "The sign-in works." : "The token works."} One VM costs{" "}
        {formatHourly(price.hourly, price.currency)}, with its{" "}
        {provider.disk ? "disk and IPv4 address" : "IPv4 address"}
        {result?.architecture ? `, and has the architecture ${result.architecture}` : ""}.
        {result?.extraCost && ` ${EXTRA_COST}`}
        {!provider.confirmedPrice && ` ${limitsText(provider)}`}
      </p>
      {!provider.confirmedPrice && (
        <button
          type="button"
          className="btn btn--primary btn--sm"
          onClick={() => void check.confirmSpend(price)}
        >
          Use {provider.label} at {formatHourly(price.hourly, price.currency)}
        </button>
      )}
    </div>
  );
}

interface CheckedProviderProps {
  provider: ComputeProvider;
  /** The provider can take runs now. */
  onReady: (provider: ComputeProvider) => void;
  /** False where the surface opened by itself, and the focus is at another place. */
  holdsFocus?: boolean;
}

/** A test that starts by itself, for a surface that opens for it. */
export function CheckedProvider({ provider, onReady, holdsFocus = true }: CheckedProviderProps) {
  const [current, setCurrent] = useState(provider);
  const check = useProviderCheck(current, {
    onChanged: (saved) => saved && setCurrent(saved),
    onReady,
  });
  const begun = useRef(false);
  useEffect(() => {
    if (begun.current) return;
    begun.current = true;
    void check.run();
    // The test starts one time.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const hasAsked = [
    "ssh_auth_failed",
    "ssh_key_locked",
    "permission_missing",
    "sudo_password_refused",
    "sudo_not_permitted",
  ].includes(check.refusal?.code ?? "");
  return (
    <div className="compute-check">
      {check.doing === "test" && (
        <p className="env-progress" role="status">
          <span className="env-progress__dot" aria-hidden="true" />
          Testing the connection to {current.label}…
        </p>
      )}
      <ProviderCheck provider={current} check={check} holdsFocus={holdsFocus} />
      {check.refusal && !hasAsked && (
        <button
          type="button"
          className="btn btn--default btn--sm"
          onClick={() => void check.checkAgain()}
        >
          Try again
        </button>
      )}
    </div>
  );
}
