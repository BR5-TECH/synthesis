/**
 * What a window of a remote environment shows over its project
 * (`../../../specifications/ui/RNU-remote-environments-ui.md`): the line of a
 * lost connection (RNU-FR-LOST), a project that another computer took over
 * (RNU-FR-TAKN), and what ended while the author was away (RNU-FR-AWAY).
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { onProjectTaken } from "../../environmentEvents";
import { useModalFocus } from "../../hooks/useModalFocus";
import { logInfo, logWarn } from "../../logging";
import { useCloudHostOf } from "../../state/cloudHosts";
import { useEnvironment } from "../../state/environments";
import { resyncNow, useReturnEpoch } from "../../state/resync";
import type { EndedRun } from "../../types";
import { VmLine, vmTrouble } from "../cloud/VmLine";
import { ApprovalNotice } from "./ApprovalNotice";
import { codeOf, endedText, lostText, sentenceOf } from "./environmentText";
import { LockedSecrets } from "./LockedSecrets";

/** The time of now, once a second while `ticks`. */
function useClock(ticks: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!ticks) return;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [ticks]);
  return now;
}

/** RNU-FR-LOST, and the locked secrets of RNU-FR-LOCK. */
export function ConnectionLine({ environment: id }: { environment: string }) {
  const environment = useEnvironment(id);
  const vm = useCloudHostOf(id);
  const lost = environment !== null && environment.state !== "connected";
  const now = useClock(lost && environment.nextTryMs !== null);

  // RNC-FR-RETR: the web view knows when the network comes back.
  useEffect(() => {
    const again = () => void api.retryEnvironment(null).catch(() => {});
    window.addEventListener("online", again);
    return () => window.removeEventListener("online", again);
  }, []);

  if (!environment) return null;
  if (!lost) {
    if (environment.host?.locked !== true) return null;
    return (
      <div className="env-line env-line--locked">
        <LockedSecrets environment={id} name={environment.name} />
      </div>
    );
  }
  const trouble = vm && vmTrouble(environment, vm);
  if (vm && trouble) return <VmLine environment={environment} host={vm} trouble={trouble} nowMs={now} />;
  const waits = environment.failure?.code === "service_update_waits";
  return (
    <div className="env-line" role="status" data-state={environment.state}>
      <span className="env-line__text">{lostText(environment, now)}</span>
      {environment.approval && (
        <ApprovalNotice name={environment.name} address={environment.approval} />
      )}
      {waits && (
        <button
          type="button"
          className="btn btn--default btn--sm"
          onClick={() => void api.updateEnvironmentService(id).catch(() => {})}
        >
          Update now
        </button>
      )}
      {environment.failure?.fingerprint ? (
        <button
          type="button"
          className="btn btn--default btn--sm"
          onClick={() =>
            void api
              .connectEnvironment({
                environment: id,
                confirmedKey: environment.failure?.fingerprint,
                confirmedHost: environment.failure?.keyHost?.id,
              })
              .catch(() => {})
          }
        >
          Trust the new key
        </button>
      ) : (
        <button
          type="button"
          className="btn btn--default btn--sm"
          onClick={() => void api.retryEnvironment(id).catch(() => {})}
        >
          {environment.state === "disconnected" ? "Connect" : "Try now"}
        </button>
      )}
    </div>
  );
}

interface TakenOverProps {
  projectName: string;
  by: string;
  error: string;
  onTakeBack: () => void;
  onClose: () => void;
}

function TakenOver({ projectName, by, error, onTakeBack, onClose }: TakenOverProps) {
  const ref = useRef<HTMLDivElement>(null);
  useModalFocus(ref, null, { capture: true });
  return (
    <div className="scrim">
      <div
        ref={ref}
        className="modal"
        role="alertdialog"
        aria-modal="true"
        aria-label={`${projectName} is open on another computer`}
        tabIndex={-1}
      >
        <div className="modal__head">
          <div className="modal__title">{projectName} is open on another computer</div>
        </div>
        <div className="modal__body">
          <p className="env-lead">
            {by || "Another computer"} shows this project now. Its runs go on. One computer at a
            time shows a project.
          </p>
          {error && (
            <p className="env-note env-note--error" role="alert">
              {error}
            </p>
          )}
        </div>
        <div className="modal__actions">
          <button type="button" className="btn btn--default btn--sm" onClick={onClose}>
            Close the project here
          </button>
          <button type="button" className="btn btn--primary btn--sm" onClick={onTakeBack}>
            Take it back
          </button>
        </div>
      </div>
    </div>
  );
}

