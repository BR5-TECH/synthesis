// Delegated work (`../../specifications/core/DLG-agent-delegation.md`): the
// records that the delegation card shows, and the delegation settings.

export type DelegationTaskState =
  | "queued"
  | "working"
  | "done"
  | "failed"
  | "cancelled"
  | "interrupted"
  | "awaiting_approval"
  | "input_required"
  | "refused";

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
  /** RDG-FR-IYBD: the remote part of a task for a remote agent. */
  remote?: RemoteTask | null;
}

/** RDG-FR-BIVT: one message to a remote agent. */
export interface RemoteMessage {
  brief: string;
  files: { path: string; size: number }[];
  approval: "not_needed" | "waiting" | "approved" | "refused";
  sentAt: string | null;
}

/** RDG-FR-PIKV: one returned file. `host` names a file that is not fetched yet. */
export interface RemoteFile {
  id: string;
  name: string;
  mediaType: string;
  size: number | null;
  host: string | null;
}

export interface RemoteTask {
  addressId: string;
  agentKey: string;
  agentName: string;
  /** The origin of the remote agent. */
  destination: string;
  messages: RemoteMessage[];
  background: boolean;
  question: string | null;
  cause: string | null;
  /** Text of the remote agent about a failure. Untrusted data. */
  detail: string | null;
  files: RemoteFile[];
  /** RDG-FR-ODDD: the returned files that are not kept, by reason. */
  notKept: { tooLarge: number; unreadable: number; overLimit: number };
}

/** RDG-FR-AKXF: the payload of `remote-job-attention`. */
export interface RemoteJobAttention {
  kind: "settled" | "approval";
  discussionId: string;
  target: import("./comments").DiscussionTarget | null;
  delegationId: string;
  taskId: string;
  agentName: string;
  state: DelegationTaskState;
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
