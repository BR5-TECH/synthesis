/**
 * The remote indicator of a run region (RXU-FR-INDI, RXU-FR-PHAS,
 * RXU-FR-COST).
 */
import { useCountdownClock } from "../../hooks/useCountdownClock";
import type { GraduationRun } from "../../types";
import {
  formatHourly,
  formatTimeLeft,
  phaseLabel,
  TARGET_LABELS,
} from "../compute/computeText";
import { useComputeMachines } from "../compute/useComputeData";

/** The states in which a turn of the run can execute. */
const TURN_STATES: ReadonlyArray<GraduationRun["state"]> = ["working", "reviewing", "proving"];

export function RemoteIndicator({ run }: { run: GraduationRun }) {
  const remote = run.remote;
  const [machines] = useComputeMachines(Boolean(remote?.machineId));
  const machine = remote ? machines.find((m) => m.id === remote.machineId) : undefined;
  const nowMs = useCountdownClock(
    machine ? [new Date(machine.expiresAtMs).toISOString()] : [],
  );
  if (!remote) return null;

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
        <p className="compute-run__cost" data-testid="graduation-remote-cost">
          VM {formatHourly(machine.hourly, machine.currency)} · ends in{" "}
          {formatTimeLeft(machine.expiresAtMs, nowMs)}
        </p>
      )}
    </section>
  );
}
