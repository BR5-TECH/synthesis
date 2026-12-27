/**
 * The Factory intake (`FIN-factory-intake.md`).
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import type { IntakeRequest } from "../types/intake";

/** FIN-FR-GFYT: `"get intake request (request_id)"`. */
export const getIntakeRequest = (requestId: string) => invoke<IntakeRequest>("get_intake_request", { requestId });
