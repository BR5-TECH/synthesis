/**
 * Protocol agent backends (`PAB-protocol-agent-backends.md`), as the Protocol
 * backends part of Global settings reads and changes them
 * (`PAS-protocol-agent-settings.md`).
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import type {
  ProtocolBackend,
  ProtocolBackendConfig,
  ProtocolBackendSettings,
} from "../types";

/** PAB-FR-HRAT: every backend, ordered by name. No network request. */
export const listProtocolBackends = () =>
  invoke<ProtocolBackend[]>("list_protocol_backends");

/**
 * PAB-FR-AXLN: verify the config and commit it in one step. A null `id`
 * creates a backend, and `name` is then required. A failed verification
 * stores nothing and rejects with a typed error of PAB-FR-RLOE.
 */
export const verifyProtocolBackend = (
  id: string | null,
  name: string | null,
  config: ProtocolBackendConfig,
) => invoke<ProtocolBackend>("verify_protocol_backend", { id, name, config });

/** PAB-FR-KXGH: change the settings of a backend without a verification. */
export const updateProtocolBackendSettings = (
  id: string,
  settings: ProtocolBackendSettings,
) => invoke<ProtocolBackend>("update_protocol_backend_settings", { id, settings });

/** PAB-FR-LPSA: remove a backend and its secret. Idempotent. */
export const removeProtocolBackend = (id: string) =>
  invoke<ProtocolBackend[]>("remove_protocol_backend", { id });
