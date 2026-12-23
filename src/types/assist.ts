/**
 * Assisted work of a run, as the backend serialises it
 * (`../../specifications/core/AWK-assisted-work.md`).
 */

/** AWK-FR-DZHY: why a run waits. */
export type AssistWaitReason =
  | "creating_pull_request"
  | "waits_for_agent"
  | "agent_fixing_check"
  | "agent_fixing_conflict"
  | "agent_updating_branch"
  | "check_failed"
  | "has_conflict"
  | "changes_requested"
  | "check_needs_author"
  | "checks_unreadable"
  | "branch_behind"
  | "waits_for_checks"
  | "waits_for_review"
  | "waits_for_merge";

/** AWK-FR-BVSO: whether assistance works on a run. */
export type AssistMode = "on" | "off" | "stopped" | "unavailable";

/** AWK-FR-BVSO: the last thing that assistance did. */
export type AssistActionKind =
  | "attempt_started"
  | "pushed"
  | "push_refused"
  | "no_change"
  | "branch_updated"
  | "author_pushed"
  | "stopped"
  | "postponed";

/** AWK-FR-JXCD: what asks the agent for work. */
export type AssistTriggerKind = "failed_check" | "conflict" | "base_moved";

/** AWK-FR-YBNV: why a run of assisted work rests for the author. */
export type AssistRestReason =
  | "assist_attempt_limit"
  | "assist_repeated_failure"
  | "assist_stream_dirty";

/** AWK-FR-BVSO: `assist` of a run. */
export interface RunAssist {
  attemptsUsed: number;
  attemptLimit: number;
  mode: AssistMode;
  waitReason: AssistWaitReason | null;
  lastAction: { kind: AssistActionKind; at: string } | null;
  stopped: boolean;
  /** The attempt that runs or waits for its dispatch. */
  attempt?: { triggers: { kind: AssistTriggerKind }[] } | null;
}

/** AWK-FR-KRNE: the answer of `get_assisted_work_availability`. */
export interface AssistedWorkAvailability {
  reason: "no_github_token" | "no_agent" | null;
}
