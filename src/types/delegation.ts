// Delegated work (`../../specifications/core/DLG-agent-delegation.md`): the
// records that the delegation card shows, and the delegation settings.

export type DelegationTaskState =
  | "queued"
  | "working"
  | "done"
  | "failed"
  | "cancelled"
  | "interrupted";

export type DelegationFailure =
  | "timed_out"
  | "agent_unavailable"
  | "empty_reply"
  | "model_failed";

export interface DelegatedToolCall {
  id: string;
  tool: string;
  state: "running" | "done" | "failed";
  keyInput: string | null;
}

export interface DelegatedTask {
  id: string;
  /** The nickname of the sub-agent. */
  agent: string;
  title: string;
  state: DelegationTaskState;
  startedAt: string | null;
  endedAt: string | null;
  failure: DelegationFailure | null;
  toolCalls: DelegatedToolCall[];
  result: string | null;
}

/** DLG-FR-OTTI: one call of `delegate_tasks`. */
export interface Delegation {
  id: string;
  discussionId: string;
  turnId: string;
  /** The nickname of the delegating agent. */
  coordinator: string;
  createdAt: string;
  tasks: DelegatedTask[];
}

/** PSS-FR-RBDQ: the time limit of one delegated task, in seconds. */
export interface DelegationSettings {
  timeLimitSecs: number;
}
