/**
 * Where this window works (`../../../specifications/ui/RNU-remote-environments-ui.md`
 * RNU-FR-BADG, RNU-FR-MENU).
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import { useCloudHostOf } from "../../state/cloudHosts";
import { useEnvironment } from "../../state/environments";
import { useModalFocus } from "../../hooks/useModalFocus";
import { CloudHostFacts } from "../cloud/CloudHostCard";
import { useChangedSettings } from "./useChangedSettings";
import { useInFlightRuns } from "./useInFlightRuns";
import { codeOf, sentenceOf, SLOW_TEXT, STATE_TEXT, TRANSPORT_TEXT } from "./environmentText";

interface EnvironmentBadgeProps {
  environment: string;
  /** The path of the project on the host. */
  project: string;
  projectName: string;
  /** Open the settings at the section of the environments. */
  onSettings: () => void;
  /** RNU-FR-IXJM: open the move dialog. */
  onMove: () => void;
  /** Write the pending changes. `false` keeps the project as it is. */
  beforeStop: () => Promise<boolean>;
  /** Close the project here after its work was stopped on the host. */
  onStopped: () => void;
}

export function EnvironmentBadge({
  environment: id,
  project,
  projectName,
  onSettings,
  onMove,
  beforeStop,
  onStopped,
}: EnvironmentBadgeProps) {
  const environment = useEnvironment(id);
  const vm = useCloudHostOf(id);
  const [open, setOpen] = useState(false);
  const [asks, setAsks] = useState(false);
  const [changed, readChanged] = useChangedSettings(id);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onDown = (event: MouseEvent) => {
      if (!ref.current?.contains(event.target as Node)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const name = environment?.name ?? "Remote environment";
  const state = environment?.state ?? "connecting";
  const transport = environment?.transport ?? null;
  const connected = state === "connected";
  // RNU-FR-SLOW.
  const slow = connected && environment?.slow === true;
  const stateText = slow ? SLOW_TEXT : STATE_TEXT[state];
  const choose = (act: () => void) => () => {
    setOpen(false);
    act();
  };

  return (
    <div className="env-badge" ref={ref}>
      <button
        type="button"
        className="env-badge__button"
        data-state={state}
        data-slow={slow || undefined}
        aria-haspopup="menu"
        aria-expanded={open}
        title={`This project is on ${name}`}
        onClick={() => {
          if (!open) readChanged();
          setOpen(!open);
        }}
      >
        <span className="env-badge__dot" aria-hidden="true" />
        <span className="env-badge__name">{name}</span>
        <span className="env-badge__state">
          {connected && !slow && transport ? TRANSPORT_TEXT[transport] : stateText}
        </span>
      </button>
      {open && (
        <div className="env-badge__menu" role="menu" aria-label={name} data-floating-overlay="">
          <dl className="env-badge__facts">
            <dt>Connection</dt>
            <dd>
              {stateText}
              {transport && ` over ${TRANSPORT_TEXT[transport]}`}
            </dd>
            {connected && environment?.address && (
              <>
                <dt>Address</dt>
                <dd>{environment.address}</dd>
              </>
            )}
            {connected && (
              <>
                <dt>Delay</dt>
                <dd>{environment?.delayMs ?? 0} ms</dd>
              </>
            )}
            {environment?.host && (
              <>
                <dt>Host</dt>
                <dd>
                  {environment.host.user}@{environment.host.name}
                </dd>
                <dt>Service</dt>
                <dd>{environment.host.build.slice(0, 8)}</dd>
              </>
            )}
            {vm && <CloudHostFacts host={vm} />}
          </dl>
          <button type="button" role="menuitem" disabled={!connected} onClick={choose(onMove)}>
            Move project…
          </button>
          <button
            type="button"
            role="menuitem"
            onClick={choose(() => void api.retryEnvironment(id).catch(() => {}))}
          >
            Reconnect
          </button>
          <button type="button" role="menuitem" onClick={choose(onSettings)}>
            {changed.length > 0 ? "Environment settings: update a key…" : "Environment settings"}
          </button>
          <button
            type="button"
            role="menuitem"
            disabled={state === "disconnected"}
            onClick={choose(() => void api.disconnectEnvironment(id).catch(() => {}))}
          >
            Disconnect
          </button>
          <button
            type="button"
            role="menuitem"
            disabled={!connected}
            onClick={choose(() => setAsks(true))}
          >
            Stop work and close on the host…
          </button>
        </div>
      )}
      {asks && (
        <StopWork
          environment={id}
          name={name}
          project={project}
          projectName={projectName}
          beforeStop={beforeStop}
          returnFocus={ref.current?.querySelector("button") ?? null}
          onCancel={() => setAsks(false)}
          onStopped={() => {
            setAsks(false);
            onStopped();
          }}
        />
      )}
    </div>
  );
}

interface StopWorkProps {
  environment: string;
  name: string;
  project: string;
  projectName: string;
  beforeStop: () => Promise<boolean>;
  /** The badge. The entry that opened the dialog is gone with its menu. */
  returnFocus: HTMLElement | null;
  onCancel: () => void;
  onStopped: () => void;
}

/** RNU-FR-MENU: the question, with the runs that end. */
function StopWork({
  environment,
  name,
  project,
  projectName,
  beforeStop,
  returnFocus,
  onCancel,
  onStopped,
}: StopWorkProps) {
  const runs = useInFlightRuns();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const ref = useRef<HTMLDivElement>(null);
  useModalFocus(ref, busy ? null : onCancel, { capture: true, returnFocus });

  const stop = async () => {
    setBusy(true);
    setError("");
    try {
      if (!(await beforeStop())) {
        onCancel();
        return;
      }
      await api.stopEnvironmentProject(environment, project);
      onStopped();
    } catch (reason) {
      logWarn(["frontend"], "the work on a host was not stopped", { code: codeOf(reason) });
      setError(sentenceOf(reason));
      setBusy(false);
    }
  };

  return (
    <div className="scrim">
      <div
        ref={ref}
        className="modal"
        role="alertdialog"
        aria-modal="true"
        aria-label={`Stop the work of ${projectName}`}
        tabIndex={-1}
      >
        <div className="modal__head">
          <div className="modal__title">Stop the work of {projectName}?</div>
        </div>
        <div className="modal__body">
          <p className="env-lead">
            {runs === null || runs.length > 0
              ? `This ends the runs, the agent turns, and the terminals of this project on ${name}, and closes the project there.`
              : `No run works now. This ends the terminals of this project on ${name}, and closes the project there.`}
          </p>
          {runs !== null && runs.length > 0 && (
            <ul className="env-left" aria-label="Runs that stop">
              {runs.map((run) => (
                <li key={run.id}>{run.title}</li>
              ))}
            </ul>
          )}
          {error && (
            <p className="env-note env-note--error" role="alert">
              {error}
            </p>
          )}
        </div>
        <div className="modal__actions">
          <button type="button" className="btn btn--default btn--sm" disabled={busy} onClick={onCancel}>
            Keep working
          </button>
          <button
            type="button"
            className="btn btn--danger btn--sm"
            disabled={busy}
            onClick={() => void stop()}
          >
            Stop and close
          </button>
        </div>
      </div>
    </div>
  );
}
