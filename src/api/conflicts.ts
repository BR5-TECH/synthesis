/** The operations of `CFR-synthesis-conflicts.md`. */
import type { ConflictDecision, ConflictList, ConflictOutcome } from "../types";
import { invoke } from "./invoke";

export const listSynthesisConflicts = () => invoke<ConflictList>("list_synthesis_conflicts");

export const decideSynthesisConflicts = (decisions: ConflictDecision[]) =>
  invoke<ConflictOutcome>("decide_synthesis_conflicts", { decisions });

export const undoSynthesisConflict = (id: string) => invoke<ConflictOutcome>("undo_synthesis_conflict", { id });

export const closeSynthesisConflicts = () => invoke<ConflictList>("close_synthesis_conflicts");

/** One image of a conflict, as a data URL. */
export const readSynthesisConflictImage = (id: string, side: "before" | "in_use" | "waiting") =>
  invoke<string>("read_synthesis_conflict_image", { id, side });
