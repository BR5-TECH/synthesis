/**
 * What a host needs that refused the user or each key
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-OZVA,
 * `../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-VHTN). The other
 * values of the host stay.
 */
import { useId, useState, type FormEvent, type ReactNode } from "react";

import type { ComputeProvider, SshHostInput } from "../../types";
import { fieldsOf, hostInput, isSignInComplete } from "./hostModel";
import { SshSignInFields } from "./SshHostFields";

interface HostSignInProps {
  host: ComputeProvider;
  /** CPV-FR-HVXK: the keys are right, and one of them needs its passphrase. */
  locked: boolean;
  /** The computer that connects, or `null` for this one. */
  from: string | null;
  busy?: boolean;
  onTry: (input: SshHostInput) => void;
  /** The buttons before **Try again**. */
  actions?: ReactNode;
  children: ReactNode;
  /** In a dialog: the classes of the box of the fields, and of the buttons. */
  bodyClass?: string;
  actionsClass?: string;
}

export function HostSignIn({
  host,
  locked,
  from,
  busy = false,
  onTry,
  actions,
  children,
  bodyClass,
  actionsClass = "env-actions",
}: HostSignInProps) {
  const id = useId();
  const [fields, setFields] = useState(() => fieldsOf(host));
  const hasStoredKey = host.auth === "stored_key" || host.auth === undefined;
  const ready = locked ? fields.passphrase !== "" : isSignInComplete(fields, hasStoredKey);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (ready && !busy) onTry({ ...hostInput(host.label, fields), id: host.id });
  };
  return (
    <form className={bodyClass ? "env-dialog__form" : "host-sign-in"} onSubmit={submit}>
      <div className={bodyClass ?? "host-sign-in__fields"}>
        {children}
        {locked ? (
          <div className="docker-field">
            <label className="t-label" htmlFor={`${id}-passphrase`}>
              Passphrase of the key for {host.label}
            </label>
            <input
              id={`${id}-passphrase`}
              className="input"
              type="password"
              autoComplete="off"
              autoFocus
              value={fields.passphrase}
              onChange={(event) =>
                setFields((prev) => ({ ...prev, passphrase: event.target.value }))
              }
            />
          </div>
        ) : (
          <>
            <div className="docker-field">
              <label className="t-label" htmlFor={`${id}-user`}>
                User on {host.label}
              </label>
              <input
                id={`${id}-user`}
                className="input"
                autoFocus
                spellCheck={false}
                value={fields.user}
                onChange={(event) => setFields((prev) => ({ ...prev, user: event.target.value }))}
              />
            </div>
            <SshSignInFields
              value={fields}
              onChange={(change) => setFields((prev) => ({ ...prev, ...change }))}
              from={from}
            />
          </>
        )}
      </div>
      <div className={actionsClass}>
        {actions}
        <button type="submit" className="btn btn--primary btn--sm" disabled={!ready || busy}>
          Try again
        </button>
      </div>
    </form>
  );
}
