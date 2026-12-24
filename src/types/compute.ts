/**
 * Compute providers and remote execution
 * (`../../specifications/core/CPV-compute-providers.md`,
 * `../../specifications/core/REX-remote-execution.md`).
 */

export type ProviderKind = "ssh" | "hetzner";

/** RNC-FR-SSHA: how an SSH host knows the author. */
export type SshAuth = "stored_key" | "key_file" | "agent";

export interface PriceQuote {
  hourly: number;
  currency: string;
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
  hostFingerprint?: string;
  serverType: string;
  location: string;
  image: string;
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
  secret?: string;
  passphrase?: string;
}

/** CPV-FR-TSSH, CPV-FR-THTZ. */
export interface ComputeProviderTest {
  fingerprint: string | null;
  confirmed: boolean;
  system: string | null;
  missing: string[];
  price: PriceQuote | null;
  architecture: string | null;
}

/** CPV-FR-SYAH: one server type of a vendor. */
export interface ServerType {
  name: string;
  /** As Docker names it: `amd64` or `arm64`. */
  architecture: string;
  cores: number;
  memoryGb: number;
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
  kind: "orphans_found" | "orphans_destroyed" | "destroy_failed" | "edits_waiting";
  names: string[];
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
}

export interface ExecutorPoolState {
  pool: ExecutorPool;
  executors: ExecutorView[];
  /** The providers that the pool does not hold. */
  available: ComputeProvider[];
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
