/**
 * How a new environment is reached: an SSH host, or a pairing code
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-ADDS).
 */
import { useEffect, useId, useState, type FormEvent } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import type {
  ComputeProvider,
  ConnectInput,
  SshConfigHost,
  TailscaleComputers,
} from "../../types";
import { SshHostFields, type SshFields } from "./SshHostFields";

interface AddEnvironmentProps {
  /** `name` is what the author calls the host. */
  onConnect: (input: ConnectInput, name: string) => void;
  onPair: (code: string, address: string | null) => void;
  onBack: (() => void) | null;
}

const NEW: SshFields & { label: string } = {
  label: "",
  host: "",
  port: 22,
  user: "",
  auth: "agent",
  keyPath: "",
  jumpHostId: null,
  proxyCommand: null,
  secret: "",
  passphrase: "",
};

/** What a host of the SSH configuration gives. */
function fromConfig(entry: SshConfigHost, saved: readonly ComputeProvider[]): typeof NEW {
  const jump = saved.find((host) => host.label === entry.jump || host.host === entry.jump);
  return {
    ...NEW,
    label: entry.alias,
    host: entry.host,
    port: entry.port,
    user: entry.user,
    auth: entry.keyPath ? "key_file" : "agent",
    keyPath: entry.keyPath,
    jumpHostId: jump?.id ?? null,
    proxyCommand: entry.proxyCommand || null,
  };
}

/** RNU-FR-WAPS: why the computers of the tailnet are not in the list. */
const TAILSCALE_NOTE: Partial<Record<TailscaleComputers["state"], string>> = {
  stopped: "Tailscale is not connected. Connect it to choose a computer of your tailnet.",
  needs_sign_in: "Tailscale needs a sign-in. Sign in to choose a computer of your tailnet.",
};

