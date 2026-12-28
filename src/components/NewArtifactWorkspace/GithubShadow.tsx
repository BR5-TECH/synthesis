/**
 * What the New Artifact tab adds for a GitHub-shadow task
 * (`NAW-new-artifact.md` NAW-FR-UEWC, NAW-FR-AXFQ, NAW-FR-BCHZ): the banner that
 * says why the prompt cannot be edited, the tag that names the issue and opens
 * it, and the reasons the disabled actions state.
 */
import { useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import { githubPollingErrorMessage, refusalCode } from "../../state/githubPolling";
import type { GithubIssueLink } from "../../types";
import { Icon } from "../icons";

/** NAW-FR-AXFQ: why each action other than Graduate is disabled. */
export const SHADOW_DISCUSS_REASON =
  "This change mirrors a GitHub issue, so it cannot be discussed here";
export const SHADOW_PUBLISH_REASON =
  "This change already mirrors a GitHub issue, so it cannot be published";
export const SHADOW_ARCHIVE_REASON =
  "This change mirrors a GitHub issue, so it cannot be archived or restored";

const issueLabel = (issue: GithubIssueLink) =>
  `${issue.repositoryOwner}/${issue.repositoryName}#${issue.issueNumber}`;

/** NAW-FR-UEWC: the banner, in words. */
export function GithubShadowBanner({ issue }: { issue: GithubIssueLink | null }) {
  return (
    <div
      className="task-workspace__locked t-ui-xs"
      role="note"
      data-testid="task-github-shadow-banner"
    >
      This change mirrors the GitHub issue
      {issue ? ` ${issueLabel(issue)}` : ""} and cannot be edited. Implement it
      to start work on the issue.
    </div>
  );
}

/**
 * NAW-FR-BCHZ: the tag naming the repository and the issue number. Activating
 * it opens the issue in the default browser through the publication
 * operation, which admits a shadow task's issue URL.
 */
export function GithubShadowTag({
  taskId,
  issue,
}: {
  taskId: string;
  issue: GithubIssueLink;
}) {
  const [error, setError] = useState<string | null>(null);
  const open = () => {
    setError(null);
    api.openPublicationIssue(taskId, issue.issueUrl).catch((e) => {
      logWarn(["frontend"], "shadow task issue could not be opened", {
        taskId,
        code: refusalCode(e),
      });
      setError(githubPollingErrorMessage(e));
    });
  };
  return (
    <>
      <button
        type="button"
        className="task-workspace__graduation t-ui-xs"
        data-testid="task-github-shadow-tag"
        title={`Open GitHub issue ${issueLabel(issue)}`}
        aria-label={`Open GitHub issue ${issueLabel(issue)}`}
        onClick={open}
      >
        <Icon.GitPull size={11} /> {issueLabel(issue)}
      </button>
      {error && (
        <span className="t-ui-xs task-workspace__name-error" role="alert">
          {error}
        </span>
      )}
    </>
  );
}
