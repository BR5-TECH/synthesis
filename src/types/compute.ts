/**
 * Compute providers and remote execution
 * (`../../specifications/core/CPV-compute-providers.md`,
 * `../../specifications/core/REX-remote-execution.md`).
 */

export type ProviderKind = "ssh" | "hetzner" | "aws";

/** RNC-FR-SSHA: how an SSH host knows the author. */
/** CPV-FR-WQZD. */
export type SshAuth = "automatic" | "stored_key" | "key_file" | "agent" | "tailscale";

export interface PriceQuote {
  hourly: number;
  currency: string;
}

/** CPV-FR-BILL: what a powered-off VM costs, and how the vendor counts the time. */
export interface ComputeBilling {
  poweredOff: "full" | "disk_only";
  step: "hour" | "second";
}

/** AWP-FR-OWLF: the settings that only an AWS provider has. */
export interface AwsSettings {
  startUrl: string;
  ssoRegion: string;
  accountId: string;
  accountName: string;
  roleName: string;
  /** Empty for the default network of the region. */
  subnetId: string;
}

/** MSZ-FR-XJMK: an absent speed is the base speed of the vendor. */
export interface DiskSize {
  gb: number;
  iops?: number | null;
  throughputMib?: number | null;
}

/** MSZ-FR-XJMK: with no disk, the server type fixes it. */
export interface MachineSize {
  serverType: string;
  disk?: DiskSize | null;
}

export interface Limits {
  min: number;
  max: number;
}

/** MSZ-FR-NRJR. */
export interface DiskRules {
  gb: Limits;
  iops: Limits | null;
  throughputMib: Limits | null;
  iopsPerGb: number | null;
  throughputPerIops: number | null;
}

/** MSZ-FR-PPCK: the facts of a vendor that makes VMs. */
export interface KindFacts extends MachineSize {
  kind: ProviderKind;
  location: string;
  image: string;
  diskRules: DiskRules | null;
  /** AWP-FR-TUVC: what the login needs, by name. Empty where the vendor has no names. */
  permissions: string[];
  /** MSZ-FR-ZDER: how the author signs in. */
  login: "token" | "browser";
  /** MSZ-FR-ZDER: the locations of each area of the world, in the order of use. */
  areas: { area: string; locations: string[] }[];
}

/** MSZ-FR-JMUR: the price of a size. */
export interface SizeQuote {
  price: PriceQuote;
  architecture?: string;
  /** The vendor can bill more than the price. */
  extraCost: boolean;
  /** What the price is for. The save compares it. */
  terms: string;
}

/** The size that a project has in place of that of its provider. */
export interface ProjectSize {
  /** `null` where the stored size is damaged. */
  size: MachineSize | null;
  price: PriceQuote | null;
  architecture: string | null;
  extraCost: boolean;
  /** The price is for the settings that the provider has now. */
  confirmed: boolean;
}

export interface AwsAccount {
  id: string;
  name: string;
}

/** AWP-FR-RIIF: a completed sign-in that waits for the save of its provider. */
export interface ComputeSignIn {
  signInId: string;
  accounts: AwsAccount[];
}

/** CPV-FR-PUVF: when the VM of a stream is not needed any more. */
export type DestroyWhen = "merged" | "work_done" | "limits_only";

/** CPV-FR-REGI: one provider record. It holds no secret. */
export interface ComputeProvider {
  id: string;
  label: string;
  kind: ProviderKind;
  host: string;
  port: number;
  user: string;
  /** RNC-FR-SSHA. */
  auth?: SshAuth;
  keyPath?: string;
  jumpHostId?: string;
  /** CPV-FR-JXME. */
  proxyCommand?: string;
  hostFingerprint?: string;
  serverType: string;
  disk?: DiskSize;
  location: string;
  image: string;
  aws?: AwsSettings;
  /** The architecture of the server type, after a connection test. */
  architecture?: string;
  destroyWhen: DestroyWhen;
  idleTimeoutMinutes: number;
  maxLifetimeMinutes: number;
  maxMachines: number;
  /** EXP-FR-CAPA: the runs that a host takes at one time. Absent for no limit. */
  maxRuns?: number | null;
  confirmedPrice?: PriceQuote;
  maskedHint: string;
  /** CPV-FR-ONEP: the application creates and destroys the machines of this provider. */
  provisions: boolean;
  billing: ComputeBilling | null;
  /** AWP-FR-QVEK: the author must sign in again. */
  loginRequired: boolean;
}

/** What the author enters. An absent secret keeps the stored one. */
export interface ComputeProviderInput {
  id?: string;
  label: string;
  kind: ProviderKind;
  host: string;
  port: number;
  user: string;
  serverType: string;
  disk?: DiskSize | null;
  location: string;
  image: string;
  destroyWhen: DestroyWhen;
  idleTimeoutMinutes: number;
  maxLifetimeMinutes: number;
  maxMachines: number;
  maxRuns?: number | null;
  auth?: SshAuth;
  keyPath?: string;
  jumpHostId?: string | null;
  proxyCommand?: string | null;
  secret?: string;
  passphrase?: string;
  aws?: AwsSettings;
  /** AWP-FR-WXNB: the completed sign-in that the provider uses from now. */
  signInId?: string;
}

