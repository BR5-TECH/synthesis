import { describe, expect, it } from "vitest";

import { summary } from "../../test/streamFixtures";
import { baseGapWords, rowBadge, shortBranch, waitingRunCount } from "./rowWords";

const healthy = {
  missing: false,
  branchMissing: false,
  updating: false,
  held: false,
  stopped: undefined,
};

describe("the badge of a stream row", () => {
  it.each([
    ["nothing", {}, undefined],
    ["missing", { missing: true }, "Missing"],
    ["updating", { updating: true }, "Updating"],
    ["held", { held: true }, "Busy"],
    ["escalated", { stopped: "escalated" }, "Asks you"],
    ["conflicted", { stopped: "conflicted" }, "Update stopped"],
    ["branch gone", { branchMissing: true }, "Branch gone"],
    ["missing and held", { missing: true, held: true }, "Missing"],
    ["missing and updating", { missing: true, updating: true }, "Missing"],
    ["held and branch gone", { held: true, branchMissing: true }, "Busy"],
    ["stopped and branch gone", { stopped: "failed", branchMissing: true }, "Update stopped"],
  ])("WSS-FR-SJKS: a row that is %s shows one badge", (_state, over, text) => {
    expect(rowBadge({ ...healthy, ...over })?.text).toBe(text);
  });
});

describe("the facts line of a stream row", () => {
  it.each([
    [0, 0, "9f2c1ab", "up to date with main"],
    [4, 0, "9f2c1ab", "4 ahead of main"],
    [0, 5, "9f2c1ab", "5 behind main"],
    [1, 3, "9f2c1ab", "1 ahead, 3 behind main"],
    [0, 0, "", "cannot be compared with main"],
  ])("WSS-FR-FUHC: %i ahead and %i behind of the tip '%s' reads %s", (aheadOfBase, behindBase, baseTipRevision, words) => {
    expect(baseGapWords(summary({}, { aheadOfBase, behindBase, baseTipRevision }))).toBe(words);
  });

  it.each([
    ["synthesis-work/stream/editor-work", "…/stream/editor-work"],
    ["trunk", "trunk"],
  ])("WSS-FR-SJKS: the short form of %s is %s", (branch, short) => {
    expect(shortBranch(branch)).toBe(short);
  });

  it.each([
    [null, 2, 2],
    ["g7", 1, 0],
    ["g7", 3, 2],
    ["g7", 0, 0],
  ])("WSS-FR-FUHC: with the holder %s and %i runs that are not terminal, %i wait", (busyRunId, queuedRunCount, waiting) => {
    expect(waitingRunCount(summary({ busyRunId }, { queuedRunCount }))).toBe(waiting);
  });
});
