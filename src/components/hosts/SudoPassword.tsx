/**
 * The password that `sudo` on a host asks for, for one installation
 * (`../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-DGZL,
 * `../../../specifications/core/REX-remote-execution.md` REX-FR-HWBP).
 */
import { useId, useState, type FormEvent } from "react";

import { CopyableText } from "./CopyableText";

interface SudoPasswordProps {
  host: string;
  /** What the author can run on the host instead. */
  command?: string | null;
  busy: boolean;
  /** The text of the button, and its text while the host works. */
  label: string;
  doing: string;
  primary?: boolean;
  /** The author asked for the act already, so the field is the next step. */
  autoFocus?: boolean;
  onSubmit: (password: string) => void;
}

export function SudoPassword({
  host,
  command,
  busy,
  label,
  doing,
  primary = false,
  autoFocus = false,
  onSubmit,
}: SudoPasswordProps) {
  const id = useId();
  const [password, setPassword] = useState("");
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (busy || !password) return;
    onSubmit(password);
    // One entry is for one try, and nothing keeps it.
    setPassword("");
  };
  return (
    <form className="sudo-password" onSubmit={submit}>
      <div className="docker-field">
        <label className="t-label" htmlFor={id}>
          Your password on {host}
        </label>
        <input
          id={id}
          className="input"
          type="password"
          autoComplete="off"
          autoFocus={autoFocus}
          value={password}
          aria-describedby={`${id}-note`}
          onChange={(event) => setPassword(event.target.value)}
        />
        <p className="env-note" id={`${id}-note`}>
          <code>sudo</code> asks for it there. Synthesis uses it one time and does not store it.
        </p>
      </div>
      <button
        type="submit"
        className={`btn ${primary ? "btn--primary" : "btn--default"} btn--sm`}
        aria-disabled={busy || !password}
      >
        {busy ? doing : label}
      </button>
      {command && (
        <details className="set-more">
          <summary>Run it yourself</summary>
          <div className="set-more__text">
            <CopyableText text={command} />
          </div>
        </details>
      )}
    </form>
  );
}