export function AddEnvironment({ onConnect, onPair, onBack }: AddEnvironmentProps) {
  const [way, setWay] = useState<"ssh" | "code">("ssh");
  const [saved, setSaved] = useState<readonly ComputeProvider[]>([]);
  const [config, setConfig] = useState<readonly SshConfigHost[]>([]);
  const [tailnet, setTailnet] = useState<TailscaleComputers | null>(null);
  /** `new`, `saved:<id>`, `config:<alias>`, or `tailnet:<address>`. */
  const [source, setSource] = useState("new");
  const [fields, setFields] = useState(NEW);
  const [code, setCode] = useState("");
  const [address, setAddress] = useState("");
  const id = useId();

  useEffect(() => {
    let live = true;
    void Promise.all([api.listLaptopSshHosts(), api.listSshConfigHosts()])
      .then(([hosts, entries]) => {
        if (!live) return;
        setSaved(hosts ?? []);
        setConfig(entries ?? []);
        if (hosts?.length) setSource(`saved:${hosts[0].id}`);
      })
      .catch((error: unknown) =>
        logWarn(["frontend"], "the ssh hosts could not be read", { error: String(error) }),
      );
    // It asks another program, so the form does not wait for it.
    void api
      .listTailscaleComputers()
      .then((found) => live && setTailnet(found ?? null))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);

  const entry = config.find((host) => source === `config:${host.alias}`);
  const usesForm = !source.startsWith("saved:");
  const missesJump = !!entry?.jump && fields.jumpHostId === null;

  const choose = (next: string) => {
    setSource(next);
    const chosen = config.find((host) => next === `config:${host.alias}`);
    const computer = tailnet?.computers.find((one) => next === `tailnet:${one.address}`);
    if (chosen) setFields(fromConfig(chosen, saved));
    else if (computer)
      setFields({
        ...NEW,
        label: computer.name,
        host: computer.address,
        auth: computer.tailscaleSsh ? "tailscale" : "agent",
      });
    else if (next === "new") setFields(NEW);
  };

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (way === "code") {
      onPair(code, address.trim() || null);
      return;
    }
    if (!usesForm) {
      const sshHost = source.slice("saved:".length);
      onConnect({ sshHost }, saved.find((host) => host.id === sshHost)?.label ?? "The host");
      return;
    }
    const { secret, passphrase, label, ...rest } = fields;
    const name = label.trim() || rest.host.trim();
    onConnect(
      {
        newHost: {
          ...rest,
          label: name,
          secret: rest.auth === "stored_key" ? secret : undefined,
          passphrase:
            rest.auth === "agent" || rest.auth === "tailscale" ? undefined : passphrase || undefined,
        },
      },
      name,
    );
  };

  const ready =
    way === "code"
      ? code.trim() !== ""
      : !usesForm ||
        (fields.host.trim() !== "" &&
          fields.user.trim() !== "" &&
          (fields.auth !== "key_file" || fields.keyPath.trim() !== "") &&
          (fields.auth !== "stored_key" || fields.secret.trim() !== ""));

  return (
    <form className="env-dialog__form" onSubmit={submit}>
      <div className="modal__body env-dialog__scroll">
        <div className="env-choice" role="radiogroup" aria-label="How to reach the environment">
          <label className="env-choice__item">
            <input
              type="radio"
              name={`${id}-way`}
              checked={way === "ssh"}
              onChange={() => setWay("ssh")}
            />
            <span>
              <span className="env-choice__name">Over SSH</span>
              <span className="env-choice__note">
                Synthesis installs its service on the host and connects through SSH.
              </span>
            </span>
          </label>
          <label className="env-choice__item">
            <input
              type="radio"
              name={`${id}-way`}
              checked={way === "code"}
              onChange={() => setWay("code")}
            />
            <span>
              <span className="env-choice__name">With a pairing code</span>
              <span className="env-choice__note">
                The service runs already, and this computer reaches it on a network.
              </span>
            </span>
          </label>
        </div>
        {way === "code" ? (
          <>
            <div className="docker-field">
              <label className="t-label" htmlFor={`${id}-code`}>
                Pairing code
              </label>
              <textarea
                id={`${id}-code`}
                className="textarea input--mono"
                rows={3}
                spellCheck={false}
                value={code}
                aria-describedby={`${id}-code-note`}
                onChange={(e) => setCode(e.target.value)}
              />
              <p className="env-note" id={`${id}-code-note`}>
                Make one in the settings of the environment on a connected computer. Or unpack the
                service package on the host, and run{" "}
                <code>./synthesis-host pair 0.0.0.0:7421</code> there.
              </p>
            </div>
            <div className="docker-field">
              <label className="t-label" htmlFor={`${id}-address`}>
                Address of the host <span className="docker-field__optional">(optional)</span>
              </label>
              <input
                id={`${id}-address`}
                className="input input--mono"
                value={address}
                placeholder="box.example.com:7421"
                spellCheck={false}
                aria-describedby={`${id}-address-note`}
                onChange={(e) => setAddress(e.target.value)}
              />
              <p className="env-note" id={`${id}-address-note`}>
                The code names the addresses that the host knows. Enter another one for a VPN or a
                forwarded port.
              </p>
            </div>
          </>
        ) : (
          <>
            <div className="docker-field">
              <label className="t-label" htmlFor={`${id}-source`}>
                SSH host
              </label>
              <select
                id={`${id}-source`}
                className="select"
                value={source}
                onChange={(e) => choose(e.target.value)}
              >
                {saved.length > 0 && (
                  <optgroup label="Saved">
                    {saved.map((host) => (
                      <option key={host.id} value={`saved:${host.id}`}>
                        {host.label} ({host.user}@{host.host})
                      </option>
                    ))}
                  </optgroup>
                )}
                {config.length > 0 && (
                  <optgroup label="From ~/.ssh/config">
                    {config.map((host) => (
                      <option key={host.alias} value={`config:${host.alias}`}>
                        {host.alias}
                      </option>
                    ))}
                  </optgroup>
                )}
                {tailnet !== null && tailnet.computers.length > 0 && (
                  <optgroup label="From Tailscale">
                    {tailnet.computers.map((one) => (
                      <option key={one.address} value={`tailnet:${one.address}`}>
                        {one.name}
                        {!one.online && " (offline)"}
                      </option>
                    ))}
                  </optgroup>
                )}
                <option value="new">New host</option>
              </select>
              {tailnet && TAILSCALE_NOTE[tailnet.state] && (
                <p className="env-note">{TAILSCALE_NOTE[tailnet.state]}</p>
              )}
            </div>
            {usesForm && (
              <>
                <div className="docker-field">
                  <label className="t-label" htmlFor={`${id}-label`}>
                    Name
                  </label>
                  <input
                    id={`${id}-label`}
                    className="input"
                    value={fields.label}
                    placeholder={fields.host || "Build box"}
                    onChange={(e) => setFields((prev) => ({ ...prev, label: e.target.value }))}
                  />
                </div>
                <SshHostFields
                  value={fields}
                  onChange={(change) => setFields((prev) => ({ ...prev, ...change }))}
                  jumpHosts={saved}
                />
                {missesJump && (
                  <p className="env-note env-note--error" role="alert">
                    This host is behind {entry?.jump}. Add {entry?.jump} as an SSH host in Settings,
                    Compute first.
                  </p>
                )}
              </>
            )}
          </>
        )}
      </div>
      <div className="modal__actions">
        {onBack && (
          <button type="button" className="btn btn--ghost btn--sm" onClick={onBack}>
            Back
          </button>
        )}
        <button
          type="submit"
          className="btn btn--primary btn--sm"
          disabled={!ready || (way === "ssh" && missesJump)}
        >
          {way === "code" ? "Pair" : "Connect"}
        </button>
      </div>
    </form>
  );
}
