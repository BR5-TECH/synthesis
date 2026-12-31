/** The notification of a job of a remote agent (`NTF-notifications.md`). */
import { describe, expect, it } from "vitest";

import type { RemoteJobAttention } from "../types";
import { parseAddress } from "./notificationAddress";
import { remoteJobRaise } from "./remoteJobNotices";

const attention = (over: Partial<RemoteJobAttention>): RemoteJobAttention => ({
  kind: "settled",
  discussionId: "d1",
  target: null,
  delegationId: "g1",
  taskId: "t1",
  agentName: "Reporter",
  state: "done",
  ...over,
});

describe("remoteJobRaise", () => {
  it.each([
    ["approval", "awaiting_approval", "Warn", "Reporter waits for your approval"],
    ["settled", "failed", "Error", "The job of Reporter failed"],
    ["settled", "input_required", "Info", "Reporter asks for more input"],
    ["settled", "done", "Info", "The job of Reporter has ended"],
  ] as const)("NTF-FR-LBYK: %s %s raises %s", (kind, state, level, title) => {
    const raise = remoteJobRaise(attention({ kind, state }), "/p", "/w");
    expect([raise.level, raise.title, raise.key]).toEqual([level, title, "remote-job:g1:t1"]);
    expect(parseAddress(raise.address)?.target).toEqual({
      kind: "discussion",
      discussionId: "d1",
    });
  });
});
