// The shapes of the terminal session contract
// (`../../specifications/core/TRS-terminal-sessions.md`, Contract surface).

import type { CliVendorId } from "../cliVendors";

/** TRS-FR-BGDL: what a session is bound to. */
export type TargetRef = { kind: "worktree"; path: string } | { kind: "work_stream"; streamId: string };

export type TerminalKind = "host_shell" | "container_shell" | "microsandbox_shell" | "agent_cli";

export type CliVendor = CliVendorId;

export type RunsIn = "host" | "docker" | "devcontainer" | "microsandbox";

/** TRS-FR-XXPE. */
export type UnavailableReason =
  | "docker_unverified"
  | "vendor_image_unconfigured"
  | "devcontainer_not_ready"
  | "devcontainer_project"
  | "isolation_not_microsandbox"
  | "no_vm_running"
  | "vendor_unverified";

export interface KindAvailability {
  kind: TerminalKind;
  vendor?: CliVendor;
  runsIn: RunsIn;
  available: boolean;
  reason?: UnavailableReason;
}

export interface TerminalTarget {
  target: TargetRef;
  name: string;
  branch?: string;
  isActiveWorktree: boolean;
  busyRunId: string | null;
  kinds: KindAvailability[];
}

export type TerminalState = "starting" | "running" | "exited" | "target_gone";

/** TRS-FR-YRLA: whether a persistent session survives a quit of the application. */
export type PersistenceStatus = "available" | "needs_approval" | "unavailable";

export type EndReason = "start_failed" | "vm_stopped" | "client_lost" | "target_gone";

/** TRM-FR-CFXM: the id of one of the five terminal themes. */
export type TerminalThemeId = "paper" | "sand" | "mist" | "night" | "ember";

/** GSS-FR-FRBK: the Terminal theme of Settings; `app` follows the app theme. */
export type TerminalThemePreference = "app" | TerminalThemeId;

export interface TerminalSummary {
  id: string;
  label: string;
  target: TargetRef;
  targetName: string;
  branch?: string;
  kind: TerminalKind;
  vendor?: CliVendor;
  runsIn: RunsIn;
  environmentName?: string;
  state: TerminalState;
  endReason?: EndReason;
  endDetail?: string;
  pinned: boolean;
  /** TRS-FR-DOMD: the theme override, or null. */
  theme?: TerminalThemeId | null;
  busyRunId: string | null;
  hasHistory: boolean;
  /** TRS-FR-FKVW: the session runs in the application's tmux server and survives an IDE restart. */
  persistent: boolean;
  createdAt: string;
}

export interface TerminalAttachment {
  state: TerminalState;
  historyBytes: number;
  /** TRS-FR-VQNB: the position of the output at the end of that history. */
  position: number;
  /** The history starts at the position that the tab asked for. */
  continued: boolean;
}

/** The typed error a terminal command rejects with. */
export interface TerminalError {
  code: string;
  reason?: UnavailableReason;
  message?: string;
}
