/**
 * The settings of the service of a connected environment
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-ENVS,
 * RNU-FR-DIRW, RNU-FR-CODE, RNU-FR-KEEP, RNU-FR-LOCK, RNU-FR-RHBU).
 */
import { useCallback, useEffect, useId, useState, type ReactNode } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import type {
  DirectSetup,
  Environment,
  EnvironmentStatus,
  PairedLaptop,
  SettingsGroup,
  SettingsLeft,
} from "../../types";
import { CopyableText } from "../hosts/CopyableText";
import { SudoPassword } from "../hosts/SudoPassword";
import { CopyLeft, isInstalled, useEnvironmentInstall } from "./CopyLeft";
import { codeOf, groupNames, secondsUntil, sentenceOf } from "./environmentText";
import { SecretModeChoice, SettingsGroups, useSettingsGroups } from "./FirstSetup";
import { LockedSecrets } from "./LockedSecrets";
import { useChangedSettings } from "./useChangedSettings";

const NO_DOCKER: readonly SettingsLeft[] = [{ name: "Docker", reason: "docker_not_verified" }];

export function ServiceSettings({ environment }: { environment: Environment }) {
  const id = environment.id;
  const [status, setStatus] = useState<EnvironmentStatus | null>(null);
  const [laptops, setLaptops] = useState<readonly PairedLaptop[]>([]);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const docker = useEnvironmentInstall(id, "docker");

  const act = useCallback(async (what: string, work: () => Promise<unknown>) => {
    setBusy(true);
    setError("");
    try {
      await work();
    } catch (reason) {
      logWarn(["frontend"], "an environment setting was refused", { what, code: codeOf(reason) });
      setError(sentenceOf(reason));
    } finally {
      setBusy(false);
    }
  }, []);

  const read = useCallback(async () => {
    const [now, paired] = await Promise.all([
      api.environmentStatus(id),
      api.listPairedLaptops(id),
    ]);
    setStatus(now);
    setLaptops(paired);
  }, [id]);
  useEffect(() => void act("read", read), [act, read]);

  if (!status) return error ? <p className="docker-alert">{error}</p> : null;

  const { host } = status;
  // Only SSH can start a service (RNC-FR-SSHX).
  const comesBack = environment.sshHost ? (
    "Until then it starts at the next connection."
  ) : (
    <>
      Until then, start it there after a restart:{" "}
      <code>~/.synthesis-host/bin/current/synthesis-host install</code>
    </>
  );
  return (
    <div className="env-service">
      <p className="compute-card__facts">
        {host.user}@{host.name}, {host.os} {host.arch}, service {host.build.slice(0, 8)}
      </p>
      {error && (
        <p className="docker-alert" role="alert">
          {error}
        </p>
      )}
      {(status.endsWithLogin || status.autostart === "needs_linger") && (
        <KeepsRunning
          environment={environment}
          warns={status.endsWithLogin}
          text={
            status.endsWithLogin ? (
              "This host ends your programs when you log out, so runs stop with the connection."
            ) : (
              <>The service does not start with the host yet. {comesBack}</>
            )
          }
          onDone={() => void act("read", read)}
        />
      )}
      {environment.keyNotKept && (
        <p className="docker-alert" role="alert">
          The keychain of this computer did not store the key of the secrets. After a restart of the
          host, this computer cannot unlock them. Allow Synthesis to use the keychain, then connect
          again.
        </p>
      )}
      {status.locked ? (
        <LockedSecrets environment={id} name={environment.name} onReset={() => void act("read", read)} />
      ) : (
        <section>
          <h3 className="env-heading">Where the key of the secrets is kept</h3>
          <SecretModeChoice
            value={status.secretMode}
            disabled={busy}
            onChange={(mode) =>
              void act("mode", async () => setStatus(await api.setEnvironmentSecretMode(id, mode)))
            }
          />
          {(status.secretMode === "kept" || !environment.sshHost) &&
            status.autostart === "not_available" && (
              <p className="env-note">This host cannot start the service by itself. {comesBack}</p>
            )}
        </section>
      )}
      {/* RNU-FR-JQTP: a later visit offers the installation too. */}
      {!status.locked && (!status.dockerWorks || docker.answer) && (
        <section>
          <h3 className="env-heading">Docker</h3>
          <CopyLeft
            name={environment.name}
            docker={docker}
            left={status.dockerWorks ? [] : NO_DOCKER}
            onInstalled={() => void act("read", read)}
          />
        </section>
      )}
      <CopyAgain environment={environment} onCopied={() => void act("read", read)} />
      <DirectConnections
        key={`${status.direct.enabled}:${status.direct.address}:${status.direct.port}`}
        environment={id}
        status={status}
        laptops={laptops}
        busy={busy}
        onChange={(direct) =>
          void act("direct", async () => {
            await api.setDirectConnections(id, direct);
            // RNC-FR-PSSH: this computer is connected, so it needs no code.
            if (direct.enabled) await api.pairConnectedLaptop(id);
            await read();
          })
        }
        onPairThis={() =>
          void act("pair", async () => {
            await api.pairConnectedLaptop(id);
            await read();
          })
        }
        onRemove={(laptop) =>
          void act("laptop", async () => setLaptops(await api.removePairedLaptop(id, laptop)))
        }
      />
    </div>
  );
}

