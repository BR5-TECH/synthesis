// Attachments that mark the comments of an agent group (CMS-comments-storage.md).
// Every name is re-exported from `./comments`.

/** CMS-FR-TUHL: marks a comment as the Synthesis of an agent group. */
export interface SynthesisMark {
  kind: "synthesis";
}

/** CMS-FR-KVDV: one advisor of a round, finished or skipped. */
export interface AdvisorEntry {
  handle: string;
  /** The advisor's role: the title of its agent. Absent where it has none. */
  title?: string;
  state: "finished" | "skipped";
  /** The reason of a skipped entry. */
  reason?: "timed_out" | "failed" | "cancelled";
  /** Its important points. */
  points?: string[];
  /** The key questions it suggests to ask the author. */
  questions?: string[];
}

/** CMS-FR-KVDV: one call of the advisors tool: what Meta asked, and each advisor. */
export interface AdvisorRound {
  /** Empty for a list stored before rounds existed. */
  question: string;
  advisors: AdvisorEntry[];
}

/**
 * CMS-FR-KVDV: the consultations of a Meta turn, one round per call. The
 * backend reads a flat list stored before rounds existed as one round; the
 * flat `advisors` field is kept only for such data.
 */
export interface AdvisorsList {
  kind: "advisors";
  rounds?: AdvisorRound[];
  advisors?: AdvisorEntry[];
}
