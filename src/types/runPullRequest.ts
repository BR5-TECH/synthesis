/**
 * The pull request of an implementation run
 * (`../../specifications/core/RPR-run-pull-request.md`).
 */

/** RPR-FR-AWLL: the state of a run's pull request. `closed` is closed with no merge. */
export type RunPullRequestState = "open" | "merged" | "closed";

/** RPR-FR-AWLL: the pull request a run ended in. */
export interface RunPullRequest {
  number: number;
  url: string;
  state: RunPullRequestState;
  head: string;
  base: string;
  /** RFC 3339 UTC. */
  createdAt: string;
  /** RFC 3339 UTC: when the state was last read. */
  stateCheckedAt: string;
}

/** RPR contract: why a completed run made no pull request. A typed code, never free text. */
export type PullRequestNote =
  | "no_remote"
  | "not_github"
  | "no_token"
  | "push_failed"
  | "create_failed"
  | "github_app_failed"
  | "archive_refused";

/** RPR-FR-INSP: what `get_run_pull_request`, `refresh_run_pull_request` and `create_run_pull_request` answer. */
export interface RunPullRequestStatus {
  /** RPR-FR-SRXY: recorded once, when the run was enqueued. */
  targetBranch: string;
  pullRequest: RunPullRequest | null;
  prNote: PullRequestNote | null;
}

/** RPR-FR-GXVM: what `refresh_stream_pull_requests` answers. */
export interface StreamPullRequestRefresh {
  /** How many pull request states could not be read. */
  unread: number;
}
