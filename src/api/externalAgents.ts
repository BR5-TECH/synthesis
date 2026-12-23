/**
 * The connections of external agents (`EXA-external-agent-connections.md`).
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under. Every
 * command refuses with `no_project_open` and `store_failed`.
 */
import { invoke } from "./invoke";
import type { CreatedConnection, ExternalConnections } from "../types";

/** EXA-FR-KSTQ. */
export const listExternalConnections = () =>
  invoke<ExternalConnections>("list_external_connections");

/**
 * EXA-FR-LORZ: make a connection. The answer holds its token, one time. Rejects
 * with `invalid_name`, `duplicate_name`, or `endpoint_unavailable`.
 */
export const createExternalConnection = (name: string) =>
  invoke<CreatedConnection>("create_external_connection", { name });

/** EXA-FR-QSHG: remove a connection. Rejects with `unknown_connection`. */
export const removeExternalConnection = (id: string) =>
  invoke<void>("remove_external_connection", { id });

/** EXA-FR-DONE: keep the port that the endpoint uses now. */
export const saveCurrentExternalPort = () =>
  invoke<ExternalConnections>("save_current_external_port");