/** CPV-FR-TSSH, CPV-FR-THTZ. */
export interface ComputeProviderTest {
  fingerprint: string | null;
  confirmed: boolean;
  system: string | null;
  missing: string[];
  price: PriceQuote | null;
  architecture: string | null;
  /** The vendor can bill more than the price. */
  extraCost?: boolean;
  /** CPV-FR-NYBS: the host that the key question is of, which can be a jump host. */
  keyHost?: KeyHost | null;
  /** CPV-FR-DKZE: the known hosts file has another key for that host. */
  keyDiffers?: boolean;
  /** REX-FR-QMXA. Absent where no tool is missing. */
  install?: HostInstall | null;
  /** CPV-FR-NYBS: a jump host refused the sign-in, so the fields of the host do not help. */
  jumpRefused?: { host: KeyHost; code: string; message: string } | null;
}

export interface KeyHost {
  id: string;
  label: string;
}

export interface HostInstall {
  /** The application can install the missing tools with one act of the author. */
  possible: boolean;
  /** REX-FR-HWBP: the same, with the password of the user on the host. */
  needsPassword?: boolean;
  /** What the author can run on the host instead. */
  command: string;
}

/** AWP-FR-MSRG. A field that the file does not have is empty. */
export interface AwsSignInEntry {
  name: string;
  startUrl: string;
  ssoRegion: string;
  accountId: string;
  roleName: string;
  region: string;
}

/** MSZ-FR-YDYV: how a VM gets its processors. */
export type CpuKind = "shared" | "dedicated" | "burstable";

/** CPV-FR-SYAH: one server type of a vendor. */
export interface ServerType {
  name: string;
  /** As Docker names it: `amd64` or `arm64`. */
  architecture: string;
  cores: number;
  memoryGb: number;
  /** The disk that the type includes. */
  diskGb: number | null;
  /** `null` where the vendor does not state it. */
  cpu: CpuKind | null;
  extraCost: boolean;
  currency: string;
  locations: { name: string; hourly: number; offered: boolean }[];
}

/** CPV-FR-VEWK, with the states before and after the life of a VM. */
export type MachineState =
  | "creating"
  | "running_turn"
  | "holds_edits"
  | "idle"
  | "powered_off"
  | "unreachable"
  | "ending";

/** CPV-FR-FRJR: why a VM ends. */
export type MachineEndReason =
  | "run_ended"
  | "idle"
  | "quit"
  | "lifetime"
  | "stream"
  | "author"
  | "unusable";

/** One VM the application holds. */
export interface ComputeMachine {
  id: string;
  providerId: string;
  providerLabel: string;
  /** Empty for a VM of an earlier version. */
  serverType: string;
  projectName: string;
  streamName: string;
  address: string | null;
  state: MachineState;
  /** When the application looked at the VM for the last time. */
  checkedAtMs: number | null;
  /** RXU-FR-HSBT: what a destroy loses. */
  loses: "nothing" | "turn" | "edits";
  hourly: number;
  currency: string;
  billing: ComputeBilling | null;
  createdAtMs: number;
  expiresAtMs: number;
  endsBy: MachineEndReason;
  /** The code of the last failed delete. */
  endFailure: string | null;
  /** CPV-FR-SDMQ: the author can remove the record. */
  forgettable: boolean;
}

/** CPV-FR-AGSD: what the author must hear about the VMs. */
export interface ComputeNotice {
  id: string;
  kind: 
    | "orphans_found"
    | "orphans_destroyed"
    | "destroy_failed"
    | "edits_waiting"
    | "login_required"
    | "host_unused";
  names: string[];
  /** CPV-FR-RMJP. Absent where the notice is not of one provider. */
  providerId?: string | null;
  projectName: string;
  hourly: number | null;
  currency: string;
}

/** CPV-FR-ORPH. */
export interface OrphanMachine {
  providerId: string;
  providerLabel: string;
  vendorId: string;
  name: string;
  address: string | null;
  createdAt: string | null;
  /** Which installation of the application made it. */
  owner: "this" | "other" | "unknown";
}

export type ExecutionTargetKind = "local" | "remote_ssh" | "remote_vm";
export type ImageDelivery = "auto" | "ship" | "build";

/** EXP-FR-POOL: one executor. No `providerId` is the machine that holds the project. */
export interface PoolMember {
  providerId?: string | null;
  /** EXP-FR-CAPA: for the machine that holds the project alone. */
  maxRuns?: number | null;
}

export interface ExecutorPool {
  executors: PoolMember[];
  imageDelivery: ImageDelivery;
}

export type ExecutorKind = "this_machine" | "ssh_host" | "vm_provider";
export type ExecutorState = "ready" | "full" | "no_answer" | "refused" | "not_eligible";

/** EXP-FR-LOAD: one executor, with its use and its state. */
export interface ExecutorView {
  providerId: string | null;
  label: string;
  kind: ExecutorKind;
  maxRuns: number | null;
  inUse: number;
  state: ExecutorState;
  message: string | null;
  /** The code of the cause, where there is a message. */
  code?: string | null;
  /** The hourly price of one VM for this project. */
  price?: PriceQuote | null;
}

export interface ExecutorPoolState {
  pool: ExecutorPool;
  executors: ExecutorView[];
  /** The providers that the pool does not hold. */
  available: ComputeProvider[];
  /** The providers of the pool that make virtual machines (RXU-FR-BACP). */
  vmProviders: ComputeProvider[];
  devcontainer: boolean;
  codexLoginFolder: boolean;
}

/** EXP-FR-RUNV: the executor that a run shows. */
export interface RunExecutor {
  id?: string | null;
  label: string;
  kind: ExecutorKind;
}

/** REX-FR-VIEW: what a run shows of its remote target. */
export interface RemoteRunView {
  target: ExecutionTargetKind;
  providerLabel: string;
  phase: string;
  detail: string;
  machineId: string | null;
}
