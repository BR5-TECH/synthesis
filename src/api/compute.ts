/**
 * Compute providers and the execution target
 * (`../../specifications/core/CPV-compute-providers.md`).
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import type {
  ComputeMachine,
  ComputeProvider,
  ComputeProviderInput,
  ComputeProviderTest,
  ExecutionTarget,
  ExecutionTargetState,
  OrphanMachine,
  PriceQuote,
} from "../types/compute";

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

export const destroyComputeMachine = (id: string) =>
  invoke<void>("destroy_compute_machine", { id });

export const listOrphanMachines = () => invoke<OrphanMachine[]>("list_orphan_machines");

export const destroyOrphanMachine = (providerId: string, vendorId: string) =>
  invoke<void>("destroy_orphan_machine", { providerId, vendorId });

export const loadExecutionTarget = () =>
  invoke<ExecutionTargetState>("load_execution_target");

export const saveExecutionTarget = (target: ExecutionTarget) =>
  invoke<ExecutionTargetState>("save_execution_target", { target });
