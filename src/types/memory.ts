// The memory of the default agent (agent_memory/ / MEM-agent-memory.md).

/** MEM-FR-ZSZR: about the author, or about the open project. */
export type MemoryScope = "author" | "project";
export type MemoryKind = "preference" | "decision" | "fact";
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
  cause: "agent" | "review" | "author" | "expired";
  turnId: string | null;
  undoable: boolean;
  /** The author took this change back. */
  undone: boolean;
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
