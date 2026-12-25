/**
 * **Move projects back…** and **Delete VM…** of a cloud host
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-JOLB,
 * RNU-FR-EVGR).
 */
import { useEffect, useId, useRef, useState, type ReactNode } from "react";

import * as api from "../../api";
import { useKeepsFocus } from "../../hooks/useKeepsFocus";
import { useModalFocus } from "../../hooks/useModalFocus";
import { logInfo, logWarn } from "../../logging";
import { refreshCloudHosts } from "../../state/cloudHosts";
import type { CloudHost, CloudHostWork } from "../../types";
import { computeErrorCode, computeErrorMessage } from "../compute/computeText";
import { lostText } from "./cloudHostText";
import { useMoveBack, type BackRow } from "./useMoveBack";

interface DialogProps {
  title: string;
  /** `null` while the dialog cannot close. */
  onClose: (() => void) | null;
  actions: ReactNode;
  children: ReactNode;
}

function Dialog({ title, onClose, actions, children }: DialogProps) {
  const ref = useRef<HTMLDivElement>(null);
  const id = useId();
  useModalFocus(ref, onClose, { capture: true });
  useKeepsFocus(ref);
  return (
    <div className="scrim env-dialog__scrim">
      <div
        ref={ref}
        className="modal env-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={id}
        tabIndex={-1}
      >
        <div className="modal__head">
          <div className="modal__title" id={id}>
            {title}
          </div>
        </div>
        <div className="modal__body env-dialog__scroll move-body">{children}</div>
        <div className="modal__actions">{actions}</div>
      </div>
    </div>
  );
}

const ROW_TEXT: Record<BackRow["state"], string> = {
  waits: "",
  moves: "Moves",
  done: "Is on this computer",
  failed: "Did not move",
};

function BackRows({ rows }: { rows: readonly BackRow[] }) {
  return (
    <ul className="env-list">
      {rows.map((row) => (
        <li key={row.id}>
          <span className="env-list__what">
            <span className="env-list__name">{row.name}</span>
            <span
              className={row.state === "failed" ? "env-note env-note--error" : "env-note"}
              role="status"
            >
              {[ROW_TEXT[row.state] || row.path, row.text].filter(Boolean).join(": ")}
            </span>
          </span>
          {row.here && (
            <button
              type="button"
              className="btn btn--default btn--sm"
              aria-label={`Open ${row.name}`}
              onClick={() => void api.openProjectWindow(row.here as string).catch(() => {})}
            >
              Open
            </button>
          )}
        </li>
      ))}
    </ul>
  );
}

interface MoveBackProps {
  host: CloudHost;
  environment: string;
  onClose: () => void;
}

export function MoveBack({ host, environment, onClose }: MoveBackProps) {
  const { rows, busy, start, cancel } = useMoveBack(environment);
  const isDone = rows !== null && rows.every((row) => row.state === "done");
  const isEmpty = rows?.length === 0;
  return (
    <Dialog
      title={`Move the projects of ${host.name} back`}
      onClose={busy ? null : onClose}
      actions={
        <>
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            onClick={busy ? cancel : onClose}
          >
            {busy ? "Cancel" : isDone ? "Close" : "Cancel"}
          </button>
          {!isDone && (
            <button
              type="button"
              className="btn btn--primary btn--sm"
              disabled={!rows}
              aria-disabled={busy}
              onClick={() => void start()}
            >
              {rows?.some((row) => row.state === "failed") && !busy
                ? "Try again"
                : "Move to this computer"}
            </button>
          )}
        </>
      }
    >
      <p className="env-lead">
        Each project comes to this computer with its branches, drafts, discussions, and run history.
        The copies on {host.name} stay until you delete the VM.
      </p>
      {rows === null && (
        <p className="env-note" role="status">
          Reading the projects…
        </p>
      )}
      {isEmpty && <p className="env-note">This computer knows no project on {host.name}.</p>}
      {rows && !isEmpty && <BackRows rows={rows} />}
    </Dialog>
  );
}

interface DeleteVmProps {
  host: CloudHost;
  /** The name of the provider. */
  provider: string;
  onClose: () => void;
}

const NO_PROJECTS: CloudHostWork["projects"] = [];
const NOT_KNOWN: CloudHostWork = { known: false, projects: [], working: [] };

