/**
 * A connection that is made (`../../../specifications/ui/RNU-remote-environments-ui.md`
 * RNU-FR-STEP): the step in words, the host key to confirm (RNU-FR-TEKF), the
 * sign-in that the host refused (RNU-FR-OZVA), or the failure with what to do.
 */
import { useEffect, useRef } from "react";

import type { ComputeProvider, EnvironmentFailure, SshHostInput } from "../../types";
import { HostSignIn } from "../hosts/HostSignIn";
import { ApprovalNotice } from "./ApprovalNotice";
import { isKeyWarning, keyQuestion, STEP_TEXT, type ShownStep } from "./environmentText";

interface ConnectStepsProps {
  name: string;
  step: ShownStep | null;
  /** CPV-FR-CLDC: where the author approves the connection. */
  approval: string | null;
  failure: EnvironmentFailure | null;
  /** The record of the host that refused the user or the key. */
  refusedHost: ComputeProvider | null;
  onCancel: () => void;
  onRetry: () => void;
  onConfirmKey: (fingerprint: string, host: string | undefined) => void;
  onSignIn: (host: SshHostInput) => void;
  onUpdateNow: () => void;
  onBack: () => void;
}

export function ConnectSteps({
  name,
  step,
  approval,
  failure,
  refusedHost,
  onCancel,
  onRetry,
  onConfirmKey,
  onSignIn,
  onUpdateNow,
  onBack,
}: ConnectStepsProps) {
  const cancelRef = useRef<HTMLButtonElement>(null);
  // The button of an approval goes away with it, and the focus stays here.
  useEffect(() => {
    if (!approval && document.activeElement === document.body) cancelRef.current?.focus();
  }, [approval]);

  if (!failure) {
    return (
      <>
        <div className="modal__body" role="status">
          <p className="env-progress">
            <span className="env-progress__dot" aria-hidden="true" />
            {STEP_TEXT[step ?? "connect"]}…
          </p>
          {approval && <ApprovalNotice name={name} address={approval} />}
        </div>
        <div className="modal__actions">
          <button
            ref={cancelRef}
            type="button"
            className="btn btn--ghost btn--sm"
            onClick={onCancel}
          >
            Cancel
          </button>
        </div>
      </>
    );
  }
  const { fingerprint, code, keyHost } = failure;
  const back = (
    <button type="button" className="btn btn--ghost btn--sm" onClick={onBack}>
      Back
    </button>
  );
  if (fingerprint) {
    const warns = isKeyWarning(failure);
    return (
      <>
        <div className="modal__body">
          <p className={warns ? "env-note env-note--error" : "env-lead"} role="alert">
            {keyQuestion(failure, name)}{" "}
            {warns
              ? "Confirm the new key only if you know why it changed."
              : "Check that this is the key of the host:"}
          </p>
          <code className="compute-confirm__key">{fingerprint}</code>
        </div>
        <div className="modal__actions">
          {back}
          <button
            type="button"
            className="btn btn--primary btn--sm"
            onClick={() => onConfirmKey(fingerprint, keyHost?.id)}
          >
            {warns ? "Trust the new key" : "Confirm and connect"}
          </button>
        </div>
      </>
    );
  }
  const message = (
    <p className="env-note env-note--error" role="alert">
      {failure.message}
    </p>
  );
  if (refusedHost) {
    return (
      <HostSignIn
        host={refusedHost}
        locked={code === "ssh_key_locked"}
        from={null}
        onTry={onSignIn}
        actions={back}
        bodyClass="modal__body env-dialog__scroll"
        actionsClass="modal__actions"
      >
        {message}
      </HostSignIn>
    );
  }
  return (
    <>
      <div className="modal__body">{message}</div>
      <div className="modal__actions">
        {back}
        {code === "service_update_waits" && (
          <button type="button" className="btn btn--default btn--sm" onClick={onUpdateNow}>
            Update now
          </button>
        )}
        <button type="button" className="btn btn--primary btn--sm" onClick={onRetry}>
          Try again
        </button>
      </div>
    </>
  );
}
