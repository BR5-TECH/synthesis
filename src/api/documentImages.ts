/**
 * The images of a document (`DIM-document-images.md`).
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import type { DocumentImage } from "../types";

/** DIM-FR-IIQW: the image that `destination` names in `document`, a path. */
export const readDocumentImage = (document: string | null, destination: string) =>
  invoke<DocumentImage>("read_document_image", { document, destination });