export function DeleteVm({ host, provider, onClose }: DeleteVmProps) {
  const { environment } = host;
  const [work, setWork] = useState<CloudHostWork | null>(null);
  const back = useMoveBack(environment ?? "", work?.projects ?? NO_PROJECTS);
  const [moves, setMoves] = useState(false);
  const [busy, setBusy] = useState(false);
  const [isDeleting, setDeleting] = useState(false);
  const [error, setError] = useState("");

  const readWork = () =>
    api.checkCloudHostWork(host.id).catch((reason) => {
      logWarn(["frontend", "remote"], "the work on a cloud host was not read", {
        code: computeErrorCode(reason),
      });
      return NOT_KNOWN;
    });

  useEffect(() => {
    let live = true;
    // A VM with no record can be of another computer, and nobody here knows its work.
    const isEmpty = !environment && !host.unrecorded;
    if (!environment) {
      setWork({ ...NOT_KNOWN, known: isEmpty });
      return;
    }
    void readWork().then((found) => live && setWork(found));
    return () => {
      live = false;
    };
  }, [environment, host.id, host.unrecorded]); // eslint-disable-line react-hooks/exhaustive-deps

  const remove = async () => {
    setBusy(true);
    setDeleting(true);
    setError("");
    try {
      await api.deleteCloudHost(host.id);
      logInfo(["frontend", "remote"], "a cloud host was deleted", {});
      void refreshCloudHosts();
      onClose();
    } catch (reason) {
      logWarn(["frontend", "remote"], "a cloud host was not deleted", {
        code: computeErrorCode(reason),
      });
      setError(computeErrorMessage(reason));
      setBusy(false);
      setDeleting(false);
    }
  };
  const moveThenDelete = async () => {
    setMoves(true);
    setError("");
    // One project that did not move keeps the VM, and so does one that possibly is
    // not in the list.
    const isWhole = await back.start();
    // A move leaves some things there, and the author can work there during it. The
    // next try takes only what is left.
    setBusy(true);
    const now = await readWork();
    setWork(now);
    setBusy(false);
    if (!isWhole) return;
    if (!now.known)
      setError(
        `Each project that this computer knows is here now. ${host.name} can have more, so it is not deleted.`,
      );
    else if (now.projects.length > 0 || now.working.length > 0)
      setError(`${host.name} still has work that did not move, so it is not deleted.`);
    else await remove();
  };

  const lost = work?.projects ?? [];
  const hasWork = work !== null && (!work.known || lost.length > 0);
  const isRunning = busy || back.busy;
  const canMove = hasWork && (back.rows?.length ?? 0) > 0;
  return (
    <Dialog
      title={`Delete ${host.name}?`}
      onClose={isRunning ? null : onClose}
      actions={
        <>
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            disabled={busy}
            onClick={back.busy ? back.cancel : onClose}
          >
            Cancel
          </button>
          <button
            type="button"
            className="btn btn--danger btn--sm"
            disabled={work === null}
            aria-disabled={isRunning}
            onClick={() => !isRunning && void remove()}
          >
            {isDeleting ? "Deleting…" : hasWork ? "Delete VM and work" : "Delete VM"}
          </button>
          {canMove && (
            <button
              type="button"
              className="btn btn--primary btn--sm"
              aria-disabled={isRunning}
              onClick={() => !isRunning && void moveThenDelete()}
            >
              Move back, then delete
            </button>
          )}
        </>
      }
    >
      <p className="env-lead">
        This deletes the VM and its disk at {provider}, and ends the cost. Work that is only there is
        lost.
      </p>
      {work === null && (
        <p className="env-note" role="status">
          Looking for work that is only on {host.name}…
        </p>
      )}
      {work && !work.known && (
        <p className="env-note env-note--error" role="alert">
          {host.state === "stopped"
            ? `${host.name} is stopped, so it is not known if work is only there. Start it to see.`
            : `Synthesis could not read all work on ${host.name}, so more can be only there.`}
        </p>
      )}
      {lost.length > 0 && (
        <div className="move-block" data-tone="danger">
          <p className="move-block__head">
            {lost.length === 1
              ? "1 project has work that is only on this VM"
              : `${lost.length} projects have work that is only on this VM`}
          </p>
          <ul>
            {lost.map((one) => (
              <li key={one.path}>
                <span className="move-block__what">
                  <span className="move-block__title">{one.name}</span>
                  <span className="env-note">{lostText(one)}</span>
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
      {work && work.working.length > 0 && (
        <p className="env-note">
          A run or an agent works now in {work.working.join(", ")}. The delete ends it.
        </p>
      )}
      {moves && back.rows && <BackRows rows={back.rows} />}
      {error && (
        <p className="env-note env-note--error" role="alert">
          {error}
        </p>
      )}
    </Dialog>
  );
}
