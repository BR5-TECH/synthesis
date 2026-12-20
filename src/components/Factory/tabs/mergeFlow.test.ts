/**
 * The write path of the merge decision (`MGD-merge-decision.md` MGD-FR-EZCM,
 * MGD-FR-ANGW, MGD-FR-MSOM; `MBW-main-branch-write.md` MBW-FR-JVRV,
 * MBW-FR-UWLE).
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));

import { resetLogBufferForTest } from "../../../logging";
import { currentMainBranchWrite, settleMainBranchWrite, WRITE_CANCELLED } from "../../../state/mainBranchWrite";
import { mainGuard, scriptedReads, unconfirmedRefusal } from "../../../test/mainBranchWriteFixtures";
import { asWriteRefusal, mergeWithConfirmations, publishWithConfirmation, refusalWrites } from "./mergeFlow";

let mergeAnswers: (() => Promise<unknown>)[];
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

/** FOR-FR-UXLQ / FOR-FR-CIIC: the typed refusal carries the guard and the writes of the merge. */
const refusal = (repository?: string) => ({
  code: "main_branch_write_unconfirmed",
  message: "The write to a main branch is not confirmed.",
  guard: mainGuard(repository ? { repository } : {}),
  writes: [
    { repository: repository ?? "", branch: "main", files: 2, state: "pending", reason: null },
    { repository: "", branch: "main", files: 1, state: "pending", reason: null },
  ],
});

beforeEach(() => {
  resetLogBufferForTest();
  mergeAnswers = [];
  publishAnswers = [];
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "merge_factory_task") return (mergeAnswers.shift() ?? (() => Promise.resolve({ result: "merged", commit: "abc" })))();
    if (cmd === "publish_proof") return (publishAnswers.shift() ?? (() => Promise.resolve({ url: "https://x.github.io/proofs/r1.html" })))();
    return Promise.reject(new Error(`unexpected ${cmd}`));
  });
});

