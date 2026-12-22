/**
 * The write path of the merge decision tab (`MGD-merge-decision.md`
 * MGD-FR-MSOM; `MBW-main-branch-write.md` MBW-FR-YSMC). The tab merges nothing.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));

import { resetLogBufferForTest } from "../../../logging";
import { currentMainBranchWrite, settleMainBranchWrite } from "../../../state/mainBranchWrite";
import { mainGuard, scriptedReads, unconfirmedRefusal } from "../../../test/mainBranchWriteFixtures";
import { asWriteRefusal, publishWithConfirmation } from "./mergeFlow";

let publishAnswers: (() => Promise<unknown>)[];

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);

/** Wait for the confirmation request that the flow opens, and answer it. */
async function answer(confirmed: boolean): Promise<string | null> {
  await vi.waitFor(() => expect(currentMainBranchWrite()).not.toBeNull());
  const request = currentMainBranchWrite();
  const named = request?.guard?.repository ?? request?.branch ?? null;
  settleMainBranchWrite(confirmed);
  return named;
}

beforeEach(() => {
  resetLogBufferForTest();
  publishAnswers = [];
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "publish_proof") return (publishAnswers.shift() ?? (() => Promise.resolve({ url: "https://x.github.io/proofs/r1.html" })))();
    return Promise.reject(new Error(`unexpected ${cmd}`));
  });
});

describe("the merge decision write path", () => {
  it("MGD-FR-MSOM: the publish asks for the Pages branch that the refusal names, and then publishes", async () => {
    scriptedReads(mainGuard({ isMain: false }));
    publishAnswers = [() => Promise.reject(unconfirmedRefusal(mainGuard({ branch: "gh-pages", isDefault: false, protection: "protected" })))];
    const run = publishWithConfirmation("r1");
    expect(await answer(true)).toBe("gh-pages");
    expect(await run).toEqual({ url: "https://x.github.io/proofs/r1.html" });
    expect(calls("publish_proof")).toEqual([{ runId: "r1" }, { runId: "r1" }]);
  });

  it("MBW-FR-YSMC: a refusal other than the unconfirmed write passes through as it is", async () => {
    publishAnswers = [() => Promise.reject({ code: "proof_missing", message: "The run has no proof." })];
    await expect(publishWithConfirmation("r1")).rejects.toEqual({ code: "proof_missing", message: "The run has no proof." });
    expect(asWriteRefusal({ code: "running" })).toEqual({ code: "running" });
  });
});
