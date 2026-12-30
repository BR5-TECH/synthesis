import { describe, expect, it } from "vitest";

import type { BranchUpdate } from "../../types/graduation";
import { branchUpdateSentence } from "./branchUpdates";

const update: BranchUpdate = {
  pass: 1,
  requestedAt: "2026-12-30T10:00:00Z",
  completedAt: "2026-12-30T10:00:05Z",
  sourceBranch: "main",
  targetCommit: "a".repeat(40),
  result: "updated",
  failure: null,
  conflictingPaths: [],
  updatedPaths: 2,
};

describe("the words of a branch update", () => {
  it.each<[string, Partial<BranchUpdate>, string]>([
    ["merged", {}, "Update from main: merged."],
    ["a conflict", { conflictingPaths: ["a.rs"] }, "Update from main: merged, with conflicts."],
    ["nothing new", { result: "up_to_date" }, "Update from main: nothing new."],
    [
      "a known failure",
      { result: "failed", failure: "fetch_timed_out" },
      "Update from main: failed, the fetch took too long.",
    ],
    [
      "a code with no words of its own",
      { result: "failed", failure: "github_unreachable" },
      "Update from main: failed, github_unreachable.",
    ],
    [
      "no source branch",
      { result: "failed", failure: "no_source_branch", sourceBranch: "" },
      "Branch update: failed, the run has no branch to update from.",
    ],
  ])("RTL-FR-BUPD: %s", (_case, over, words) => {
    expect(branchUpdateSentence({ ...update, ...over })).toBe(words);
  });
});
