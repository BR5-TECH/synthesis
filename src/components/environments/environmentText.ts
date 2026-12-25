/**
 * The sentences of the remote environment surfaces
 * (`../../../specifications/ui/RNU-remote-environments-ui.md`).
 */
import { cliVendorName } from "../../cliVendors";
import type {
  Environment,
  EnvironmentLinkState,
  EnvironmentStep,
  EnvironmentTransport,
  EnvironmentWay,
  SettingsGroup,
  SettingsLeft,
} from "../../types";

export const STATE_TEXT: Record<EnvironmentLinkState, string> = {
  disconnected: "Not connected",
  connecting: "Connecting",
  connected: "Connected",
  reconnecting: "Reconnecting",
  failed: "Connection failed",
};

/** RNU-FR-SLOW. */
export const SLOW_TEXT = "Slow connection";

export const TRANSPORT_TEXT: Record<EnvironmentTransport, string> = {
  ssh: "SSH",
  direct: "Direct",
};

export const WAY_TEXT: Record<EnvironmentWay, string> = {
  automatic: "Automatic: direct first, then SSH",
  ssh_only: "Only SSH",
  direct_only: "Only direct",
};

/** RNU-FR-STEP. */
export const STEP_TEXT: Record<EnvironmentStep, string> = {
  connect: "Connecting to the host",
  approve: "Waiting for your approval in the browser",
  install: "Installing the service on the host. The first time takes some minutes",
  update: "Replacing the older service",
  start: "Starting the service",
};

export const SETTINGS_GROUPS: readonly [SettingsGroup, string, string][] = [
  ["agents", "Agent CLIs and agents", "Claude Code, Codex, OpenCode, and protocol agents, with their keys"],
  ["ai_providers", "AI providers", "The API keys and the models of the discussions"],
  ["github", "GitHub", "Tokens and GitHub Apps"],
  ["voice", "Voice", "The voice providers"],
  ["compute", "Executors", "SSH hosts with a stored key, and VM providers"],
  ["personal_agents", "Personal agents", "The agents that you described"],
  ["limits", "Limits", "The document, history, and text limits"],
];

export const groupNames = (groups: readonly SettingsGroup[]): string =>
  SETTINGS_GROUPS.filter(([group]) => groups.includes(group))
    .map(([, name]) => name)
    .join(", ");

/** What a copy left behind, or what does not work on the host yet. */
export function leftText({ name, reason }: SettingsLeft): string {
  const shown = cliVendorName(name);
  switch (reason) {
    case "this_computer":
      return `${shown} was not copied, because its address is this computer.`;
    case "key_on_this_computer":
      return `${shown} was not copied, because its SSH key stays on this computer.`;
    case "tailscale_on_this_computer":
      return `${shown} was not copied, because its sign-in is the place of this computer in the tailnet. Add it in the settings of the environment.`;
    case "proxy_on_this_computer":
      return `${shown} was not copied, because its proxy command is for this computer. Add it in the settings of the environment.`;
    case "jump_host_not_copied":
      return `${shown} was not copied, because its jump host was not copied.`;
    case "docker_not_found":
      return "Docker was not found on the host, and the agents need it. Install it there, then open the settings of the environment, Docker section.";
    case "docker_daemon_unreachable":
      return "Docker on the host does not answer. Start it, and let your user on the host use it. Then open the settings of the environment, Docker section.";
    case "needs_sign_in":
      return `${shown} was copied without its sign-in. Sign in again in the settings of the environment, in the Compute section.`;
    case "path_empty":
    case "not_found":
      return `${shown} was copied, and its program is not on the host. Install it there, then check it in the settings of the environment.`;
    default:
      if (reason.startsWith("docker_"))
        return "Docker does not work on the host yet. Check it in the settings of the environment, Docker section.";
      return `${shown} was copied, and it does not work on the host yet. Check it in the settings of the environment.`;
  }
}

/** The message of a refused command. The backend answers `code: sentence`. */
export function sentenceOf(error: unknown): string {
  const raw = String(error instanceof Error ? error.message : (error ?? ""));
  return raw.replace(/^[a-z_]+:\s*/, "") || "That could not be done.";
}

export function codeOf(error: unknown): string {
  const raw = String(error instanceof Error ? error.message : (error ?? ""));
  return /^([a-z_]+):/.exec(raw)?.[1] ?? "unknown";
}

/** Whole seconds until a time, and never less than one. */
export function secondsUntil(atMs: number, nowMs: number): number {
  return Math.max(1, Math.ceil((atMs - nowMs) / 1000));
}

/** RNU-FR-LOST: the line of a window whose environment has no link. */
export function lostText(environment: Environment, nowMs: number): string {
  const { name, state, failure, nextTryMs } = environment;
  if (state === "disconnected") return `This window is disconnected from ${name}. Runs continue there.`;
  if (failure?.fingerprint && failure.code !== "host_key_mismatch")
    return `This is the first connection to ${name} over this SSH host. Check that this is its key: ${failure.fingerprint}`;
  if (failure?.fingerprint)
    return `${name} answers with another key than before. Someone can be between you and the host, or the host was installed again. Trust the new key only if you know why it changed: ${failure.fingerprint}`;
  if (state === "failed") return `No connection to ${name}. ${failure?.message ?? ""}`.trim();
  if (failure?.code === "service_update_waits") return `${name}: ${failure.message}`;
  if (environment.approval) return `No connection to ${name}. Runs continue there.`;
  const next =
    nextTryMs === null ? "Trying now." : `Next try in ${secondsUntil(nextTryMs, nowMs)} s.`;
  return `No connection to ${name}. Runs continue there. ${next}`;
}

/** RNV-FR-AWAY: the state of a run that ended while nobody looked. */
export function endedText(state: string): string {
  switch (state) {
    case "completed":
      return "Completed";
    case "failed":
      return "Failed";
    case "awaiting_author":
      return "Asks you a question";
    case "blocked":
      return "Blocked";
    case "waiting":
      return "Waits for its pull request";
    default:
      return "Stopped";
  }
}
