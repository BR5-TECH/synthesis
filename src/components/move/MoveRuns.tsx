/**
 * A move that runs (`../../../specifications/ui/MPU-move-project-ui.md`
 * MPU-FR-QAXE, MPU-FR-YLXG).
 */
import { useEffect, useState } from "react";

import * as api from "../../api";
import { useEnvironments } from "../../state/environments";
import type { ProjectMove } from "../../types";
import { secondsUntil } from "../environments/environmentText";
import { MoveSteps, shareOf, stepsOf, vmShare, vmSteps, type NewVmStep } from "./MoveParts";
import { sizeText } from "./moveText";

interface MoveRunsProps {
  /** `null` while a new VM is made. */
  move: ProjectMove | null;
  /** The VM that this move makes. */
  vm: NewVmStep | null;
  /** The price of that VM. */
  price?: string;
  /** What the author calls the destination, or `null` for a VM with no project. */
  place: string | null;
  /** The environment that has the project now. */
  from: string | null;
  cancelling: boolean;
  onCancel: () => void;
}

export function MoveRuns({ move, vm, price, place, from, cancelling, onCancel }: MoveRunsProps) {
  const now: ProjectMove = move ?? { project: "", to: "", step: "connect", waits: false };
  return (
    <>
      <div className="modal__body env-dialog__scroll move-body">
        <MoveSteps
          steps={vm ? vmSteps(vm, move, place) : stepsOf(now, place ?? "the host")}
          share={vm ? vmShare(vm, move, place === null) : shareOf(now)}
        >
          {move?.waits ? (
            <LostLink move={move} from={from} />
          ) : (
            <p className="env-note">
              {vm
                ? `The VM costs ${price ?? "money"} from now. If you cancel, Synthesis deletes it.`
                : "The project does not change here. If the connection breaks, the copy continues where it stopped."}
            </p>
          )}
        </MoveSteps>
      </div>
      <div className="modal__actions">
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          aria-disabled={cancelling}
          onClick={() => !cancelling && onCancel()}
        >
          {cancelling ? "Cancelling…" : vm ? "Cancel and delete the VM" : "Cancel"}
        </button>
      </div>
    </>
  );
}

/** MPU-FR-YLXG. */
function LostLink({ move, from }: { move: ProjectMove; from: string | null }) {
  const environments = useEnvironments();
  const [nowMs, setNowMs] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNowMs(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  const sides = environments.filter((one) => one.id === from || one.id === move.to);
  const away = sides.find((one) => one.state !== "connected") ?? sides[0];
  const next = away?.nextTryMs;
  return (
    <div className="move-lost">
      <span role="status">
        No connection to {away?.name ?? "the host"}.
        {move.done ? ` The copy continues at ${sizeText(move.done)}.` : ""}
      </span>
      <span>{next ? `Next try in ${secondsUntil(next, nowMs)} s.` : "Trying now."}</span>
      {away && (
        <button
          type="button"
          className="btn btn--default btn--sm"
          onClick={() => void api.retryEnvironment(away.id).catch(() => {})}
        >
          Try now
        </button>
      )}
    </div>
  );
}
