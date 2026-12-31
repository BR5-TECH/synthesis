/**
 * The notification of a job of a remote agent (`NTF-notifications.md`
 * NTF-FR-LBYK). `../hooks/useAppNotifications.ts` raises it, and it opens the
 * discussion of the job.
 */
import type { RemoteJobAttention } from "../types";
import { mintAddress } from "./notificationAddress";
import type { Raise } from "./notifications";

function words({ kind, state, agentName }: RemoteJobAttention) {
  if (kind === "approval") {
    return {
      level: "Warn" as const,
      title: `${agentName} waits for your approval`,
      body: "Nothing is sent until you approve the message.",
    };
  }
  if (state === "failed") {
    return {
      level: "Error" as const,
      title: `The job of ${agentName} failed`,
      body: "Open the discussion to see the cause.",
    };
  }
  return {
    level: "Info" as const,
    title:
      state === "input_required"
        ? `${agentName} asks for more input`
        : `The job of ${agentName} has ended`,
    body: "Open the discussion to see it.",
  };
}

export function remoteJobRaise(
  attention: RemoteJobAttention,
  projectKey: string,
  worktree: string,
): Raise {
  return {
    key: `remote-job:${attention.delegationId}:${attention.taskId}`,
    ...words(attention),
    address: mintAddress(projectKey, worktree, {
      kind: "discussion",
      discussionId: attention.discussionId,
    }),
  };
}
