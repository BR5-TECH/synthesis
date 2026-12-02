import { describe, expect, it } from "vitest";

import { updateErrorText } from "./updateFromMain";
import { liveUpdateRuns } from "./updateRuns";
import type { GraduationRun } from "../types";

describe("the words of an update from main (NTF-FR-UHHJ)", () => {
  it("NTF-FR-UHHJ: each typed cause of an update is said in words", () => {
    expect(updateErrorText("pull_tips_moved", "main")).toBe(
      "The branch or main moved since the update was shown. Open the update again.",
    );
    expect(updateErrorText("rebase_rewrites_published", "main")).toBe(
      "A rebase would rewrite commits that are already on the remote. Merge keeps them.",
    );
    expect(updateErrorText("branch_is_default", "main")).toContain("main itself");
    expect(updateErrorText("default_ref_missing", "main")).toContain("remote main");
    expect(updateErrorText("unknown_worktree", "main")).toContain("no longer part");
    expect(updateErrorText("worktree_missing", "main")).toContain("gone");
    expect(updateErrorText("branch_belongs_to_work_stream", "main")).toContain("Update stream");
  });

  it("NTF-FR-UHHJ: a pull cause shared with the update speaks of the update", () => {
    expect(updateErrorText("pull_would_overwrite: a.md", "main")).toBe(
      "The update would overwrite uncommitted changes in a.md. Commit or discard them, then update again.",
    );
    expect(updateErrorText("direct graduation active: run-1", "main")).toContain("Update again");
  });
});

describe("the live update runs (UFM-FR-HQAM)", () => {
  const run = (id: string, state: string, source?: string, branch = "f") =>
    ({
      id,
      state,
      merge: { pull: { branch, upstream: "origin/main", source, worktreePath: "/w", strategy: "merge" } },
    }) as unknown as GraduationRun;

  it("UFM-FR-HQAM, WTS-FR-SZBA: only live runs whose source is the default branch count, by branch", () => {
    const runs = liveUpdateRuns([
      run("a", "running", "default_branch", "f"),
      run("b", "running", "upstream", "g"),
      run("c", "running", undefined, "h"),
      run("d", "completed", "default_branch", "i"),
      run("e", "awaiting_author", "default_branch", "j"),
    ]);
    expect([...runs.entries()]).toEqual([
      ["f", "a"],
      ["j", "e"],
    ]);
  });
});