interface WhileAwayProps {
  runs: readonly EndedRun[];
  onOpenRun: (runId: string) => void;
  onClose: () => void;
}

/** RNU-FR-AWAY. */
export function WhileAway({ runs, onOpenRun, onClose }: WhileAwayProps) {
  const ref = useRef<HTMLDivElement>(null);
  useModalFocus(ref, onClose, { capture: true });
  return (
    <div className="scrim">
      <div
        ref={ref}
        className="modal env-away"
        role="dialog"
        aria-modal="true"
        aria-label="While you were away"
        tabIndex={-1}
      >
        <div className="modal__head">
          <div className="modal__title">While you were away</div>
        </div>
        <div className="modal__body env-dialog__scroll">
          <ul className="env-list">
            {runs.map((run) => (
              <li key={run.runId}>
                <button type="button" className="env-away__run" onClick={() => onOpenRun(run.runId)}>
                  <span className="env-list__name">{run.title}</span>
                  <span className="env-list__state" data-run-state={run.state}>
                    {endedText(run.state)}
                    {`, ${new Date(run.atMs).toLocaleString([], {
                      dateStyle: "medium",
                      timeStyle: "short",
                    })}`}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </div>
        <div className="modal__actions">
          <button type="button" className="btn btn--primary btn--sm" onClick={onClose}>
            Close
          </button>
        </div>
      </div>
    </div>
  );
}

interface EnvironmentLayerProps {
  environment: string;
  /** The path of the project on the host. */
  project: string;
  /** The address of the project on this laptop. */
  projectId: string;
  projectName: string;
  onOpenRun: (runId: string) => void;
  /** The project of this window is another laptop's; close it here. */
  onClose: () => void;
}

export function EnvironmentLayer({
  environment,
  project,
  projectId,
  projectName,
  onOpenRun,
  onClose,
}: EnvironmentLayerProps) {
  const known = useEnvironment(environment);
  const returned = useReturnEpoch();
  const [takenBy, setTakenBy] = useState<string | null>(null);
  const [takeError, setTakeError] = useState("");
  const [ended, setEnded] = useState<readonly EndedRun[]>([]);
  const locked = known?.state === "connected" && known.host?.locked === true;

  useEffect(() => {
    let stop: (() => void) | undefined;
    let gone = false;
    void onProjectTaken((by) => {
      logInfo(["frontend"], "another computer shows the project now", {});
      setTakeError("");
      setTakenBy(by);
    })
      .then((fn) => {
        if (gone) fn();
        else stop = fn;
      })
      .catch(() => {});
    return () => {
      gone = true;
      stop?.();
    };
  }, []);

  useEffect(() => {
    if (locked) return;
    void api
      .listEndedWhileAway(environment, project)
      .then((runs) => {
        // The answer marks the runs as seen, so it is never dropped, and a second
        // one adds to the first. A run shows its last state.
        if (!Array.isArray(runs) || runs.length === 0) return;
        const again = (run: EndedRun) => runs.some((one) => one.runId === run.runId);
        setEnded((prev) => [...prev.filter((run) => !again(run)), ...runs]);
      })
      .catch((reason: unknown) =>
        logWarn(["frontend"], "the runs that ended could not be read", { code: codeOf(reason) }),
      );
  }, [environment, project, returned, locked]);

  const takeBack = async () => {
    try {
      await api.openProjectAtPath(projectId);
      setTakenBy(null);
      // The window heard nothing while the other computer had the project.
      resyncNow();
    } catch (reason) {
      setTakeError(sentenceOf(reason));
    }
  };

  if (takenBy !== null) {
    return (
      <TakenOver
        projectName={projectName}
        by={takenBy}
        error={takeError}
        onTakeBack={() => void takeBack()}
        onClose={onClose}
      />
    );
  }
  if (ended.length === 0) return null;
  return (
    <WhileAway
      runs={ended}
      onClose={() => setEnded([])}
      onOpenRun={(runId) => {
        setEnded([]);
        onOpenRun(runId);
      }}
    />
  );
}
