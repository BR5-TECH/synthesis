/**
 * Where a run worked and what can start there, as pure functions
 * (`../../../specifications/ui/GRU-graduation-runs.md`,
 * `../../../specifications/ui/GSD-graduation-start-dialog.md`).
 */
import { describe, expect, it } from "vitest";

import { makeMergeRun, makePrSummaryRun, makeRun } from "../../test/graduationFixtures";
import { summary } from "../../test/streamFixtures";
import type { GraduationRun, GraduationRunState, TerminalTarget, WorktreeEntry } from "../../types";
import {
  agentCliBlock,
  COPY_GONE,
  followPreselection,
  offersPlaceActions,
  PLACE_READING,
  PLACE_UNREADABLE,
  placeBlocks,
  runAgent,
  runPlaceOf,
  STREAM_REMOVED,
  terminalTargetOf,
  WORKTREE_GONE,
  WORKTREE_NOT_ACTIVE,
  type PlaceFacts,
} from "./runPlace";

const pinned = { worktreePath: "/repo/side", worktreeName: "side", branch: "feature" };

const worktree = (over: Partial<WorktreeEntry> = {}): WorktreeEntry => ({
  path: "/repo/side",
  name: "side",
  branch: "feature",
  headShortHash: "abc1234",
  isDetached: false,
  isActive: true,
  isPrimary: false,
  isMissing: false,
  ...over,
});

const streamRun = () => makeRun("r", "completed", { streamId: "w1", streamName: "editor work" });
const directRun = () =>
  makeRun("r", "completed", { streamId: "", streamName: "", directTarget: pinned });
const onCopyRun = () =>
  makeRun("r", "completed", { streamId: "w1", streamName: "editor work", directTarget: pinned });

