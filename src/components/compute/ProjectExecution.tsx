/**
 * Project settings → **Execution** (RXU-FR-TRGT .. RXU-FR-SLEP, RXU-FR-BACP).
 *
 * The pool of executors of this project. It is kept on this machine and each
 * change persists at once, so the section holds no dirty state.
 */
import { useCallback, useEffect, useId, useRef, useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { formatSectionAddress } from "../../settingsWindow";
import { useWindowHost } from "../../state/windowHost";
import type {
  ExecutorPool,
  ExecutorPoolState,
  ExecutorView,
  ImageDelivery,
  PoolMember,
} from "../../types/compute";
import { computeErrorCode, computeErrorMessage, NO_LOCAL_ISOLATION } from "./computeText";
import { ExecutorRow, type Direction } from "./ExecutorRow";
import { ProjectMachineSize } from "./ProjectMachineSize";
import { useComputeChanged } from "./useComputeData";

const DELIVERIES: ReadonlyArray<[ImageDelivery, string, string]> = [
  [
    "auto",
    "Automatic",
    "Build where the project has a Dockerfile, and send the image where it has none.",
  ],
  ["ship", "Ship", "Send the image that the project has here to the machine."],
  ["build", "Build", "Build the Dockerfile of the project on the machine."],
];

function openCompute(): void {
  void api.openSettingsWindow(formatSectionAddress("global", "compute")).catch((reason) => {
    logWarn(["frontend"], "compute settings could not be opened", { error: String(reason) });
  });
}

export function ProjectExecution() {
  const [state, setState] = useState<ExecutorPoolState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [adding, setAdding] = useState("");
  const host = useWindowHost();
  const [said, setSaid] = useState("");
  const addId = useId();
  /** The buttons that move an executor, so that the focus follows it. */
  const movers = useRef(new Map<string, HTMLButtonElement>());
  const refocus = useRef<string | null>(null);
  /** The number of the last save, so that an earlier read does not undo it. */
  const saves = useRef(0);
  /** The pool with each change that is not stored yet, and the end of its saves. */
  const latest = useRef<ExecutorPool | null>(null);
  const stored = useRef<Promise<void>>(Promise.resolve());

  const load = useCallback(() => {
    const before = saves.current;
    api
      .loadExecutorPool()
      .then((loaded) => {
        if (saves.current !== before) return;
        latest.current = loaded.pool;
        setState(loaded);
      })
      .catch((reason) => {
        logWarn(["frontend", "remote"], "executor pool could not be read", {
          code: computeErrorCode(reason),
        });
        setError(computeErrorMessage(reason));
      });
  }, []);
  useEffect(() => load(), [load]);
  useComputeChanged(load);

  useEffect(() => {
    const key = refocus.current;
    refocus.current = null;
    if (key) movers.current.get(key)?.focus();
  }, [state]);

  /**
   * Change the pool. Each change starts from the one before it, also where that
   * one is not stored yet, and the saves go out one at a time.
   */
  const save = (change: (pool: ExecutorPool) => ExecutorPool, sentence: string) => {
    if (!latest.current) return;
    const pool = change(latest.current);
    latest.current = pool;
    setError(null);
    saves.current += 1;
    const own = saves.current;
    stored.current = stored.current.then(async () => {
      try {
        const next = await api.saveExecutorPool(pool);
        if (saves.current !== own) return;
        latest.current = next.pool;
        setState(next);
        setSaid(sentence);
        logInfo(["frontend", "remote"], "executor pool changed", {
          executors: pool.executors.length,
        });
      } catch (reason) {
        logWarn(["frontend", "remote"], "executor pool refused", {
          code: computeErrorCode(reason),
        });
        setError(computeErrorMessage(reason));
        // The changes after a refused one hold it too, so the stored pool counts.
        if (saves.current === own) load();
      }
    });
  };

  if (!state) {
    return error ? (
      <p className="docker-alert" role="alert">
        {error}
      </p>
    ) : (
      <p className="t-ui-xs">Reading the executors…</p>
    );
  }

  const { pool, executors, available, vmProviders, devcontainer, codexLoginFolder } = state;
  const members = pool.executors;
  const away = members.some((member) => member.providerId);
  const key = (id: string | null | undefined, direction: Direction) => `${id ?? ""}:${direction}`;

  const idOf = (member: PoolMember) => member.providerId ?? null;
  const change = (apply: (members: PoolMember[]) => PoolMember[], sentence: string) =>
    save((current) => ({ ...current, executors: apply(current.executors) }), sentence);

  const move = (executor: ExecutorView, at: number, direction: Direction) => {
    const step = direction === "up" ? -1 : 1;
    refocus.current = key(executor.providerId, direction);
    change(
      (current) => {
        const from = current.findIndex((member) => idOf(member) === executor.providerId);
        const to = from + step;
        if (from < 0 || to < 0 || to >= current.length) return current;
        const next = [...current];
        [next[from], next[to]] = [next[to], next[from]];
        return next;
      },
      `${executor.label} is number ${at + step + 1} of ${members.length}.`,
    );
  };

  const add = () => {
    const provider = available.find((entry) => entry.id === adding) ?? available[0];
    if (!provider) return;
    setAdding("");
    change(
      (current) =>
        current.some((member) => idOf(member) === provider.id)
          ? current
          : [...current, { providerId: provider.id }],
      `${provider.label} is added.`,
    );
  };

  return (
    <div className="compute">
      <section className="executors" aria-labelledby={`${addId}-title`}>
        <h4 className="compute-heading" id={`${addId}-title`}>
          Executors
        </h4>
        <p className="t-ui-xs">
          A run goes to the first executor in this list that has room. The runs of one stream stay on
          one executor.
        </p>
        <ol className="executors__list">
          {executors.map((executor, at) => (
            <ExecutorRow
              key={executor.providerId ?? "this_machine"}
              executor={executor}
              at={at}
              count={executors.length}
              onMove={(direction) => move(executor, at, direction)}
              onRemove={() =>
                change(
                  (current) => current.filter((member) => idOf(member) !== executor.providerId),
                  `${executor.label} is removed. A run that it has stays there.`,
                )
              }
              onLimit={(maxRuns) =>
                change(
                  (current) =>
                    current.map((m) => (idOf(m) === executor.providerId ? { ...m, maxRuns } : m)),
                  "The number of runs is saved.",
                )
              }
              moveRef={(direction) => (node) => {
                const name = key(executor.providerId, direction);
                if (node) movers.current.set(name, node);
                else movers.current.delete(name);
              }}
            />
          ))}
        </ol>
        {/* Always mounted, so that a screen reader hears each change. */}
        <p className="t-ui-xs" role="status">
          {said}
        </p>
        {error && (
          <p className="docker-alert" role="alert">
            {error}
          </p>
        )}
        {devcontainer && !away ? (
          <p className="t-ui-xs">
            This project runs its agents in a dev container, which cannot run on another machine. So
            its runs stay {host ? `on ${host}` : "on this machine"}.
          </p>
        ) : available.length > 0 ? (
          <div className="executors__add">
            <label className="t-label" htmlFor={addId}>
              Add an executor
            </label>
            <select
              id={addId}
              className="input"
              value={adding || available[0].id}
              onChange={(e) => setAdding(e.target.value)}
            >
              {available.map((provider) => (
                <option key={provider.id} value={provider.id}>
                  {provider.label} ({provider.provisions ? "virtual machines" : "SSH host"})
                </option>
              ))}
            </select>
            <button type="button" className="btn btn--default" onClick={add}>
              Add
            </button>
          </div>
        ) : (
          <div className="executors__add">
            <p className="t-ui-xs">
              Add an SSH host or a provider of virtual machines in Global settings to use it here.
            </p>
            <button type="button" className="btn btn--default btn--sm" onClick={openCompute}>
              Open Compute settings
            </button>
          </div>
        )}
        <p className="docker-state agent-env__local">
          This list is kept {host ? `on ${host}` : "on this machine"} and is not committed with the
          project.
        </p>
      </section>
      {codexLoginFolder && (
        <p className={away ? "docker-alert" : "t-ui-xs"} role={away ? "alert" : undefined}>
          Codex in login folder mode cannot run on another machine. Change it to an access token in
          Global settings, in the Agentic AI section.
        </p>
      )}
      {away && (
        <>
          <div className="compute-leaves" role="note">
            <p className="compute-leaves__title">What leaves {host ?? "this computer"}</p>
            <ul>
              <li>Your source code goes to the machine through the git remote of the project.</li>
              <li>The prompts of each turn go to the machine.</li>
              <li>
                The credential of the agent goes to the machine for the turn only, over SSH. It is
                not written to its disk.
              </li>
              <li>The GitHub token of the project goes to the machine for the clone and the push only.</li>
            </ul>
          </div>
          <p className="t-ui-xs">
            {host
              ? `When you close this computer or the application, the runs continue. ${host} directs them.`
              : "When this computer sleeps or the application is closed, a turn on another machine finishes there. The next step of the run waits until the application runs again."}
          </p>
          <p className="t-ui-xs">{NO_LOCAL_ISOLATION}</p>
          {vmProviders.map((provider) => (
            <ProjectMachineSize key={provider.id} provider={provider} />
          ))}
          <fieldset className="agent-env">
            <legend className="agent-env__legend">Vendor image on other machines</legend>
            <div className="agent-env__choices" role="radiogroup" aria-label="Vendor image">
              {DELIVERIES.map(([way, label, note]) => (
                <label
                  className="agent-env__choice"
                  key={way}
                  data-selected={pool.imageDelivery === way}
                >
                  <input
                    type="radio"
                    name="image-delivery"
                    value={way}
                    checked={pool.imageDelivery === way}
                    onChange={() =>
                      save((current) => ({ ...current, imageDelivery: way }), "The image way is saved.")
                    }
                  />
                  <span className="agent-env__choice-text">
                    <span className="agent-env__choice-label">{label}</span>
                    <span className="agent-env__choice-note">{note}</span>
                  </span>
                </label>
              ))}
            </div>
          </fieldset>
        </>
      )}
    </div>
  );
}
