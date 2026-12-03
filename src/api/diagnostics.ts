/** The Diagnostics command (`../../specifications/core/DGC-diagnostics-checks.md`). */
import { invoke } from "./invoke";
import type { DiagnosticSection } from "../types";

/** DGC-FR-VDFD: runs every check and gives one section for each. */
export const runDiagnostics = () => invoke<DiagnosticSection[]>("run_diagnostics");
