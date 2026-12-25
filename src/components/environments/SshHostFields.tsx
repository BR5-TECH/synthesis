/**
 * The fields of an SSH host, for an environment and for an executor
 * (`../../../specifications/core/RNC-remote-connection.md` RNC-FR-SSHA).
 */
import { useId } from "react";

import { useWindowHost } from "../../state/windowHost";
import type { ComputeProvider, SshAuth } from "../../types";

export interface SshFields {
  host: string;
  port: number;
  user: string;
  auth: SshAuth;
  keyPath: string;
  jumpHostId: string | null;
  proxyCommand: string | null;
  secret: string;
  passphrase: string;
}

interface SshHostFieldsProps {
  value: SshFields;
  onChange: (change: Partial<SshFields>) => void;
  /** The hosts that a connection can go through. */
  jumpHosts: readonly ComputeProvider[];
  /** The hint of the stored key, which an empty field keeps. */
  storedHint?: string;
}

const auths = (host: string | null): readonly [SshAuth, string][] => [
  ["agent", `SSH agent of ${host ?? "this computer"}`],
  ["key_file", `Key file on ${host ?? "this computer"}`],
  ["stored_key", "Private key that Synthesis stores"],
  ["tailscale", "Tailscale SSH, with no key"],
];

export function SshHostFields({ value, onChange, jumpHosts, storedHint }: SshHostFieldsProps) {
  const id = useId();
  const host = useWindowHost();
  return (
    <>
      <div className="compute-form__row">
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
            placeholder="agent"
            onChange={(e) => onChange({ user: e.target.value })}
          />
        </div>
      </div>
      <div className="docker-field">
        <label className="t-label" htmlFor={`${id}-auth`}>
          Sign in with
        </label>
        <select
          id={`${id}-auth`}
          className="input"
          value={value.auth}
          onChange={(e) => onChange({ auth: e.target.value as SshAuth })}
        >
          {auths(host).map(([auth, label]) => (
            <option key={auth} value={auth}>
              {label}
            </option>
          ))}
        </select>
      </div>
      {value.auth === "tailscale" && (
        <p className="env-note">
          The host knows you from your tailnet. Tailscale SSH must be on there, and the rules of the
          tailnet must allow this user.
        </p>
      )}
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
      {(jumpHosts.length > 0 || value.jumpHostId) && (
        <div className="docker-field">
          <label className="t-label" htmlFor={`${id}-jump`}>
            Jump host <span className="docker-field__optional">(optional)</span>
          </label>
          <select
            id={`${id}-jump`}
            className="input"
            value={value.jumpHostId ?? ""}
            disabled={!!value.proxyCommand && !value.jumpHostId}
            onChange={(e) => onChange({ jumpHostId: e.target.value || null })}
          >
            <option value="">None</option>
            {jumpHosts.map((host) => (
              <option key={host.id} value={host.id}>
                {host.label}
              </option>
            ))}
          </select>
        </div>
      )}
      <div className="docker-field">
        <label className="t-label" htmlFor={`${id}-proxy`}>
          Proxy command <span className="docker-field__optional">(optional)</span>
        </label>
        <input
          id={`${id}-proxy`}
          className="input input--mono"
          value={value.proxyCommand ?? ""}
          placeholder="cloudflared access ssh --hostname %h"
          spellCheck={false}
          autoComplete="off"
          disabled={!!value.jumpHostId && !value.proxyCommand}
          aria-describedby={`${id}-proxy-note`}
          onChange={(e) => onChange({ proxyCommand: e.target.value || null })}
        />
        <p className="env-note" id={`${id}-proxy-note`}>
          {value.jumpHostId
            ? "A connection uses a jump host or a proxy command, and not both."
            : `This program makes the connection, for example through a tunnel. It runs on ${host ?? "this computer"} with your rights. %h is the host, %p is the port.`}
        </p>
      </div>
    </>
  );
}
