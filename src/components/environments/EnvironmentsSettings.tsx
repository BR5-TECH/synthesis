/**
 * Global settings → **Environments**
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-ENVS).
 *
 * The connections are records of this laptop. What stands under a connected
 * environment is asked from its service. Every change applies at once, so the
 * section holds no dirty state.
 */
import { useCallback, useEffect, useId, useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import { useEnvironments, useEnvironmentsLoaded } from "../../state/environments";
import type { ComputeProvider, Environment, EnvironmentWay } from "../../types";
import { ApprovalNotice } from "./ApprovalNotice";
import { codeOf, sentenceOf, STATE_TEXT, TRANSPORT_TEXT, WAY_TEXT } from "./environmentText";
import { ServiceSettings } from "./ServiceSettings";

export function EnvironmentsSettings() {
  const environments = useEnvironments();
  const loaded = useEnvironmentsLoaded();
  const [hosts, setHosts] = useState<readonly ComputeProvider[]>([]);

  useEffect(() => {
    let live = true;
    void api
      .listLaptopSshHosts()
      .then((list) => live && setHosts(list ?? []))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);

  return (
    <div className="env-settings">
      <p className="t-p">
        A remote environment is a computer where Synthesis works for you. Its projects, runs, and
        settings are there, so they go on while this computer is closed.
      </p>
      {loaded && environments.length === 0 && (
        <p className="env-note">
          There is none yet. Choose <strong>Connect to a remote environment</strong> in the project
          picker to add one.
        </p>
      )}
      {environments.map((environment) => (
        <EnvironmentCard key={environment.id} environment={environment} hosts={hosts} />
      ))}
    </div>
  );
}

interface EnvironmentCardProps {
  environment: Environment;
  hosts: readonly ComputeProvider[];
}

function EnvironmentCard({ environment, hosts }: EnvironmentCardProps) {
  const [name, setName] = useState(environment.name);
  const [addresses, setAddresses] = useState(environment.ownAddresses?.join(", ") ?? "");
  const [error, setError] = useState("");
  const [asks, setAsks] = useState(false);
  const id = useId();
  const connected = environment.state === "connected";
  const saved = environment.ownAddresses?.join(", ") ?? "";
  useEffect(() => setAddresses(saved), [saved]);

  const act = useCallback(async (what: string, work: () => Promise<unknown>) => {
    setError("");
    try {
      await work();
    } catch (reason) {
      logWarn(["frontend"], "an environment setting was refused", { what, code: codeOf(reason) });
      setError(sentenceOf(reason));
    }
  }, []);

  const save = (change: {
    name?: string;
    way?: EnvironmentWay;
    sshHost?: string | null;
    addresses?: string;
  }) => {
    const list = (change.addresses ?? saved)
      .split(/[\s,]+/)
      .map((address) => address.trim())
      .filter(Boolean);
    return act("save", () =>
      api.saveEnvironment({
        id: environment.id,
        name: change.name ?? environment.name,
        way: change.way ?? environment.way,
        sshHost: change.sshHost === undefined ? (environment.sshHost ?? null) : change.sshHost,
        ownAddresses: list,
      }),
    );
  };

  return (
    <section className="compute-card env-card" aria-label={environment.name}>
      <div className="compute-card__head">
        <span className="compute-card__name">{environment.name}</span>
        <span className="env-list__state" data-state={environment.state}>
          {STATE_TEXT[environment.state]}
          {environment.transport && ` over ${TRANSPORT_TEXT[environment.transport]}`}
        </span>
        <span className="env-dialog__gap" />
        <button
          type="button"
          className="btn btn--default btn--sm"
          onClick={() =>
            void act("connect", async () => {
              if (connected) return api.disconnectEnvironment(environment.id);
              const answer = await api.connectEnvironment({ environment: environment.id });
              if (answer.failure) setError(answer.failure.message);
            })
          }
        >
          {connected ? "Disconnect" : "Connect"}
        </button>
      </div>
      <div className="compute-form__row">
        <div className="docker-field">
          <label className="t-label" htmlFor={`${id}-name`}>
            Name
          </label>
          <input
            id={`${id}-name`}
            className="input"
            value={name}
            onChange={(event) => setName(event.target.value)}
            onBlur={() => {
              if (!name.trim()) setName(environment.name);
              else if (name.trim() !== environment.name) void save({ name: name.trim() });
            }}
          />
        </div>
        <div className="docker-field">
          <label className="t-label" htmlFor={`${id}-way`}>
            Connection
          </label>
          <select
            id={`${id}-way`}
            className="input"
            value={environment.way}
            onChange={(event) => void save({ way: event.target.value as EnvironmentWay })}
          >
            {(Object.keys(WAY_TEXT) as EnvironmentWay[]).map((way) => (
              <option key={way} value={way}>
                {WAY_TEXT[way]}
              </option>
            ))}
          </select>
        </div>
      </div>
      <div className="compute-form__row">
        <div className="docker-field">
          <label className="t-label" htmlFor={`${id}-ssh`}>
            SSH host
          </label>
          <select
            id={`${id}-ssh`}
            className="input"
            value={environment.sshHost ?? ""}
            onChange={(event) => void save({ sshHost: event.target.value || null })}
          >
            <option value="">None</option>
            {hosts.map((host) => (
              <option key={host.id} value={host.id}>
                {host.label} ({host.user}@{host.host})
              </option>
            ))}
          </select>
        </div>
        {environment.direct && (
          <div className="docker-field">
            <label className="t-label" htmlFor={`${id}-addresses`}>
              Your addresses for the direct connection{" "}
              <span className="docker-field__optional">(optional)</span>
            </label>
            <input
              id={`${id}-addresses`}
              className="input input--mono"
              value={addresses}
              placeholder="box.example.com:7421"
              spellCheck={false}
              aria-describedby={`${id}-addresses-note`}
              onChange={(event) => setAddresses(event.target.value)}
              onBlur={() => addresses !== saved && void save({ addresses })}
            />
          </div>
        )}
      </div>
      {environment.direct && (
        <p className="env-note" id={`${id}-addresses-note`}>
          The host says that it answers on {environment.direct.addresses.join(", ")}, port{" "}
          {environment.direct.port}. Add others for a VPN or a forwarded port, with a comma between
          them.
        </p>
      )}
      {environment.approval && (
        <div role="status">
          <ApprovalNotice name={environment.name} address={environment.approval} />
        </div>
      )}
      {error && (
        <p className="docker-alert" role="alert">
          {error}
        </p>
      )}
      {connected ? (
        <ServiceSettings environment={environment} />
      ) : (
        <p className="env-note">Connect to see and change the settings of the service.</p>
      )}
      <div className="env-actions">
        {asks ? (
          <>
            <span className="env-note">
              This removes the environment from this computer. Its projects and runs stay on the
              host.
            </span>
            <button
              type="button"
              className="btn btn--danger btn--sm"
              onClick={() => void act("remove", () => api.removeEnvironment(environment.id))}
            >
              Remove
            </button>
            <button type="button" className="btn btn--ghost btn--sm" onClick={() => setAsks(false)}>
              Keep
            </button>
          </>
        ) : (
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => setAsks(true)}>
            Remove from this computer…
          </button>
        )}
      </div>
    </section>
  );
}
