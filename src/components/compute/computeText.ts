/**
 * The sentences and formats of the compute surfaces
 * (`../../../specifications/ui/RXU-remote-execution-ui.md`).
 */

import type {
  ComputeMachine,
  DestroyWhen,
  ExecutorKind,
  ExecutorState,
  MachineState,
} from "../../types/compute";

/** The message of a refused command. The backend answers `code: sentence`. */
export function computeErrorMessage(error: unknown): string {
  const raw = String(error instanceof Error ? error.message : (error ?? ""));
  const sentence = raw.replace(/^[a-z_]+:\s*/, "");
  return sentence || "That could not be done. Nothing was changed.";
}

/** The code of a refusal alone, for the log. */
export function computeErrorCode(error: unknown): string {
  const raw = String(error instanceof Error ? error.message : (error ?? ""));
  return /^([a-z_]+):/.exec(raw)?.[1] ?? "unknown";
}

/** An hourly price with its currency. */
export function formatHourly(hourly: number, currency: string): string {
  const digits = hourly < 0.1 ? 4 : 2;
  return `${currency} ${hourly.toFixed(digits)}/h`;
}

/** The time until `atMs`, in hours and minutes. */
export function formatTimeLeft(atMs: number, nowMs: number): string {
  const minutes = Math.max(0, Math.ceil((atMs - nowMs) / 60_000));
  const hours = Math.floor(minutes / 60);
  return hours > 0 ? `${hours} h ${minutes % 60} min` : `${minutes} min`;
}

/** RXU-FR-WETN: the vendor bills each started hour as one hour. */
export function costSoFar(machine: ComputeMachine, nowMs: number): string {
  const hours = Math.max(1, Math.ceil((nowMs - machine.createdAtMs) / 3_600_000));
  return `${machine.currency} ${(machine.hourly * hours).toFixed(2)}`;
}

const STATES: Record<MachineState, string> = {
  creating: "Being created",
  running_turn: "Running a turn",
  holds_edits: "Holds edits that are not on this computer",
  idle: "Idle",
  powered_off: "Powered off, and still billed",
  unreachable: "Does not answer",
  ending: "Being destroyed",
};

export const machineStateLabel = (state: MachineState): string => STATES[state] ?? state;

/** RXU-FR-MACH, RXU-FR-COST: when and why the VM ends. */
export function endText(machine: ComputeMachine, nowMs: number): string {
  if (machine.state === "ending") return "ends when the vendor confirms";
  const left = formatTimeLeft(machine.expiresAtMs, nowMs);
  switch (machine.endsBy) {
    case "idle":
      return `ends in ${left} with no new turn`;
    case "lifetime":
      return `ends in ${left} (maximum lifetime)`;
    case "run_ended":
      return "ends when its work is on this computer";
    default:
      return "ends soon";
  }
}

/** RXU-FR-FDEF. */
export function endFailureText(code: string): string {
  return code === "token_rejected"
    ? "The VM is not destroyed: the vendor rejects the API token. Edit the provider and enter a new token."
    : `The VM is not destroyed: the vendor did not confirm it (${code}). The application tries again each minute.`;
}

/** RXU-FR-HSBT. */
export const LOSES: Record<ComputeMachine["loses"], string> = {
  nothing: "Nothing is lost.",
  turn: "A turn runs on this VM. Its work is lost.",
  edits: "This VM holds edits that are not on this computer. They are lost.",
};

/** RXU-FR-MKQW. */
export const DESTROY_WHEN: ReadonlyArray<[DestroyWhen, string]> = [
  ["merged", "When the pull request is merged"],
  ["work_done", "When the work of the run is done"],
  ["limits_only", "Only at the time limits"],
];

const PHASES: Record<string, string> = {
  provisioning: "Provisioning",
  connecting: "Connecting",
  preparing: "Preparing the machine",
  working: "Working",
  reviewing: "Reviewing",
  reconnecting: "Reconnecting",
  idle: "Not running a turn",
};

/** RXU-FR-PHAS. */
export function phaseLabel(phase: string): string {
  return PHASES[phase] ?? phase;
}

export const TARGET_LABELS = {
  local: "Local",
  remote_ssh: "Remote over SSH",
  remote_vm: "Remote with a provisioned VM",
} as const;

/** RXU-FR-PLST. */
export const EXECUTOR_KINDS: Record<ExecutorKind, string> = {
  this_machine: "Holds the project",
  ssh_host: "SSH host",
  vm_provider: "Virtual machines",
};

/** RXU-FR-PLST. */
export const EXECUTOR_STATES: Record<ExecutorState, string> = {
  ready: "Ready",
  full: "Full",
  no_answer: "Does not answer",
  refused: "Needs a correction",
  not_eligible: "Cannot be used",
};

/** RXU-FR-PLST: the use of an executor, such as `2 of 4 runs`. */
export function usageText(inUse: number, maxRuns: number | null): string {
  const count = maxRuns ?? inUse;
  const of = maxRuns === null ? `${inUse}` : `${inUse} of ${maxRuns}`;
  return `${of} ${count === 1 ? "run" : "runs"}`;
}

/** RXU-FR-CONS / RXU-FR-NOIS. */
export const NO_LOCAL_ISOLATION =
  "Microsandbox and the local isolation settings do not apply to a remote turn. The agent runs in Docker on the remote machine.";

/** RXU-FR-WARN. */
export const POWERED_OFF_BILLING =
  "Hetzner bills a server that is powered off. Only this application or you can end the billing. If the application does not come back, delete the server in the Hetzner console.";