describe("the merge write path", () => {
  it("MGD-FR-EZCM, MGD-FR-ANGW: an unconfirmed base branch asks first; after the confirm the merge is invoked once", async () => {
    scriptedReads(mainGuard());
    const run = mergeWithConfirmations("t1", "commit", [{ branch: "main" }]);
    expect(await answer(true)).toBe("main");
    expect(await run).toEqual({ result: "merged", commit: "abc" });
    expect(calls("merge_factory_task")).toEqual([{ itemId: "t1", publication: "commit" }]);
  });

  it("MGD-FR-EZCM: a confirmed base branch asks nothing", async () => {
    scriptedReads(mainGuard({ confirmed: true }));
    expect(await mergeWithConfirmations("t1", "uncommitted", [{ branch: "main" }])).toEqual({ result: "merged", commit: "abc" });
    expect(currentMainBranchWrite()).toBeNull();
    expect(calls("merge_factory_task")).toEqual([{ itemId: "t1", publication: "uncommitted" }]);
  });

  it("MBW-FR-JVRV, MGD-FR-ANGW: each main branch that is not confirmed asks, one after the other, before the merge writes", async () => {
    scriptedReads(mainGuard({ confirmed: true }));
    mergeAnswers = [() => Promise.reject(refusal("vendor/kit"))];
    const run = mergeWithConfirmations("t1", "commit", [{ branch: "main" }]);
    expect(await answer(true)).toBe("vendor/kit");
    expect(await run).toEqual({ result: "merged", commit: "abc" });
    expect(calls("merge_factory_task")).toHaveLength(2);
  });

  it("MBW-FR-JVRV: the known writes ask in the order of the merge, the submodule first", async () => {
    scriptedReads(mainGuard());
    const run = mergeWithConfirmations("t1", "commit", [{ branch: "main", repository: "vendor/kit" }, { branch: "main" }]);
    await vi.waitFor(() => expect(currentMainBranchWrite()?.guard).toBeTruthy());
    settleMainBranchWrite(true);
    expect(await answer(true)).toBe("main");
    await run;
    expect(calls("merge_factory_task")).toHaveLength(1);
  });

  it("MBW-FR-UWLE: Cancel at a later confirmation writes nothing, also after an earlier confirm", async () => {
    scriptedReads(mainGuard());
    mergeAnswers = [() => Promise.reject(refusal("vendor/kit"))];
    const run = mergeWithConfirmations("t1", "commit", [{ branch: "main" }]);
    expect(await answer(true)).toBe("main");
    expect(await answer(false)).toBe("vendor/kit");
    expect(await run).toBe(WRITE_CANCELLED);
    // The one call was refused before its first write (GSM-FR-CVLN); no second call follows.
    expect(calls("merge_factory_task")).toHaveLength(1);
  });

  it("MBW-FR-UWLE: Cancel at the first confirmation invokes no merge", async () => {
    scriptedReads(mainGuard());
    const run = mergeWithConfirmations("t1", "commit", [{ branch: "main" }]);
    await answer(false);
    expect(await run).toBe(WRITE_CANCELLED);
    expect(calls("merge_factory_task")).toEqual([]);
  });

  it("FOR-FR-UXLQ, MBW-FR-YSMC, MGD-FR-XSUG: the guard comes from the guard field of the refusal, not from its message, and the writes reach the surface", async () => {
    scriptedReads(mainGuard({ confirmed: true }));
    // The message holds no guard: only the `guard` field names the submodule.
    mergeAnswers = [() => Promise.reject(refusal("vendor/kit"))];
    const seen: unknown[] = [];
    const run = mergeWithConfirmations("t1", "commit", [{ branch: "main" }], (w) => seen.push(w));
    expect(await answer(true)).toBe("vendor/kit");
    expect(await run).toEqual({ result: "merged", commit: "abc" });
    expect(seen).toEqual([refusal("vendor/kit").writes]);
  });

  it("MBW-FR-YSMC: a second refusal for the confirmed branch ends the merge with the typed refusal of the backend", async () => {
    scriptedReads(mainGuard({ confirmed: true }));
    mergeAnswers = [() => Promise.reject(refusal("vendor/kit")), () => Promise.reject(refusal("vendor/kit"))];
    const run = mergeWithConfirmations("t1", "commit", [{ branch: "main" }]);
    expect(await answer(true)).toBe("vendor/kit");
    await expect(run).rejects.toEqual(refusal("vendor/kit"));
    expect(calls("merge_factory_task")).toHaveLength(2);
  });

  it("FOR-FR-CIIC: the writes of a refusal are read from the typed refusal, and a refusal with none gives null", () => {
    const writes = refusal().writes;
    expect(refusalWrites({ code: "merge_failed", message: "x", writes })).toEqual(writes);
    expect(refusalWrites(asWriteRefusal(refusal()))).toEqual(writes);
    expect(refusalWrites({ code: "stale_plan", message: "x" })).toBeNull();
    expect(refusalWrites(null)).toBeNull();
  });

  it("MGD-FR-ANGW: another refusal passes through as a refusal", async () => {
    scriptedReads(mainGuard({ confirmed: true }));
    mergeAnswers = [() => Promise.reject({ code: "running", message: "The item does not wait for a merge." })];
    await expect(mergeWithConfirmations("t1", "commit", [{ branch: "main" }])).rejects.toEqual({ code: "running", message: "The item does not wait for a merge." });
    expect(asWriteRefusal({ code: "running" })).toEqual({ code: "running" });
  });

  it("MGD-FR-MSOM: the publish asks for the Pages branch that the refusal names, and then publishes", async () => {
    scriptedReads(mainGuard({ isMain: false }));
    publishAnswers = [() => Promise.reject(unconfirmedRefusal(mainGuard({ branch: "gh-pages", isDefault: false, protection: "protected" })))];
    const run = publishWithConfirmation("r1");
    expect(await answer(true)).toBe("gh-pages");
    expect(await run).toEqual({ url: "https://x.github.io/proofs/r1.html" });
    expect(calls("publish_proof")).toEqual([{ runId: "r1" }, { runId: "r1" }]);
  });
});
