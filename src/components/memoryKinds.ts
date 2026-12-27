/** MEM-FR-MWCW: the kinds of a memory entry, as the author reads them. */
import type { MemoryKind } from "../types";

export const MEMORY_KINDS: Record<MemoryKind, string> = {
  preference: "Preference",
  decision: "Decision",
  fact: "Fact",
  practice: "Practice",
  observation: "Observation",
};
