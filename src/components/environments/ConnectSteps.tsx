/**
 * A connection that is made (`../../../specifications/ui/RNU-remote-environments-ui.md`
 * RNU-FR-STEP): the step in words, the host key to confirm, or the failure with
 * what to do.
 */
import { useEffect, useRef } from "react";

import type { EnvironmentFailure, EnvironmentStep } from "../../types";
import { ApprovalNotice } from "./ApprovalNotice";
import { STEP_TEXT } from "./environmentText";

interface ConnectStepsProps {
  name: string;
  step: EnvironmentStep | null;
  /** CPV-FR-CLDC: where the author approves the connection. */
  approval: string | null;
  failure: EnvironmentFailure | null;
  onCancel: () => void;
  onRetry: () => void;
  onConfirmKey: (fingerprint: string) => void;
  onUpdateNow: () => void;
  onBack: () => void;
}

export function ConnectSteps({
  name,
  step,
  approval,
  failure,
  onCancel,
  onRetry,
  onConfirmKey,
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
  const { fingerprint, code } = failure;
  if (fingerprint) {
    const changed = code === "host_key_mismatch";
    return (
      <>
        <div className="modal__body">
          <p className={changed ? "env-note env-note--error" : "env-lead"} role="alert">
            {changed
              ? `${name} answers with another key than before. Someone can be between you and the host, or the host was installed again. Confirm the new key only if you know why it changed.`
              : `This is the first connection to ${name}. Check that this is the key of the host:`}
          </p>
          <code className="compute-confirm__key">{fingerprint}</code>
        </div>
        <div className="modal__actions">
          <button type="button" className="btn btn--ghost btn--sm" onClick={onBack}>
            Back
          </button>
          <button
            type="button"
            className="btn btn--primary btn--sm"
            onClick={() => onConfirmKey(fingerprint)}
          >
            {changed ? "Trust the new key" : "Confirm and connect"}
          </button>
        </div>
      </>
    );
  }
  return (
    <>
      <div className="modal__body">
        <p className="env-note env-note--error" role="alert">
          {failure.message}
        </p>
      </div>
      <div className="modal__actions">
        <button type="button" className="btn btn--ghost btn--sm" onClick={onBack}>
          Back
        </button>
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
