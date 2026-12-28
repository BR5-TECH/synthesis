import { invoke } from "@tauri-apps/api/core";
import type { EntityVersions, RestoredVersion, VersionDetail } from "../types";

// --- Versions of an artifact (entity_history.rs) -------------------------

/** HIS-FR-KFYR: the versions of the artifact, newest first. */
export const listVersionsForEntity = (entityId: string) =>
  invoke<EntityVersions>("list_versions_for_entity", { entityId });

/** HIS-FR-04: `compareTo` is `previous`, `current`, or the hash of another version. */
export const loadVersionDetail = (entityId: string, versionHash: string, compareTo: string) =>
  invoke<VersionDetail>("load_version_detail", { entityId, versionHash, compareTo });

/** HIS-FR-06: one new commit with the content of the version. */
export const restoreVersion = (entityId: string, versionHash: string) =>
  invoke<RestoredVersion>("restore_version", { entityId, versionHash });
