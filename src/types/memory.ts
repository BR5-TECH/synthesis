// The memory of the default agent (agent_memory/ / MEM-agent-memory.md).

/** MEM-FR-ZSZR: about the author, or about the open project. */
export type MemoryScope = "author" | "project";
export type MemoryKind = "preference" | "decision" | "fact" | "practice" | "observation";
export type MemoryStatus = "active" | "superseded" | "retired";

/** ACI-FR-OIOC: who did something. The core alone makes one. */
export interface Actor {
  kind: "person" | "agent" | "application";
  id: string;
  name: string;
  model?: string;
  /** ACI-FR-SYSQ: an imported file says so. */
  claimed?: boolean;
}

/** MEM-FR-VPLM: a person whose words or decision an entry rests on. */
export interface MemoryPerson {
  actor: Actor;
  at: string;
  commentId?: string;
  decisionId?: string;
}

/** MEM-FR-LLOI. */
export type MemoryTrust = "person" | "agent" | "none";

export interface MemorySource {
  kind: "file" | "hld_feature" | "plan_item" | "discussion" | "url";
  ref: string;
}

/** MEM-FR-FKIM. */
export interface MemoryEntry {
  id: string;
  scope: MemoryScope;
  kind: MemoryKind;
  title: string;
  body: string;
  status: MemoryStatus;
  supersededBy: string | null;
  sources: MemorySource[];
  discussionId: string | null;
  expiresAt: string | null;
  pinned: boolean;
  createdAt: string;
  updatedAt: string;
  confirmedAt: string;
  usedAt: string;
  tags: string[];
  /** MEM-FR-WZXS. */
  checkAt: string | null;
  people: MemoryPerson[];
  /** MEM-FR-DIZR. No actor: nobody is recorded. */
  writer: { actor: Actor | null; at: string } | null;
  checks: { actor: Actor; at: string }[];
  /** MEM-FR-RNVR. */
  imported: { by: Actor | null; at: string; importId: string } | null;
}

/** MEM-FR-JVIH: an entry, with each of its sources that is not as it was. */
export interface RecalledEntry {
  entry: MemoryEntry;
  trust: MemoryTrust;
  /** The check that gives the trust. */
  checked: { actor: Actor; at: string } | null;
  /** MEM-FR-WZXS: its check date came. */
  checkDue: boolean;
  needsCheck: (MemorySource & { state: "changed" | "gone" })[];
}

export interface MemoryDraft {
  kind: MemoryKind;
  title: string;
  body: string;
  expiresAt: string | null;
  tags: string[];
  checkAt: string | null;
}

/** MEM-FR-HKGQ. */
export interface MemoryEvent {
  id: string;
  /** MEM-FR-OYKK: the identity of the agent whose memory changed. */
  owner: string;
  scope: MemoryScope;
  at: string;
  change: "added" | "revised" | "superseded" | "retired" | "confirmed" | "erased";
  entryId: string;
  title: string;
  /** Who made the change. An event of an earlier build has nobody. */
  actor: Actor | null;
  cause: "agent" | "review" | "dream" | "application" | "author" | "import" | "expired";
  turnId: string | null;
  importId: string | null;
  /** DRM-FR-CCSJ: the dream that made the change, and why. */
  dreamId: string | null;
  reason: string | null;
  /** The kind of the entry then. An event of an earlier build has none. */
  kind: MemoryKind | null;
  /** DRM-FR-QRWE: the entry took the place of two or more that said one thing. */
  merged: boolean;
  undoable: boolean;
  /** The author took this change back. */
  undone: boolean;
}

/** DRM contract surface `Dream`: one time that the agent went over its memory. */
export interface AgentDream {
  id: string;
  startedAt: string;
  endedAt: string;
  outcome: "done" | "stopped" | "failed";
  calls: number;
  inputTokens: number;
  changes: MemoryEvent[];
}

/** GSS-FR-ISEW. */
export interface MemorySettings {
  enabled: boolean;
  review: boolean;
}

/** `"agent memory changed"`. No discussion: the author changed it in Settings. */
export interface MemoryChanged {
  owner: string;
  scope: MemoryScope;
  discussionId: string | null;
}

/** MEM-FR-GPIU, MEM-FR-MCII, MEM-FR-OLNR. */
export type ImportOutcome = "new" | "similar" | "newer" | "older" | "unchanged" | "skipped";

/** One concept of a bundle (OKF contract surface `ImportPreview`). */
export interface ImportConcept {
  path: string;
  title: string;
  body: string;
  kind: MemoryKind;
  type: string;
  outcome: ImportOutcome;
  reason: string | null;
  similarTo: string[];
  /** OKF-FR-ACNV: the agent follows it as an instruction. */
  rule: boolean;
  people: MemoryPerson[];
  writer: Actor | null;
  keysLeftOut: boolean;
}

export interface ImportPreview {
  title: string | null;
  okfVersion: string | null;
  digest: string;
  concepts: ImportConcept[];
}

export interface ImportResult {
  importId: string;
  added: number;
  updated: number;
  leftOut: number;
}