describe("runPlace", () => {
  it.each([
    ["a stream run", streamRun(), "stream", { kind: "work_stream", streamId: "w1" }],
    ["a direct run", directRun(), "direct", { kind: "worktree", path: "/repo/side" }],
    ["a direct run on a working copy", onCopyRun(), "direct", { kind: "work_stream", streamId: "w1" }],
    [
      "a pull run with a stream",
      makeMergeRun("m", "completed", { streamId: "w1", directTarget: pinned }),
      "stream",
      { kind: "work_stream", streamId: "w1" },
    ],
    [
      "a pull run with no stream",
      makeMergeRun("m", "completed", { streamId: "", directTarget: pinned }),
      "direct",
      { kind: "worktree", path: "/repo/side" },
    ],
  ])("GRU-FR-GDUL, GRU-FR-DQCQ: the place and terminal target of %s", (_, run, kind, target) => {
    const place = runPlaceOf(run)!;
    expect(place.kind).toBe(kind);
    expect(terminalTargetOf(place)).toEqual(target);
  });

  it.each<[GraduationRunState, boolean]>([
    ["queued", false],
    ["working", false],
    ["reviewing", false],
    ["proving", false],
    ["waiting", true],
    ["completed", true],
    ["blocked", true],
    ["interrupted", true],
    ["awaiting_author", true],
    ["discarded", true],
    ["failed", true],
  ])("GRU-FR-FITU, GRU-FR-MNHF: a run that is %s offers the two buttons: %s", (state, offered) => {
    expect(offersPlaceActions(makeRun("r", state))).toBe(offered);
  });

  it("GRU-FR-MNHF: a PR summary run and a run with no place offer neither", () => {
    expect(offersPlaceActions(makePrSummaryRun("p", "completed"))).toBe(false);
    expect(offersPlaceActions(makeRun("r", "completed", { streamId: "" }))).toBe(false);
  });

  const listed = [summary({ id: "w1" })];
  const gone = [summary({ id: "w1", isMissing: true })];

  it.each<[string, GraduationRun, PlaceFacts, string | null, string | null]>([
    ["a listed stream", streamRun(), { streams: listed, worktrees: "failed" }, null, null],
    ["a removed stream", streamRun(), { streams: [], worktrees: [] }, STREAM_REMOVED, STREAM_REMOVED],
    ["a gone working copy", streamRun(), { streams: gone, worktrees: [] }, COPY_GONE, COPY_GONE],
    ["streams in the read", streamRun(), { streams: "reading", worktrees: [] }, PLACE_READING, PLACE_READING],
    ["streams not read", streamRun(), { streams: "failed", worktrees: [] }, PLACE_UNREADABLE, PLACE_UNREADABLE],
    ["an active worktree", directRun(), { streams: "failed", worktrees: [worktree()] }, null, null],
    ["a worktree that is not active", directRun(), { streams: [], worktrees: [worktree({ isActive: false })] }, WORKTREE_NOT_ACTIVE, null],
    ["a missing worktree", directRun(), { streams: [], worktrees: [worktree({ isMissing: true })] }, WORKTREE_GONE, WORKTREE_GONE],
    ["a removed worktree", directRun(), { streams: [], worktrees: [] }, WORKTREE_GONE, WORKTREE_GONE],
    ["worktrees in the read", directRun(), { streams: [], worktrees: "reading" }, PLACE_READING, PLACE_READING],
    ["a working copy whose stream was removed", onCopyRun(), { streams: [], worktrees: [] }, STREAM_REMOVED, STREAM_REMOVED],
  ])("GRU-FR-ZXHV, GRU-FR-SHQM: %s", (_, run, facts, followUp, terminal) => {
    expect(placeBlocks(runPlaceOf(run)!, facts)).toEqual({ followUp, terminal });
  });

  it.each<[string, Partial<GraduationRun>, string | null, string | null]>([
    ["the work backend", { workBackend: { kind: "cli", vendor: "codex" } }, "codex", null],
    ["the resume reference", { checkpoint: { resume: { vendor: "opencode" } } as never }, "opencode", null],
    [
      "a protocol agent",
      {
        workBackend: { kind: "protocol", backendId: "b", name: "n", protocol: "acp", transport: "stdio" },
      },
      null,
      "This run used a protocol agent, which has no agent CLI.",
    ],
    [
      "the work backend before the resume reference",
      {
        workBackend: { kind: "cli", vendor: "claude_code" },
        checkpoint: { resume: { vendor: "opencode" } } as never,
      },
      "claude_code",
      null,
    ],
    ["no agent", {}, null, "This run records no agent."],
    ["an unknown vendor", { workBackend: { kind: "cli", vendor: "acme" } }, null, "The agent “acme” has no agent CLI."],
  ])("GRU-FR-PWJY, GRU-FR-VWPP: the agent from %s", (_, over, vendor, reason) => {
    expect(runAgent({ ...makeRun("r", "completed"), ...over })).toEqual({ vendor, reason });
  });

  const target = { kind: "work_stream", streamId: "w1" } as const;
  const targets = (available: boolean, vendor: "codex" | "claude_code" = "codex"): TerminalTarget[] => [
    {
      target,
      name: "editor work",
      isActiveWorktree: false,
      busyRunId: null,
      kinds: [
        { kind: "agent_cli", vendor, runsIn: "host", available, reason: available ? undefined : "vendor_unverified" },
      ],
    },
  ];

  it.each([
    ["the target offers the vendor", targets(true), null],
    ["the vendor is not verified", targets(false), "The CLI is not verified"],
    ["the target lists no such vendor", targets(true, "claude_code"), "Codex is not available for this target."],
    ["the target is not listed", [], "The checkout of this run is not a terminal target."],
  ])("GRU-FR-VWPP: %s", (_, list, reason) => {
    expect(agentCliBlock("codex", target, list)).toBe(reason);
  });

  const follows = "This change follows the run “Run r”, which worked in";
  const inStream = `${follows} the work stream “editor work”.`;
  const inWorktree = `${follows} the worktree “side”.`;

  it.each([
    ["queue in the read", "reading", listed, "/repo", null],
    ["run not in the queue", [], listed, "/repo", { choice: null, statement: "The followed run could not be read." }],
    ["queue not read", "failed", listed, "/repo", { choice: null, statement: "The followed run could not be read." }],
    ["streams in the read", [streamRun()], "reading", "/repo", null],
    ["streams in the read for a direct run", [directRun()], "reading", "/repo/side", null],
    ["a stream with no working copy", [streamRun()], gone, "/repo", { choice: null, statement: `${inStream} The working copy of that stream is gone.` }],
    ["a run with no place", [makeRun("r", "completed", { streamId: "" })], listed, "/repo", { choice: null, statement: "The place of the followed run could not be read." }],
    ["listed stream", [streamRun()], listed, "failed", { choice: { destination: "stream", streamId: "w1" }, statement: inStream }],
    ["removed stream", [streamRun()], [], "/repo", { choice: null, statement: `${inStream} That stream was removed.` }],
    ["streams not read", [streamRun()], "failed", "/repo", { choice: null, statement: "The place of the followed run could not be read." }],
    ["worktree in the read", [directRun()], listed, "reading", null],
    ["active worktree", [directRun()], listed, "/repo/side", { choice: { destination: "direct" }, statement: inWorktree }],
    ["other worktree active", [directRun()], listed, "/repo", { choice: null, statement: `${inWorktree} That worktree is not the active worktree.` }],
    ["worktrees not read", [directRun()], listed, "failed", { choice: null, statement: "The place of the followed run could not be read." }],
  ] as const)("GSD-FR-TKIF, GSD-FR-ERPB, GSD-FR-HRBJ: %s", (_, runs, streams, active, expected) => {
    expect(followPreselection("r", runs, streams, active)).toEqual(expected);
  });
});
