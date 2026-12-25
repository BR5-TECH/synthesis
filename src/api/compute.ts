/**
 * Compute providers and the executor pool
 * (`../../specifications/core/CPV-compute-providers.md`,
 * `../../specifications/core/EXP-executor-pool.md`).
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import type {
  AwsSettings,
  ComputeMachine,
  ComputeNotice,
  ComputeProvider,
  ComputeProviderInput,
  ComputeProviderTest,
  ComputeSignIn,
  ExecutorPool,
  ExecutorPoolState,
  AwsSignInEntry,
  KindFacts,
  MachineSize,
  OrphanMachine,
  PriceQuote,
  ProjectSize,
  ProviderKind,
  ServerType,
  SizeQuote,
} from "../types/compute";
import type { GraduationRun, SshConfigHost, TailscaleComputers } from "../types";

export const listComputeProviders = () => invoke<ComputeProvider[]>("list_compute_providers");

/** CPV-FR-BWTE: `confirmed` is the quote that the author accepted for these settings. */
export const saveComputeProvider = (
  provider: ComputeProviderInput,
  confirmed: SizeQuote | null = null,
) => invoke<ComputeProvider>("save_compute_provider", { provider, confirmed });

/** CPV-FR-BWTE: the price of settings that are not saved. */
export const quoteComputeProvider = (provider: ComputeProviderInput) =>
  invoke<SizeQuote>("quote_compute_provider", { provider });

/** The SSH configuration and the tailnet of the computer that holds the providers. */
export const listHostSources = () =>
  invoke<{ config: SshConfigHost[]; tailscale: TailscaleComputers }>("list_host_sources");

/** RNC-FR-ZQTB: save a host of the SSH configuration, with its jump hosts. */
export const saveSshConfigHost = (alias: string) =>
  invoke<ComputeProvider>("save_ssh_config_host", { alias });

/** REX-FR-QMXA: only on an act of the author. `password` is for `sudo` there. */
export const installHostTools = (id: string, password: string | null = null) =>
  invoke<ComputeProviderTest>("install_host_tools", { id, password });

/** AWP-FR-MSRG: always of this laptop. */
export const listAwsSignIns = () => invoke<AwsSignInEntry[]>("list_aws_sign_ins");

export const removeComputeProvider = (id: string) =>
  invoke<void>("remove_compute_provider", { id });

export const testComputeProvider = (id: string) =>
  invoke<ComputeProviderTest>("test_compute_provider", { id });

export const confirmComputeHostKey = (id: string, fingerprint: string) =>
  invoke<ComputeProvider>("confirm_compute_host_key", { id, fingerprint });

export const confirmComputeSpend = (id: string, price: PriceQuote) =>
  invoke<ComputeProvider>("confirm_compute_spend", { id, price });

export const listComputeMachines = () => invoke<ComputeMachine[]>("list_compute_machines");

/** CPV-FR-SYAH. `secret` or `signInId` is a credential that is not saved yet. */
export const listComputeServerTypes = (
  kind: ProviderKind,
  id: string | null,
  secret: string | null,
  form: { location?: string; aws?: AwsSettings; signInId?: string } = {},
) => invoke<ServerType[]>("list_compute_server_types", { kind, id, secret, ...form });

/** MSZ-FR-PPCK. */
export const listComputeKinds = () => invoke<KindFacts[]>("list_compute_kinds");

/** MSZ-FR-UGBM: the size of the open project for a provider, or `null`. */
export const loadMachineSize = (providerId: string) =>
  invoke<ProjectSize | null>("load_machine_size", { providerId });

export const quoteMachineSize = (providerId: string, size: MachineSize) =>
  invoke<SizeQuote>("quote_machine_size", { providerId, size });

/** MSZ-FR-HGMG: a size with its confirmed price, or no size. */
export const saveMachineSize = (
  providerId: string,
  size: MachineSize | null,
  quote: SizeQuote | null,
) => invoke<ProjectSize | null>("save_machine_size", { providerId, size, quote });

/** AWP-FR-BUQT: open the browser and wait for the approval of the author. */
export const startComputeSignIn = (startUrl: string, region: string) =>
  invoke<ComputeSignIn>("start_compute_sign_in", { startUrl, region });

export const cancelComputeSignIn = () => invoke<void>("cancel_compute_sign_in");

export const listComputeRoles = (signInId: string, accountId: string) =>
  invoke<string[]>("list_compute_roles", { signInId, accountId });

/** CPV-FR-VSVE: ask the vendor and each VM now. */
export const checkComputeMachines = () => invoke<ComputeMachine[]>("check_compute_machines");

export const listComputeNotices = () => invoke<ComputeNotice[]>("list_compute_notices");

/** CLH-FR-QMTU: those of this computer, also in a window of an environment. */
export const listNoticesOfLaptop = () =>
  invoke<ComputeNotice[]>("list_compute_notices", { onLaptop: true });

/** CPV-FR-SDMQ. */
export const forgetComputeMachine = (id: string) =>
  invoke<void>("forget_compute_machine", { id });

export const destroyComputeMachine = (id: string) =>
  invoke<void>("destroy_compute_machine", { id });

export const listOrphanMachines = () => invoke<OrphanMachine[]>("list_orphan_machines");

export const destroyOrphanMachine = (providerId: string, vendorId: string) =>
  invoke<void>("destroy_orphan_machine", { providerId, vendorId });

export const loadExecutorPool = () => invoke<ExecutorPoolState>("load_executor_pool");

export const saveExecutorPool = (pool: ExecutorPool) =>
  invoke<ExecutorPoolState>("save_executor_pool", { pool });

/** EXP-FR-MOVE. `null` is the machine that holds the project. */
export const moveGraduationRun = (runId: string, executor: string | null) =>
  invoke<GraduationRun>("move_graduation_run", { runId, executor });
