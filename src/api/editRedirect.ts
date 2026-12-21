/**
 * The edit redirect (`ERS-edit-redirect-session.md`).
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import type { EditRedirect, EditRedirectChoice } from "../types";

/** ERS-FR-IABE: the choice of the open project, or null. Reads memory alone. */
export const getEditRedirect = () => invoke<EditRedirect | null>("get_edit_redirect");

/** ERS-FR-QPLG: record a choice; a `new_stream` choice creates the stream. */
export const setEditRedirect = (choice: EditRedirectChoice) =>
  invoke<EditRedirect>("set_edit_redirect", { choice });

/** ERS-FR-NRVB: drop the choice. */
export const clearEditRedirect = () => invoke<void>("clear_edit_redirect");
