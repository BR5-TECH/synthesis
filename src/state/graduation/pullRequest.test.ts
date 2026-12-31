/**
 * What a stream run says about its pull request, as pure functions
 * (`../../../specifications/core/RPR-run-pull-request.md` RPR-FR-SOHA,
 * RPR-FR-AWLL; `../../../specifications/ui/GRU-graduation-runs.md`
 * GRU-FR-KWNI, GRU-FR-DLMZ, GRU-FR-RSNM, GRU-FR-UUPT;
 * `../../../specifications/ui/GRH-graduation-history.md` GRH-FR-NWBA).
 */
import { describe, expect, it } from "vitest";

import { makeMergeRun, makePrSummaryRun, makeRun } from "../../test/graduationFixtures";
import type { RunPullRequest } from "../../types";
import { actionsFor } from "./runState";
import {
  hasPullRequestEnd,
  pullRequestAfterword,
  pullRequestLine,
  pullRequestNoteReason,
  pullRequestStateWords,
  pushOnlyLine,
  pushOnlyRowLine,
  railPullRequestWords,
  targetBranchLine,
} from "./pullRequest";

const pr = (over: Partial<RunPullRequest> = {}): RunPullRequest => ({
  number: 7,
  url: "https://github.com/acme/app/pull/7",
  state: "open",
  head: "synthesis-work/stream/s",
  base: "main",
  createdAt: "2026-09-06T10:00:00Z",
  stateCheckedAt: "2026-09-06T10:05:00Z",
  ...over,
});

describe("which runs have a pull request end (RPR-FR-SOHA, GRU-FR-UUPT)", () => {
  it("RPR-FR-SOHA: a stream run has one; a run with no stream, a pull run and a PR summary run have none", () => {
    expect(hasPullRequestEnd(makeRun("r1", "completed"))).toBe(true);
    expect(hasPullRequestEnd(makeRun("r1", "completed", { streamId: "" }))).toBe(false);
    expect(hasPullRequestEnd(makeMergeRun("m1", "completed"))).toBe(false);
    expect(hasPullRequestEnd(makePrSummaryRun("p1", "completed"))).toBe(false);
  });

  it("RPR-FR-SOHA: a rework run has none", () => {
    const rework = makeRun("w1", "completed", {
      openspec: { change: "add-x", phase: "rework" },
    } as never);
    expect(hasPullRequestEnd(rework)).toBe(false);
  });
});

describe("the words (GRU-FR-KWNI, GRU-FR-DLMZ, GRU-FR-RSNM, WSS-FR-PXYB)", () => {
  it("GRU-FR-KWNI: the target branch line", () => {
    expect(targetBranchLine("release/2.1")).toBe("Pull request target: release/2.1");
  });

  it("GRU-FR-DLMZ, WSS-FR-PLYQ: each state in words", () => {
    expect(pullRequestStateWords("open")).toBe("open");
    expect(pullRequestStateWords("merged")).toBe("merged");
    expect(pullRequestStateWords("closed")).toBe("closed without a merge");
    expect(pullRequestLine(pr({ state: "closed" }))).toBe("Pull request #7 is closed without a merge");
  });

  it("GRU-FR-MJKP, WSS-FR-PWJM, WSS-FR-KUHU: what happens to the stream", () => {
    expect(pullRequestAfterword("open")).toBeNull();
    expect(pullRequestAfterword("merged")).toBe("The application removes the stream.");
    expect(pullRequestAfterword("closed")).toBe("The stream stays.");
  });

  it("GRU-FR-RSNM, WSS-FR-PXYB: every note reads in words and never as its code", () => {
    const notes = ["no_remote", "not_github", "no_token", "push_failed", "create_failed", "github_app_failed", "archive_refused"] as const;
    const reasons = notes.map(pullRequestNoteReason);
    expect(new Set(reasons).size).toBe(notes.length);
    for (const note of notes) {
      expect(pushOnlyLine(note)).not.toContain(note);
      expect(pushOnlyRowLine(note, "main")).toMatch(/^No pull request to main: /);
      expect(pushOnlyRowLine(note, null)).toMatch(/^No pull request: /);
    }
    expect(pushOnlyLine("no_token")).toBe("No pull request was made: no GitHub token is set.");
  });
});

describe("the rail (GRH-FR-NWBA)", () => {
  it("GRH-FR-NWBA: only a completed or waiting stream run says anything about its pull request", () => {
    expect(railPullRequestWords(makeRun("r1", "waiting", { pullRequest: pr() }))).toBe("Pull request #7 open");
    expect(railPullRequestWords(makeRun("r1", "completed", { pullRequest: pr({ state: "merged" }) }))).toBe(
      "Pull request #7 merged",
    );
    expect(railPullRequestWords(makeRun("r1", "completed", { prNote: "no_token" }))).toBe("No pull request made");
    expect(railPullRequestWords(makeRun("r1", "completed"))).toBeNull();
    expect(railPullRequestWords(makeRun("r1", "working", { pullRequest: pr() }))).toBeNull();
    expect(railPullRequestWords(makeMergeRun("m1", "completed", { pullRequest: pr() }))).toBeNull();
  });
});

describe("the actions (GRU-FR-QHZO, GRU-FR-DSAJ, GRU-FR-UFPW)", () => {
  it("GRU-FR-DSAJ, GRU-FR-HNQE, GRU-FR-KTBD: a held pull request offers Refresh, and Create only where it closed", () => {
    const waiting = makeRun("r1", "waiting", { pullRequest: pr() });
    expect(actionsFor(waiting)).toEqual(["open-task", "refresh-pr", "send-back", "stop-assistance"]);
    expect(actionsFor(makeRun("r1", "completed", { pullRequest: pr({ state: "closed" }) }))).toEqual([
      "open-task",
      "create-pr",
      "refresh-pr",
    ]);
  });

  it("GRU-FR-RSNM, GRU-FR-UFPW: a note offers Create, and a run with neither offers neither", () => {
    expect(actionsFor(makeRun("r1", "completed", { prNote: "push_failed" }))).toEqual(["open-task", "create-pr"]);
    expect(actionsFor(makeRun("r1", "completed"))).toEqual(["open-task"]);
    expect(actionsFor(makeRun("r1", "working", { prNote: "push_failed" }))).not.toContain("create-pr");
  });
});
