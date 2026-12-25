/**
 * The fields of an SSH host, for an environment and for an executor
 * (`../../../specifications/core/CPV-compute-providers.md` CPV-FR-WQZD).
 */
import { useId } from "react";

import type { ComputeProvider, SshAuth } from "../../types";
import type { SshFields } from "./hostModel";

interface FieldsProps {
  value: SshFields;
  onChange: (change: Partial<SshFields>) => void;
  /** The computer that connects, or `null` for this one. */
  from: string | null;
}

interface SignInProps extends FieldsProps {
  /** The hint of the stored key, which an empty field keeps. */
  storedHint?: string;
}

interface WayProps extends FieldsProps {
  /** The hosts that a connection can go through. */
  jumpHosts: readonly ComputeProvider[];
}

const auths = (host: string | null): readonly [SshAuth, string][] => [
  ["automatic", "Automatic, as ssh does"],
  ["agent", `SSH agent of ${host ?? "this computer"}`],
  ["key_file", `Key file on ${host ?? "this computer"}`],
  ["stored_key", "Private key that Synthesis stores"],
  ["tailscale", "Tailscale SSH, with no key"],
];

const AUTH_NOTES: Partial<Record<SshAuth, string>> = {
  automatic: "Synthesis offers the keys of the SSH agent, and then the usual key files in ~/.ssh.",
  tailscale:
    "The host knows you from your tailnet. Tailscale SSH must be on there, and the rules of the tailnet must allow this user.",
};

/** Each field, for an edit. */
export function SshHostFields({ jumpHosts, storedHint, ...rest }: SignInProps & WayProps) {
  return (
    <>
      <AddressFields {...rest} />
      <SshSignInFields {...rest} storedHint={storedHint} />
      <SshWayFields {...rest} jumpHosts={jumpHosts} />
    </>
  );
}

function AddressFields({ value, onChange }: FieldsProps) {
  const id = useId();
  return (
    <>
      <div className="docker-field">
        <label className="t-label" htmlFor={`${id}-host`}>
          Host
        </label>
        <input
          id={`${id}-host`}
          className="input"
          value={value.host}
          placeholder="build.example.com"
          onChange={(e) => onChange({ host: e.target.value })}
        />
      </div>
      <div className="compute-form__row">
        <div className="docker-field">
          <label className="t-label" htmlFor={`${id}-port`}>
            Port
          </label>
          <input
            id={`${id}-port`}
            className="input"
            type="number"
            min={1}
            max={65535}
            value={value.port || ""}
            onChange={(e) => onChange({ port: Number(e.target.value) || 0 })}
          />
        </div>
        <div className="docker-field">
          <label className="t-label" htmlFor={`${id}-user`}>
            User
          </label>
          <input
            id={`${id}-user`}
            className="input"
            value={value.user}
            placeholder="Your user name here"
            onChange={(e) => onChange({ user: e.target.value })}
          />
        </div>
      </div>
    </>
  );
}

export function SshSignInFields({ value, onChange, from: host, storedHint }: SignInProps) {
  const id = useId();
  return (
    <>
      <div className="docker-field">
        <label className="t-label" htmlFor={`${id}-auth`}>
          Sign in with
        </label>
        <select
          id={`${id}-auth`}
          className="select"
          value={value.auth}
          aria-describedby={AUTH_NOTES[value.auth] ? `${id}-auth-note` : undefined}
          onChange={(e) => onChange({ auth: e.target.value as SshAuth })}
        >
          {auths(host).map(([auth, label]) => (
            <option key={auth} value={auth}>
              {label}
            </option>
          ))}
        </select>
        {AUTH_NOTES[value.auth] && (
          <p className="env-note" id={`${id}-auth-note`}>
            {AUTH_NOTES[value.auth]}
          </p>
        )}
      </div>
      {value.auth === "key_file" && (
        <div className="docker-field">
          <label className="t-label" htmlFor={`${id}-key-path`}>
            Path of the key file
          </label>
          <input
            id={`${id}-key-path`}
            className="input input--mono"
            value={value.keyPath}
            placeholder="~/.ssh/id_ed25519"
            onChange={(e) => onChange({ keyPath: e.target.value })}
          />
        </div>
      )}
      {value.auth === "stored_key" && (
        <div className="docker-field">
          <label className="t-label" htmlFor={`${id}-secret`}>
            Private key
          </label>
          <textarea
            id={`${id}-secret`}
            className="textarea input--mono compute-form__key"
            rows={4}
            spellCheck={false}
            value={value.secret}
            placeholder={storedHint ?? "-----BEGIN OPENSSH PRIVATE KEY-----"}
            onChange={(e) => onChange({ secret: e.target.value })}
          />
        </div>
      )}
      {(value.auth === "key_file" || value.auth === "stored_key") && (
        <div className="docker-field">
          <label className="t-label" htmlFor={`${id}-passphrase`}>
            Passphrase <span className="docker-field__optional">(optional)</span>
          </label>
          <input
            id={`${id}-passphrase`}
            className="input"
            type="password"
            autoComplete="off"
            value={value.passphrase}
            onChange={(e) => onChange({ passphrase: e.target.value })}
          />
        </div>
      )}
    </>
  );
}

export function SshWayFields({ value, onChange, from: host, jumpHosts }: WayProps) {
  const id = useId();
  // The author can have removed the jump host. It stays to see, so that the
  // author can leave it.
  const isGone = !!value.jumpHostId && !jumpHosts.some((one) => one.id === value.jumpHostId);
  const usesProxy = !!value.proxyCommand && !value.jumpHostId;
  const usesJump = !!value.jumpHostId && !value.proxyCommand;
  return (
    <>
      {(jumpHosts.length > 0 || value.jumpHostId) && (
        <div className="docker-field">
          <label className="t-label" htmlFor={`${id}-jump`}>
            Jump host <span className="docker-field__optional">(optional)</span>
          </label>
          <select
            id={`${id}-jump`}
            className="select ssh-through"
            value={value.jumpHostId ?? ""}
            disabled={usesProxy}
            aria-describedby={usesProxy ? `${id}-jump-note` : undefined}
            onChange={(e) => onChange({ jumpHostId: e.target.value || null })}
          >
            <option value="">None</option>
            {isGone && <option value={value.jumpHostId ?? ""}>Removed host</option>}
            {jumpHosts.map((host) => (
              <option key={host.id} value={host.id}>
                {host.label}
              </option>
            ))}
          </select>
          {usesProxy && (
            <p className="env-note" id={`${id}-jump-note`}>
              Clear the proxy command to use a jump host.
            </p>
          )}
        </div>
      )}
      <div className="docker-field">
        <label className="t-label" htmlFor={`${id}-proxy`}>
          Proxy command <span className="docker-field__optional">(optional)</span>
        </label>
        <input
          id={`${id}-proxy`}
          className="input input--mono ssh-through"
          value={value.proxyCommand ?? ""}
          placeholder="cloudflared access ssh --hostname %h"
          spellCheck={false}
          autoComplete="off"
          disabled={usesJump}
          aria-describedby={`${id}-proxy-note`}
          onChange={(e) => onChange({ proxyCommand: e.target.value || null })}
        />
        <p className="env-note" id={`${id}-proxy-note`}>
          {usesJump
            ? "Set the jump host to None to use a proxy command."
            : `This program makes the connection, for example through a tunnel. It runs on ${host ?? "this computer"} with your rights. %h is the host, %p is the port.`}
        </p>
      </div>
    </>
  );
}
