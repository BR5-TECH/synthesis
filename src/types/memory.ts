// The memory of the default agent (agent_memory/ / MEM-agent-memory.md).

/** MEM-FR-ZSZR: about the author, or about the open project. */
export type MemoryScope = "author" | "project";
export type MemoryKind = "preference" | "decision" | "fact" | "practice" | "observation";
export type MemoryStatus = "active" | "superseded" | "retired";

export interface MemorySource {
  kind: "file" | "hld_feature" | "plan_item" | "discussion";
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
}

/** MEM-FR-JVIH: an entry, with each of its sources that is not as it was. */
export interface RecalledEntry {
  entry: MemoryEntry;
  needsCheck: (MemorySource & { state: "changed" | "gone" })[];
}

export interface MemoryDraft {
  kind: MemoryKind;
  title: string;
  body: string;
  expiresAt: string | null;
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
  cause: "agent" | "review" | "dream" | "application" | "author" | "expired";
  turnId: string | null;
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
