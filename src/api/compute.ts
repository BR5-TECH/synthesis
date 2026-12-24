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
  ComputeMachine,
  ComputeNotice,
  ComputeProvider,
  ComputeProviderInput,
  ComputeProviderTest,
  ExecutorPool,
  ExecutorPoolState,
  OrphanMachine,
  PriceQuote,
  ProviderKind,
  ServerType,
} from "../types/compute";
import type { GraduationRun } from "../types";

export const listComputeProviders = () => invoke<ComputeProvider[]>("list_compute_providers");

export const saveComputeProvider = (provider: ComputeProviderInput) =>
  invoke<ComputeProvider>("save_compute_provider", { provider });

export const removeComputeProvider = (id: string) =>
  invoke<void>("remove_compute_provider", { id });

export const testComputeProvider = (id: string) =>
  invoke<ComputeProviderTest>("test_compute_provider", { id });

export const confirmComputeHostKey = (id: string, fingerprint: string) =>
  invoke<ComputeProvider>("confirm_compute_host_key", { id, fingerprint });

export const confirmComputeSpend = (id: string, price: PriceQuote) =>
  invoke<ComputeProvider>("confirm_compute_spend", { id, price });

export const listComputeMachines = () => invoke<ComputeMachine[]>("list_compute_machines");

/** CPV-FR-SYAH. `secret` is a token that is not saved yet. */
export const listComputeServerTypes = (
  kind: ProviderKind,
  id: string | null,
  secret: string | null,
) => invoke<ServerType[]>("list_compute_server_types", { kind, id, secret });

/** CPV-FR-VSVE: ask the vendor and each VM now. */
export const checkComputeMachines = () => invoke<ComputeMachine[]>("check_compute_machines");

export const listComputeNotices = () => invoke<ComputeNotice[]>("list_compute_notices");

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
