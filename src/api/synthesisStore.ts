/**
 * The `synthesis` branch store (`SSC-synthesis-status-chrome.md`): the status
 * the top chrome shows, the retry of the push, and the start of the migration.
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under. Each
 * command answers with the status as it stands.
 */
import { invoke } from "./invoke";
import type { SynthesisStatus } from "../types";

/** SSC-FR-HYVR: the status of the migration and of the push. */
export const getSynthesisStatus = () =>
  invoke<SynthesisStatus>("get_synthesis_status");

/** SSC-FR-BOHS: start one sync attempt now. */
export const retrySynthesisSync = () =>
  invoke<SynthesisStatus>("retry_synthesis_sync");

/** SSC-FR-TUEC: start the migration, or resume it after a blocker. */
export const startSynthesisMigration = () =>
  invoke<SynthesisStatus>("start_synthesis_migration");

/** SSC-FR-YVOA: make the local branch that removes the old copies. */
export const removeOldSynthesisCopies = () =>
  invoke<SynthesisStatus>("remove_old_synthesis_copies");

/** SSC-FR-BDZN: share every draft that is only on this machine. */
export const shareDrafts = () => invoke<SynthesisStatus>("share_drafts");
