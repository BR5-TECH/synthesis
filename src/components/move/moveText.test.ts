import { describe, expect, it } from "vitest";

import type { MoveBlocker, MoveBlockerKind, MoveCheck, ProjectMove } from "../../types";
import { shareOf, stepsOf, vmShare, vmSteps } from "./MoveParts";
import { blockerText, differsText, goesText, leftRow, sizeText, staysText } from "./moveText";

const check = (over: Partial<MoveCheck> = {}): MoveCheck => ({
  blockers: [],
  goes: { branches: 1, drafts: 0, streams: 0, runs: 0 },
  stays: [],
  ...over,
});

describe("what goes and what stays", () => {
  it("MPU-FR-HLRZ: counts what goes, and names what stays", () => {
    expect(goesText(check())).toBe("1 branch, 0 drafts, and discussions");
    expect(goesText(check({ goes: { branches: 4, drafts: 12, streams: 3, runs: 7 } }))).toBe(
      "4 branches, 12 drafts, discussions, 3 work streams, and the run history",
    );
    expect(staysText(check())).toBe("Nothing");
    const stays: MoveCheck["stays"] = [
      { kind: "ignored", names: [".env", "dist", "a", "b"] },
      { kind: "stash", count: 1 },
      { kind: "other_worktree", count: 2 },
    ];
    expect(staysText(check({ stays }))).toBe(
      "Files that Git ignores (.env, dist, a), 1 stash, and uncommitted files of 2 other worktrees",
    );
  });
});

describe("what stops the move", () => {
  it.each<[MoveBlockerKind, Partial<MoveBlocker>, string, string]>([
    ["run", { title: "Rate limits" }, "Run “Rate limits” did not end", "Open run"],
    ["run_waits", { title: "Login" }, "Run “Login” waits for your answer", "Answer"],
    ["turn", { count: 2 }, "2 agents or Git operations work now", ""],
    ["factory", {}, "The Factory is on", "Pause"],
    ["machine", { count: 1 }, "1 machine for runs holds work of this project", ""],
    ["uncommitted", { count: 5 }, "5 files are not committed", "Commit…"],
    // The Commits panel shows the active worktree alone.
    ["uncommitted", { count: 1, title: "Login" }, "1 file is not committed", ""],
    ["git_operation", {}, "A merge or a rebase is not complete", ""],
    ["drafts_conflict", {}, "The drafts have a merge conflict", ""],
    ["drafts_migration", {}, "The drafts are not on their branch yet", ""],
    ["not_git", {}, "The project is in no Git repository", ""],
    ["no_commit", {}, "The repository has no commit", ""],
  ])("MPU-FR-IZDQ: %s %j", (kind, more, title, button) => {
    const text = blockerText({ kind, ...more });
    expect([text.title, text.button]).toEqual([title, button]);
    expect(text.note).not.toBe("");
  });
});

describe("the steps", () => {
  const move = (over: Partial<ProjectMove>): ProjectMove => ({
    project: "/p",
    to: "b01d",
    step: "code",
    waits: false,
    ...over,
  });

  it("MPU-FR-QAXE, MPU-FR-YLXG: the bytes of the step in progress, and a lost connection", () => {
    const now = move({ done: 184_000_000, total: 412_000_000, records: 38_000_000 });
    const shown = stepsOf(now, "Build box");
    expect(shown.map(({ state }) => state)).toEqual(["done", "done", "now", "wait", "wait"]);
    expect(shown.map(({ detail }) => detail)).toEqual([
      undefined,
      undefined,
      "184 MB of 412 MB",
      "38 MB",
      undefined,
    ]);
    expect(stepsOf({ ...now, waits: true }, "Build box")[2].state).toBe("away");
  });

  it("MPU-FR-QAXE: the bar never goes back, also with a new VM", () => {
    const moves = [
      move({ step: "connect" }),
      move({ step: "check" }),
      move({ done: 0, total: 9 }),
      move({ done: 9, total: 9 }),
      move({ step: "records", done: 0, total: 9 }),
      move({ step: "records", done: 9, total: 9 }),
      move({ step: "open" }),
    ];
    const vm = { provider: "Cloud", size: "8 CPUs", step: null };
    const alone = moves.map(shareOf);
    const withVm = [
      ...(["create", "set_up", "settings"] as const).map((step) => vmShare({ ...vm, step }, null)),
      ...moves.map((one) => vmShare(vm, one)),
    ];
    for (const shares of [alone, withVm]) {
      expect(shares).toEqual([...shares].sort((a, b) => a - b));
      expect(shares[shares.length - 1]).toBeLessThanOrEqual(1);
    }
  });

  it("MPU-FR-QAXE, RNU-FR-QILF: a new VM adds its steps, and with no project it has these alone", () => {
    const vm = { provider: "Cloud", size: "8 CPUs, 32 GB", step: "set_up" as const, detail: "Installing Docker" };
    const states = (list: ReturnType<typeof vmSteps>) => list.map(({ key, state }) => `${key} ${state}`);
    expect(states(vmSteps(vm, null, "acme-vm"))).toEqual([
      "check done",
      "create done",
      "set_up now",
      "settings wait",
      "code wait",
      "records wait",
      "open wait",
    ]);
    expect(states(vmSteps({ ...vm, step: null }, move({ step: "connect" }), "acme-vm"))[4]).toBe("code now");
    expect(states(vmSteps(vm, null, null))).toEqual(["create done", "set_up now", "settings wait"]);
  });

  it.each([
    [999, "999 bytes"],
    [38_400_000, "38 MB"],
    [1_250_000_000, "1.3 GB"],
  ])("%i bytes are %s", (bytes, text) => expect(sizeText(bytes)).toBe(text));
});

describe("after the move", () => {
  it.each([
    ["mcp_needs_trust", "2", "2 MCP servers need your trust", "project/mcp"],
    ["mcp_needs_secret", "1", "1 MCP server needs a secret again", "project/mcp"],
    ["token_not_there", "", "The GitHub token of the project is not there", "global/github"],
    ["lfs_not_there", "", "The Git LFS files did not come. Check the GitHub token, and run git lfs pull there", "global/github"],
    ["executor_not_there", "1", "1 machine for runs is not known there", "project/execution"],
  ])("MPU-FR-NLYY: %s", (reason, name, text, to) => {
    const row = leftRow({ name, reason });
    expect([row?.text, `${row?.to.scope}/${row?.to.section}`]).toEqual([text, to]);
  });

  it("MPU-FR-KVHF: says what each side has", () => {
    expect(differsText({ kind: "branch", name: "main", source: 3, destination: 1 })).toEqual({
      name: "Branch main",
      source: "3 new commits",
      target: "1 new commit",
    });
    expect(differsText({ kind: "draft", name: "Payments" }).name).toBe("Draft Payments");
  });
});
