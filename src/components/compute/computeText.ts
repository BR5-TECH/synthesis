/**
 * The sentences and formats of the compute surfaces
 * (`../../../specifications/ui/RXU-remote-execution-ui.md`).
 */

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

/** RXU-FR-CONS / RXU-FR-NOIS. */
export const NO_LOCAL_ISOLATION =
  "Microsandbox and the local isolation settings do not apply to a remote turn. The agent runs in Docker on the remote machine.";

/** RXU-FR-WARN. */
export const POWERED_OFF_BILLING =
  "Hetzner bills a server that is powered off. Only this application or you can end the billing. If the application does not come back, delete the server in the Hetzner console.";
