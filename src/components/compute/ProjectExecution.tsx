/**
 * Project settings → **Execution** (RXU-FR-TRGT .. RXU-FR-REFU, RXU-FR-BACP).
 *
 * Where the implementation turns of this project run. The choice is kept on
 * this machine and persists at once, so the section holds no dirty state.
 */
import { useCallback, useEffect, useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import type {
  ExecutionTarget,
  ExecutionTargetKind,
  ExecutionTargetState,
  ImageDelivery,
} from "../../types/compute";
import {
  computeErrorCode,
  computeErrorMessage,
  NO_LOCAL_ISOLATION,
  TARGET_LABELS,
} from "./computeText";
import { ProjectMachineSize } from "./ProjectMachineSize";
import { useComputeChanged } from "./useComputeData";

const TARGETS: ReadonlyArray<[ExecutionTargetKind, string]> = [
  ["local", "Implementation turns run on this computer."],
  ["remote_ssh", "Turns run on a host that you already have."],
  ["remote_vm", "The application creates a VM at a cloud vendor and destroys it when it is not needed."],
];

const DELIVERIES: ReadonlyArray<[ImageDelivery, string, string]> = [
  [
    "auto",
    "Automatic",
    "Build where the project has a Dockerfile, and send the image where it has none.",
  ],
  ["ship", "Ship", "Send the image of this computer to the machine."],
  ["build", "Build", "Build the Dockerfile of the project on the machine."],
];

/** Whether the provider of a remote target creates its machines (CPV-FR-ONEP). */
const PROVISIONS = { remote_ssh: false, remote_vm: true } as const;

export function ProjectExecution() {
  const [state, setState] = useState<ExecutionTargetState | null>(null);
  /** The choice on screen. A remote choice can show before it has a provider. */
  const [draft, setDraft] = useState<ExecutionTarget | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    api
      .loadExecutionTarget()
      .then((loaded) => {
        setState(loaded);
        setDraft(loaded.target);
      })
      .catch((reason) => {
        logWarn(["frontend", "remote"], "execution target could not be read", {
          code: computeErrorCode(reason),
        });
        setError(computeErrorMessage(reason));
      });
  }, []);
  useEffect(() => load(), [load]);
  useComputeChanged(load);

  const save = async (target: ExecutionTarget) => {
    setError(null);
    setDraft(target);
    // A remote target with no provider is not stored yet.
    if (target.kind !== "local" && !target.providerId) return;
    try {
      const next = await api.saveExecutionTarget(target);
      setState(next);
      setDraft(next.target);
      logInfo(["frontend", "remote"], "execution target chosen", { target: target.kind });
    } catch (reason) {
      logWarn(["frontend", "remote"], "execution target refused", {
        code: computeErrorCode(reason),
      });
      setError(computeErrorMessage(reason));
      setDraft(state?.target ?? null);
    }
  };

  if (!state || !draft) {
    return error ? (
      <p className="docker-alert" role="alert">
        {error}
      </p>
    ) : (
      <p className="t-ui-xs">Reading the execution target…</p>
    );
  }

  if (state.devcontainer && state.target.kind === "local") {
    return (
      <p className="t-p">
        This project runs its agents in a dev container, which cannot run on another machine. Its
        implementation turns run on this computer.
      </p>
    );
  }

  const providersFor = (kind: ExecutionTargetKind) =>
    kind === "local" ? [] : state.providers.filter((p) => p.provisions === PROVISIONS[kind]);

  const choose = (kind: ExecutionTargetKind) => {
    if (kind === draft.kind) return;
    const choices = providersFor(kind);
    void save({ ...draft, kind, providerId: choices.length === 1 ? choices[0].id : null });
  };

  const fitting = providersFor(draft.kind);
  const chosen = fitting.find((p) => p.id === draft.providerId);
  // RXU-FR-RYVS: a remote choice with no provider is not stored.
  const stored = state.target;
  const unsaved =
    draft.kind !== "local" &&
    !draft.providerId &&
    (draft.kind !== stored.kind || Boolean(stored.providerId));
  const storedProvider = state.providers.find((p) => p.id === stored.providerId);
  const storedLabel =
    stored.kind === "local" || !storedProvider
      ? TARGET_LABELS[stored.kind]
      : `${TARGET_LABELS[stored.kind]} (${storedProvider.label})`;

  return (
    <div className="compute">
      <fieldset className="agent-env">
        <legend className="agent-env__legend">Execution target</legend>
        <div className="agent-env__choices" role="radiogroup" aria-label="Execution target">
          {TARGETS.map(([kind, note]) => (
            <label className="agent-env__choice" key={kind} data-selected={draft.kind === kind}>
              <input
                type="radio"
                name="execution-target"
                value={kind}
                checked={draft.kind === kind}
                onChange={() => choose(kind)}
              />
              <span className="agent-env__choice-text">
                <span className="agent-env__choice-label">{TARGET_LABELS[kind]}</span>
                <span className="agent-env__choice-note">{note}</span>
              </span>
            </label>
          ))}
        </div>
        {/* Always mounted, so that a screen reader hears the sentence appear. */}
        <div role="status">
          {unsaved && (
            <p className="docker-alert">
              This choice is not saved, because it needs a provider. Runs of this project still use:{" "}
              {storedLabel}.
            </p>
          )}
        </div>
        <p className="docker-state agent-env__local">
          This choice is kept on this machine and is not committed with the project.
        </p>
      </fieldset>
      {error && (
        <p className="docker-alert" role="alert">
          {error}
        </p>
      )}
      {draft.kind !== "local" && (
        <>
          <div className="compute-leaves" role="note">
            <p className="compute-leaves__title">What leaves this computer</p>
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
          <p className="t-ui-xs">{NO_LOCAL_ISOLATION}</p>
          {state.codexLoginFolder && (
            <p className="docker-alert" role="alert">
              Codex in login folder mode cannot run remotely. Change it to an access token in
              Global settings, in the Agentic AI section.
            </p>
          )}
          {fitting.length === 0 ? (
            <p className="t-ui-xs">
              No provider of this kind exists. Add one in Global settings, in the Compute section.
            </p>
          ) : (
            <div className="docker-field">
              <label className="t-label" htmlFor="execution-provider">
                Provider
              </label>
              <select
                id="execution-provider"
                className="input"
                value={draft.providerId ?? ""}
                onChange={(e) => void save({ ...draft, providerId: e.target.value || null })}
              >
                <option value="">Choose a provider</option>
                {fitting.map((provider) => (
                  <option key={provider.id} value={provider.id}>
                    {provider.label}
                  </option>
                ))}
              </select>
            </div>
          )}
          {chosen?.provisions && <ProjectMachineSize key={chosen.id} provider={chosen} />}
          <fieldset className="agent-env">
            <legend className="agent-env__legend">Vendor image</legend>
            <div className="agent-env__choices" role="radiogroup" aria-label="Vendor image">
              {DELIVERIES.map(([way, label, note]) => (
                <label className="agent-env__choice" key={way} data-selected={draft.imageDelivery === way}>
                  <input
                    type="radio"
                    name="image-delivery"
                    value={way}
                    checked={draft.imageDelivery === way}
                    onChange={() => void save({ ...draft, imageDelivery: way })}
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
