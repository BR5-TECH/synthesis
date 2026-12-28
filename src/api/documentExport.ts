/**
 * Document export (`DXP-document-export.md`): the conversion of a DOC artifact
 * and the export requests an agent records.
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import type {
  CalmPicture,
  ExportDefaults,
  ExportFormat,
  ExportOutcome,
  ExportRequest,
  ExportResolution,
  ExportResult,
  ExportSource,
} from "../types";

/**
 * DXP-FR-IEQA: convert the document that `source` names and write it to
 * `destination`. Progress arrives on `"document export progress"` for
 * `exportId` (DXP-FR-LSYA). `calmPictures` holds the print drawing of each
 * CALM source (DXP-FR-VMPP).
 */
export const exportDocument = (request: {
  source: ExportSource;
  format: ExportFormat;
  includeFrontmatter: boolean;
  destination: string;
  exportId: string;
  calmPictures: CalmPicture[];
}) => invoke<ExportResult>("export_document", request);

/** DXP-FR-TQCQ: the CALM sources of the document that `source` names, in order. */
export const listExportCalmSources = (source: ExportSource) =>
  invoke<string[]>("list_export_calm_sources", { source });

/**
 * DXP-FR-LRWR: the format and the destination that the last export of the
 * project gives for the file at `path`, or `null` before the first export. The
 * caller names the project, because the window can show another one by the time
 * an export ends.
 */
export const loadExportPreference = (projectId: string | null, path: string) =>
  invoke<ExportDefaults | null>("load_export_preference", { projectId, path });

/** DXP-FR-HMSM: keep the format and the folder of an export for the next one. */
export const saveExportPreference = (
  projectId: string | null,
  format: ExportFormat,
  destination: string,
) => invoke<void>("save_export_preference", { projectId, format, destination });

/** DXP-FR-BJMV: whether a file is at `destination` now. */
export const checkExportDestination = (projectId: string | null, destination: string) =>
  invoke<boolean>("check_export_destination", { projectId, destination });

/** DXP-FR-NXGQ: one export request. */
export const getExportRequest = (requestId: string) =>
  invoke<ExportRequest>("get_export_request", { requestId });

/** DXP-FR-LHAG: end a pending export request with `outcome`. */
export const resolveExportRequest = (request: {
  requestId: string;
  outcome: ExportOutcome;
  destination?: string;
  error?: string;
}) => invoke<ExportResolution>("resolve_export_request", request);
