/**
 * Remote environments (`../../specifications/core/RNV-remote-environments.md`,
 * `../../specifications/core/RNC-remote-connection.md`).
 */
import type { ComputeProviderInput, KeyHost, SshAuth } from "./compute";

export type EnvironmentWay = "automatic" | "ssh_only" | "direct_only";
export type EnvironmentTransport = "ssh" | "direct";
/** RNC-FR-STAT. */
export type EnvironmentLinkState =
  | "disconnected"
  | "connecting"
  | "connected"
  | "reconnecting"
  | "failed";
export type EnvironmentStep = "connect" | "approve" | "install" | "update" | "start" | "start_machine";

export interface DirectAddress {
  addresses: string[];
  port: number;
}

export interface EnvironmentFailure {
  code: string;
  message: string;
  /** RNC-FR-FAIL: only the author can correct it. */
  fatal: boolean;
  /** The host key that the author can confirm. */
  fingerprint?: string;
  /** RNC-FR-VOKH: the SSH host that the key is of, which can be a jump host. */
  keyHost?: KeyHost;
  /** RNC-FR-VOKH: the SSH host that refused the sign-in, which can be a jump host. */
  signInHost?: KeyHost;
  /** CPV-FR-DKZE: the known hosts file has another key for that host. */
  keyDiffers?: boolean;
}

/** What the service says of itself. */
export interface EnvironmentHost {
  environment: string;
  name: string;
  user: string;
  os: string;
  arch: string;
  build: string;
  buildTime: number;
  locked: boolean;
  hasSettings: boolean;
}

/** One environment of this laptop, with the state of its connection. */
export interface Environment {
  id: string;
  name: string;
  os: string;
  way: EnvironmentWay;
  sshHost?: string;
  direct?: DirectAddress;
  /** RNC-FR-MRVY: a name or an IP address, with an optional port. */
  ownAddresses?: string[];
  state: EnvironmentLinkState;
  step: EnvironmentStep | null;
  transport: EnvironmentTransport | null;
  /** The host or the address of the connection that stands. */
  address: string | null;
  /** CPV-FR-CLDC: where the author approves the connection that is made. */
  approval: string | null;
  failure: EnvironmentFailure | null;
  /** The time of the next try, in Unix milliseconds. */
  nextTryMs: number | null;
  host: EnvironmentHost | null;
  delayMs: number;
  /** RNC-FR-DWPX. */
  slow: boolean;
  /** The keychain of this computer refused the key of the secrets. */
  keyNotKept: boolean;
}

export interface ConnectInput {
  environment?: string;
  sshHost?: string;
  /** It is saved first. With another host or an environment, it is a corrected sign-in. */
  newHost?: SshHostInput;
  /** RNC-FR-ZQTB: the alias of a host of the SSH configuration file. */
  configHost?: string;
  confirmedKey?: string;
  /** The id of `EnvironmentFailure.keyHost`. Absent for the host itself. */
  confirmedHost?: string;
  /** RNC-FR-UPDT: replace an older service and do not wait for its work. */
  updateNow?: boolean;
}

export interface ConnectAnswer {
  environment: Environment | null;
  /** The SSH host, which is saved also where the try fails. */
  sshHost: string | null;
  failure: EnvironmentFailure | null;
}

export type SshHostInput = Pick<ComputeProviderInput, "label" | "host" | "port" | "user"> & {
  id?: string;
  auth: SshAuth;
  keyPath: string;
  jumpHostId: string | null;
  proxyCommand: string | null;
  secret?: string;
  passphrase?: string;
};

/** One host of the SSH configuration file of the author. */
export interface SshConfigHost {
  alias: string;
  host: string;
  user: string;
  port: number;
  keyPath: string;
  jump: string;
  proxyCommand: string;
}

/** TSC-FR-IUPB. */
export type TailscaleState = "not_installed" | "stopped" | "needs_sign_in" | "running" | "unknown";

/** TSC-FR-TJLA. */
export interface TailscaleComputer {
  name: string;
  address: string;
  os: string;
  online: boolean;
  tailscaleSsh: boolean;
}

export interface TailscaleComputers {
  state: TailscaleState;
  computers: TailscaleComputer[];
}

/** RNV-FR-CIUW: a project of this computer that a host can clone. */
export interface CloneableProject {
  name: string;
  path: string;
  url: string;
  /** Commits that are on no remote. */
  unpushed: number;
  uncommitted: boolean;
}

/** RNV-FR-KTYA, RNV-FR-SLJD. */
export interface EnvironmentInstall {
  /** `waits`: installed, and the service starts again after the work on the host. */
  state: "installed" | "waits" | "needs_password" | "by_hand";
  /** For `needs_password` and `by_hand`. */
  command?: string;
  /** What does not work on the host yet. */
  left: SettingsLeft[];
}

export type SecretMode = "locked" | "kept";

export interface DirectSetup {
  enabled: boolean;
  /** `tailscale` is the tailnet alone (RNC-FR-HCXM). */
  address: string;
  port: number;
}

export interface EnvironmentStatus {
  host: EnvironmentHost;
  secretMode: SecretMode;
  locked: boolean;
  direct: DirectSetup;
  /** This laptop can use direct connections. */
  paired: boolean;
  addresses: string[];
  /** The Tailscale of the host. */
  tailscale: TailscaleState;
  openProjects: string[];
  /** The projects with work in progress. */
  work: string[];
  /** The projects in which an agent works at this moment. */
  turns: string[];
  autostart: "on" | "off" | "needs_linger" | "not_available";
  endsWithLogin: boolean;
  /** RNV-FR-KTYA: the service has a Docker backend that is verified. */
  dockerWorks: boolean;
}

export interface HostFolder {
  path: string;
  parent: string | null;
  home: string;
  repository: boolean;
  folders: { name: string; repository: boolean }[];
  files: string[];
}

export interface PairedLaptop {
  id: string;
  name: string;
  lastSeenMs: number;
}

/** RNV-FR-AWAY. */
export interface EndedRun {
  project: string;
  runId: string;
  title: string;
  state: string;
  atMs: number;
}

export type SettingsGroup =
  | "agents"
  | "ai_providers"
  | "voice"
  | "github"
  | "personal_agents"
  | "compute"
  | "limits";

/** One thing that did not go along, or that the host cannot use yet. */
export interface SettingsLeft {
  name: string;
  reason: string;
}
