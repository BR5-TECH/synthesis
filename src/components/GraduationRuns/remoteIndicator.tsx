/**
 * The remote indicator of a run region (RXU-FR-INDI, RXU-FR-PHAS,
 * RXU-FR-COST, RXU-FR-WXGU).
 */
import { useState } from "react";

import * as api from "../../api";
import { useCountdownClock } from "../../hooks/useCountdownClock";
import { logWarn } from "../../logging";
import type { GraduationRun } from "../../types";
import {
  computeErrorCode,
  computeErrorMessage,
  costSoFar,
  endFailureText,
  endText,
  formatHourly,
  LOSES,
  machineStateLabel,
  phaseLabel,
  TARGET_LABELS,
} from "../compute/computeText";
import { DestroyMachineButton } from "../compute/DestroyMachineButton";
import { useComputeMachines } from "../compute/useComputeData";

/** The states in which a turn of the run can execute. */
const TURN_STATES: ReadonlyArray<GraduationRun["state"]> = ["working", "reviewing", "proving"];

export function RemoteIndicator({ run }: { run: GraduationRun }) {
  const remote = run.remote;
  const [machines, reload] = useComputeMachines(Boolean(remote?.machineId));
  const [error, setError] = useState<string | null>(null);
  const machine = remote ? machines.find((m) => m.id === remote.machineId) : undefined;
  const nowMs = useCountdownClock(
    machine ? [new Date(machine.expiresAtMs).toISOString()] : [],
  );
  if (!remote) return null;

  const destroy = async (id: string) => {
    setError(null);
    try {
      await api.destroyComputeMachine(id);
    } catch (reason) {
      logWarn(["frontend", "remote"], "compute machine of a run not destroyed", {
        code: computeErrorCode(reason),
      });
      setError(computeErrorMessage(reason));
    }
    reload();
  };

  const active = TURN_STATES.includes(run.state);
  const phase = active ? remote.phase : "idle";
  return (
    <section className="compute-run" aria-label="Remote execution">
      <p className="compute-run__head">
        <span className="compute-run__badge">Remote run</span>
        <span>
          {TARGET_LABELS[remote.target]} · {remote.providerLabel}
        </span>
        <span className="compute-run__phase" role="status" data-testid="graduation-remote-phase">
          {phaseLabel(phase)}
        </span>
      </p>
      <p className="compute-run__note">
        {active
          ? "Source code and prompts go to a machine that is not this computer."
          : "This run uses a machine that is not this computer."}
      </p>
      {/* RXU-FR-PHAS: after a turn, the sentence of what stays on the machine. */}
      {(active || remote.phase === "idle") && remote.detail && (
        <p className="compute-run__note">{remote.detail}</p>
      )}
      {machine && (
        <div className="compute-run__machine">
          <p className="compute-run__cost" data-testid="graduation-remote-cost">
            VM{machine.serverType && ` ${machine.serverType}`}:{" "}
            {machineStateLabel(machine.state, machine.billing)}.{" "}
            {formatHourly(machine.hourly, machine.currency)}, {costSoFar(machine, nowMs)} so far,{" "}
            {endText(machine, nowMs)}.
          </p>
          <DestroyMachineButton
            name={machine.id}
            loss={LOSES[machine.loses]}
            label="Destroy VM"
            onDestroy={() => destroy(machine.id)}
          />
        </div>
      )}
      {(error || machine?.endFailure) && (
        <p className="compute-machine__failure" role="alert">
          {error ?? endFailureText(machine?.endFailure ?? "")}
        </p>
      )}
    </section>
  );
}
