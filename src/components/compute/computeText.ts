/**
 * The sentences and formats of the compute surfaces
 * (`../../../specifications/ui/RXU-remote-execution-ui.md`).
 */

import type {
  ComputeBilling,
  ComputeMachine,
  ComputeProvider,
  DestroyWhen,
  ExecutorKind,
  ExecutorPoolState,
  ExecutorState,
  MachineState,
  ProviderKind,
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

/** RXU-FR-WETN: each started hour as one hour, or the passed time. */
export function costSoFar(machine: ComputeMachine, nowMs: number): string {
  const passed = (nowMs - machine.createdAtMs) / 3_600_000;
  const hours =
    machine.billing?.step === "second"
      ? // A vendor that bills by the second bills one minute at least.
        Math.max(1 / 60, passed)
      : Math.max(1, Math.ceil(passed));
  return `${machine.currency} ${(machine.hourly * hours).toFixed(2)}`;
}

const STATES: Record<MachineState, string> = {
  creating: "Being created",
  running_turn: "Running a turn",
  holds_edits: "Holds edits that are not back in the project",
  idle: "Idle",
  powered_off: "Powered off, and still billed",
  unreachable: "Does not answer",
  ending: "Being destroyed",
};

export const machineStateLabel = (
  state: MachineState,
  billing: ComputeBilling | null = null,
): string =>
  state === "powered_off" && billing?.poweredOff === "disk_only"
    ? "Powered off, and only its disk is billed"
    : (STATES[state] ?? state);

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
      return "ends when its work is back in the project";
    default:
      return "ends soon";
  }
}

/** RXU-FR-FDEF. */
export function endFailureText(code: string): string {
  if (code === "token_rejected")
    return "The VM is not destroyed: the vendor rejects the credentials. Edit the provider and give it new ones.";
  if (code === "login_required")
    return "The VM is not destroyed: the sign-in ended. Sign in again on the provider, and the application destroys the VM.";
  if (code === "permission_missing")
    return "The VM is not destroyed: the role does not permit it. Delete the VM in the console of the vendor, or sign in with another role.";
  return `The VM is not destroyed: the vendor did not confirm it (${code}). The application tries again each minute.`;
}

/** RXU-FR-HSBT. */
export const LOSES: Record<ComputeMachine["loses"], string> = {
  nothing: "Nothing is lost.",
  turn: "A turn runs on this VM. Its work is lost.",
  edits: "This VM holds edits that are not back in the project. They are lost.",
};

/** RXU-FR-MKQW. */
export const DESTROY_WHEN: ReadonlyArray<[DestroyWhen, string]> = [
  ["merged", "When the pull request is merged"],
  ["work_done", "When the work of the run is done"],
  ["limits_only", "Only at the time limits"],
];

const ENDS: Record<DestroyWhen, string> = {
  merged: "when the pull request is merged, ",
  work_done: "when the work of the run is done, ",
  limits_only: "",
};

type EndLimits = Pick<ComputeProvider, "destroyWhen" | "idleTimeoutMinutes" | "maxLifetimeMinutes">;

/** When a VM ends, after "A VM ends" or "Ends". */
export const endsWhen = (p: EndLimits) =>
  `${ENDS[p.destroyWhen]}after ${durationText(p.idleTimeoutMinutes)} with no turn, and after ${durationText(p.maxLifetimeMinutes)} at most`;

/** RXU-FR-SPND: the limits that a confirmation of the price is for. */
export const limitsText = (p: ComputeProvider) =>
  `A VM ends ${endsWhen(p)}. At most ${p.maxMachines === 1 ? "1 VM exists" : `${p.maxMachines} VMs exist`} at one time.`;

/** Minutes as a person says them, such as `8 h` or `1 h 30 min`. */
export function durationText(minutes: number): string {
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return [hours > 0 && `${hours} h`, (rest > 0 || hours === 0) && `${rest} min`]
    .filter(Boolean)
    .join(" ");
}

/** RXU-FR-FYIR. */
export const RUNS_CONTINUE = "The runs that stopped there continue by themselves.";

/** RXU-FR-LDWS, RXU-FR-DEVC, RXU-FR-REFU: why a project uses its own computer alone. */
export function ownMachineReason(
  pool: Pick<ExecutorPoolState, "devcontainer" | "codexLoginFolder">,
  host: string | null,
): string | null {
  if (pool.devcontainer)
    return `This project runs its agents in a dev container, which cannot run on another machine. So its runs stay ${host ? `on ${host}` : "on this machine"}.`;
  if (pool.codexLoginFolder)
    return "Codex in login folder mode cannot run on another machine. Change it to an access token in Global settings, in the Agentic AI section.";
  return null;
}

/** RXU-FR-SPND, MSZ-FR-GRME. */
export const EXTRA_COST =
  "The vendor can bill more: long use of the processors of this burstable type costs extra.";

/** The settings of a provider that a connection test or a price is for. */
export const testedSettings = (p: ComputeProvider) =>
  JSON.stringify([
    p.host,
    p.port,
    p.user,
    p.auth,
    p.jumpHostId,
    p.proxyCommand,
    p.serverType,
    p.disk,
    p.location,
    p.image,
    p.maskedHint,
    p.aws,
    p.destroyWhen,
    p.idleTimeoutMinutes,
    p.maxLifetimeMinutes,
    p.maxMachines,
  ]);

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

/** The name of each kind, on its row and its form. */
export const KIND_LABELS: Record<ProviderKind, string> = {
  ssh: "SSH host",
  hetzner: "Hetzner",
  aws: "AWS",
};

/** RXU-FR-WARN. */
export const BILLING_WARNING: Record<ProviderKind, string | null> = {
  ssh: null,
  aws: "AWS bills only the disk of a VM that is powered off. Only this application or you can end that cost. If the application does not come back, terminate the instance in the EC2 console. Port 22 of each VM is open only to the public address of the computer that holds the project.",
  hetzner:
    "Hetzner bills a server that is powered off. Only this application or you can end the billing. If the application does not come back, delete the server in the Hetzner console.",
};