interface KeepsRunningProps {
  environment: Environment;
  /** What does not work without it. */
  text: ReactNode;
  /** The runs stop without it. */
  warns: boolean;
  onDone: () => void;
}

/** RNU-FR-RHBU: let the services of the user run with no login. */
function KeepsRunning({ environment, text, warns, onDone }: KeepsRunningProps) {
  const { answer, busy, error, install } = useEnvironmentInstall(environment.id, "linger");
  const allow = async (password?: string) => {
    const made = await install(password);
    if (made && isInstalled(made)) onDone();
  };
  const command = answer?.state === "by_hand" ? answer.command : null;
  const label = `Keep my programs running on ${environment.name}`;
  return (
    <section>
      <p className={warns ? "env-note env-note--error" : "env-note"}>{text}</p>
      {command && (
        <>
          <p className="env-note">
            Synthesis cannot change this by itself. Run this on the host, then check again:
          </p>
          <CopyableText text={command} />
        </>
      )}
      {answer?.state === "needs_password" ? (
        // RNU-FR-MWSE.
        <SudoPassword
          autoFocus
          host={environment.name}
          command={answer.command}
          busy={busy}
          label={label}
          doing="Changing it…"
          onSubmit={(password) => void allow(password)}
        />
      ) : (
        <button
          type="button"
          className="btn btn--default btn--sm"
          aria-disabled={busy}
          onClick={() => {
            if (!busy) void allow();
          }}
        >
          {command ? "Check again" : label}
        </button>
      )}
      {error && (
        <p className="docker-alert" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}

/** RNV-FR-COPY. */
function CopyAgain({ environment, onCopied }: { environment: Environment; onCopied: () => void }) {
  const [open, setOpen] = useState(false);
  const { chosen, toggle } = useSettingsGroups();
  const [changed, readChanged] = useChangedSettings(environment.id);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [left, setLeft] = useState<readonly SettingsLeft[] | null>(null);

  const copy = async (groups: SettingsGroup[], secretsOnly = false) => {
    setBusy(true);
    setError("");
    try {
      setLeft(await api.copySettingsToEnvironment(environment.id, groups, secretsOnly));
      setOpen(false);
      readChanged();
      onCopied();
    } catch (reason) {
      setError(sentenceOf(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section>
      <h3 className="env-heading">Settings of this computer</h3>
      {left !== null && (
        <div role="status">
          <p className="env-note">The settings were copied to {environment.name}.</p>
          <CopyLeft name={environment.name} left={left} />
        </div>
      )}
      {/* RNU-FR-CHNG. */}
      {changed.length > 0 && !open && (
        <>
          <p className="env-note env-note--error">
            A key or a token changed on this computer after the last copy: {groupNames(changed)}.
            {" "}{environment.name} still has the earlier one.
          </p>
          <button
            type="button"
            className="btn btn--default btn--sm"
            disabled={busy}
            onClick={() => void copy([...changed], true)}
          >
            Update on {environment.name}
          </button>
        </>
      )}
      {open ? (
        <>
          <SettingsGroups chosen={chosen} onToggle={toggle} />
          <p className="env-note">
            A copied entry replaces the one with the same name on {environment.name}. Others stay.
          </p>
          <div className="env-actions">
            <button
              type="button"
              className="btn btn--primary btn--sm"
              disabled={busy || chosen.size === 0}
              onClick={() => void copy([...chosen])}
            >
              {busy ? "Copying…" : "Copy"}
            </button>
            <button type="button" className="btn btn--ghost btn--sm" onClick={() => setOpen(false)}>
              Cancel
            </button>
          </div>
        </>
      ) : (
        <button type="button" className="btn btn--default btn--sm" onClick={() => setOpen(true)}>
          Copy to {environment.name}…
        </button>
      )}
      {error && (
        <p className="docker-alert" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}

interface DirectConnectionsProps {
  environment: string;
  status: EnvironmentStatus;
  laptops: readonly PairedLaptop[];
  busy: boolean;
  onChange: (direct: DirectSetup) => void;
  onPairThis: () => void;
  onRemove: (laptop: string) => void;
}

/** RNU-FR-BPVJ: the place to listen, and the address of each choice. */
type Place = "each" | "tailscale" | "one";
const EACH = "0.0.0.0";
const TAILSCALE = "tailscale";
const placeOf = (address: string): Place =>
  address === EACH ? "each" : address === TAILSCALE ? "tailscale" : "one";

const PLACE_NOTE: Record<Place, string> = {
  each: "A paired computer can connect from each network that reaches the host.",
  tailscale: "Only the computers of your tailnet reach the service, from each place.",
  one: "Enter an address of the host, to use one of its networks alone.",
};

function DirectConnections({
  environment,
  status,
  laptops,
  busy,
  onChange,
  onPairThis,
  onRemove,
}: DirectConnectionsProps) {
  const [address, setAddress] = useState(status.direct.address);
  const [port, setPort] = useState(status.direct.port);
  const [place, setPlace] = useState(() => placeOf(status.direct.address));
  const id = useId();
  const { enabled } = status.direct;
  const hasTailscale = status.tailscale !== "not_installed" || place === "tailscale";
  const isAway = place === "tailscale" && status.tailscale !== "running";
  const choosePlace = (next: Place) => {
    setPlace(next);
    setAddress(next === "each" ? EACH : next === "tailscale" ? TAILSCALE : "");
  };
  const changed = address !== status.direct.address || port !== status.direct.port;

  return (
    <section>
      <h3 className="env-heading">Direct connections</h3>
      <label className="env-choice__item">
        <input
          type="checkbox"
          checked={enabled}
          disabled={busy || (!enabled && (!address.trim() || !port))}
          onChange={() =>
            onChange(
              // An entry that is not applied does not change the stored setup.
              enabled
                ? { ...status.direct, enabled: false }
                : { enabled: true, address: address.trim(), port },
            )
          }
        />
        <span>
          <span className="env-choice__name">Accept connections from the network</span>
          <span className="env-choice__note">
            A paired computer has all the rights of the account {status.host.user} on this host,
            terminals included. Use it on a network that you trust.
          </span>
        </span>
      </label>
      <div className="compute-form__row">
        <div className="docker-field">
          <label className="t-label" htmlFor={`${id}-place`}>
            Listen on
          </label>
          <select
            id={`${id}-place`}
            className="select"
            value={place}
            aria-describedby={`${id}-place-note`}
            onChange={(event) => choosePlace(event.target.value as Place)}
          >
            <option value="each">Each network</option>
            {hasTailscale && <option value="tailscale">Only Tailscale</option>}
            <option value="one">One address</option>
          </select>
        </div>
        {place === "one" && (
          <div className="docker-field">
            <label className="t-label" htmlFor={`${id}-address`}>
              Address
            </label>
            <input
              id={`${id}-address`}
              className="input input--mono"
              value={address}
              placeholder="192.0.2.7"
              onChange={(event) => setAddress(event.target.value)}
            />
          </div>
        )}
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
            value={port || ""}
            onChange={(event) => setPort(Number(event.target.value) || 0)}
          />
        </div>
      </div>
      <p
        className={isAway ? "env-note env-note--error" : "env-note"}
        id={`${id}-place-note`}
      >
        {PLACE_NOTE[place]}
        {isAway && " Tailscale is not connected on the host now."}
      </p>
      {enabled && changed && (
        <button
          type="button"
          className="btn btn--default btn--sm"
          disabled={busy || !address.trim() || !port}
          onClick={() => onChange({ enabled, address: address.trim(), port })}
        >
          Apply
        </button>
      )}
      {enabled && (
        <>
          {!status.paired && (
            <button type="button" className="btn btn--default btn--sm" disabled={busy} onClick={onPairThis}>
              Use a direct connection from this computer
            </button>
          )}
          <ul className="env-list" aria-label="Paired computers">
            {laptops.map((laptop) => (
              <li key={laptop.id}>
                <span className="env-list__what">
                  <span className="env-list__name">{laptop.name || "Unnamed computer"}</span>
                  <span className="env-list__state">
                    Last connected {new Date(laptop.lastSeenMs).toLocaleString()}
                  </span>
                </span>
                <button
                  type="button"
                  className="btn btn--ghost btn--sm"
                  disabled={busy}
                  aria-label={`Remove ${laptop.name || "Unnamed computer"}`}
                  onClick={() => onRemove(laptop.id)}
                >
                  Remove
                </button>
              </li>
            ))}
          </ul>
          <PairingCode environment={environment} />
        </>
      )}
    </section>
  );
}

/** RNU-FR-CODE. */
function PairingCode({ environment }: { environment: string }) {
  const [code, setCode] = useState<{ text: string; untilMs: number } | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!code) return;
    const timer = setInterval(() => {
      const next = Date.now();
      setNow(next);
      if (next >= code.untilMs) setCode(null);
    }, 1000);
    return () => clearInterval(timer);
  }, [code]);

  const make = async () => {
    setError("");
    setCopied(false);
    try {
      const made = await api.createPairingCode(environment);
      setNow(Date.now());
      setCode({ text: made.code, untilMs: Date.now() + made.validMs });
    } catch (reason) {
      setError(sentenceOf(reason));
    }
  };

  if (!code) {
    return (
      <>
        <button type="button" className="btn btn--default btn--sm" onClick={() => void make()}>
          Pair another computer…
        </button>
        {error && (
          <p className="docker-alert" role="alert">
            {error}
          </p>
        )}
      </>
    );
  }
  const left = secondsUntil(code.untilMs, now);
  return (
    <div className="env-code">
      <code className="compute-confirm__key">{code.text}</code>
      <div className="env-actions">
        <button
          type="button"
          className="btn btn--default btn--sm"
          onClick={() =>
            void navigator.clipboard
              .writeText(code.text)
              .then(() => setCopied(true))
              .catch(() => setError("The code was not copied. Select it and copy it."))
          }
        >
          {copied ? "Copied" : "Copy"}
        </button>
        <span className="env-note">
          Paste it on the other computer. It works one time, for {Math.floor(left / 60)} min{" "}
          {left % 60} s.
        </span>
      </div>
    </div>
  );
}
