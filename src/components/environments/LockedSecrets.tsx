/**
 * An environment whose secrets this laptop cannot unlock
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-LOCK).
 */
import { useState } from "react";

import * as api from "../../api";
import { sentenceOf } from "./environmentText";

interface LockedSecretsProps {
  environment: string;
  name: string;
  onReset?: () => void;
}

export function LockedSecrets({ environment, name, onReset }: LockedSecretsProps) {
  const [asks, setAsks] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const reset = async () => {
    setBusy(true);
    setError("");
    try {
      await api.resetEnvironmentSecrets(environment);
      onReset?.();
    } catch (reason) {
      setError(sentenceOf(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="env-locked" role="group" aria-label="Locked secrets">
      <p className="env-lead">The secrets of {name} are locked, and this computer has no key.</p>
      <p className="env-note">
        The host started again. Connect from a computer that you used with it before, and its runs go
        on. Or reset the secrets, and enter them again.
      </p>
      {asks ? (
        <div className="env-locked__ask">
          <p className="env-note env-note--error">
            The reset deletes each stored key and token of {name}. The settings stay.
          </p>
          <button
            type="button"
            className="btn btn--danger btn--sm"
            disabled={busy}
            onClick={() => void reset()}
          >
            Delete the secrets
          </button>
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => setAsks(false)}>
            Keep them
          </button>
        </div>
      ) : (
        <button type="button" className="btn btn--default btn--sm" onClick={() => setAsks(true)}>
          Reset the secrets…
        </button>
      )}
      {error && (
        <p className="env-note env-note--error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
