import { describe, expect, it } from "vitest";

import { makeRun } from "../../test/graduationFixtures";
import type { PendingPermission } from "../../types";
import {
  conditionSentence,
  permissionButtonTone,
  raiseEntry,
  raiseLevel,
  raiseStatement,
  raisesForRun,
  turnStageWord,
  waitsForPermission,
} from ".";

const permission = (id: string): PendingPermission => ({
  id,
  title: "Run pnpm test",
  kind: "execute",
  paths: [],
  command: "pnpm test",
  options: [{ optionId: "allow", name: "Allow once", kind: "allow_once" }],
  requestedAt: "2026-12-18T10:00:00Z",
});

describe("the live turn of a run (RSG)", () => {
  it("RSG-FR-GTLH: a working or reviewing run with a pending permission says that it waits for it", () => {
    const working = makeRun("r1", "working", { pendingPermissions: [permission("p1")] });
    expect(waitsForPermission(working)).toBe(true);
    expect(conditionSentence(working)).toMatch(/^Working · pass 1 of \d+ · waiting for your permission$/);
    const reviewing = makeRun("r1", "reviewing", { pendingPermissions: [permission("p1")] });
    expect(conditionSentence(reviewing)).toContain("waiting for your permission");
  });

  it("RSG-FR-GTLH: a run with no pending permission, or at rest, does not say it", () => {
    expect(conditionSentence(makeRun("r1", "working"))).not.toContain("permission");
    expect(conditionSentence(makeRun("r1", "working", { pendingPermissions: [] }))).not.toContain(
      "permission",
    );
    const resting = makeRun("r1", "awaiting_author", { pendingPermissions: [permission("p1")] });
    expect(waitsForPermission(resting)).toBe(false);
  });

  it("RSG-FR-JKVA: a turn kind reads as its stage", () => {
    expect(turnStageWord("work")).toBe("Work");
    expect(turnStageWord("merge_work")).toBe("Work");
    expect(turnStageWord("review")).toBe("Review");
    expect(turnStageWord("merge_review")).toBe("Review");
    expect(turnStageWord("something_new")).toBe("Something new");
  });

  it("RSG-FR-VQDN: allow kinds are allow buttons and reject kinds are reject buttons", () => {
    expect(permissionButtonTone("allow_once")).toBe("allow_primary");
    expect(permissionButtonTone("allow_always")).toBe("allow_secondary");
    expect(permissionButtonTone("reject_once")).toBe("reject");
    expect(permissionButtonTone("reject_always")).toBe("reject");
    expect(permissionButtonTone("other")).toBe("neutral");
  });
});

describe("the raise of a pending permission (GRU-FR-YBHX, NTF-FR-ACLX)", () => {
  it("GRU-FR-YBHX, NTF-FR-ACLX: a run that gets its first pending permission raises at Warn with its body", () => {
    const quiet = makeRun("r1", "working");
    expect(raisesForRun(quiet)).toBe(false);
    const asking = makeRun("r1", "working", { pendingPermissions: [permission("p1")] });
    expect(raisesForRun(asking)).toBe(true);
    expect(raiseLevel(asking)).toBe("Warn");
    expect(raiseStatement(asking)).toMatch(/^The agent of “.+” asks for permission\.$/);
  });

  it("GRU-FR-YBHX: a second request while one waits is the same entry, so it raises nothing", () => {
    const one = makeRun("r1", "working", { pendingPermissions: [permission("p1")] });
    const two = makeRun("r1", "working", {
      pendingPermissions: [permission("p1"), permission("p2")],
    });
    expect(raiseEntry(two)).toBe(raiseEntry(one));
  });

  it("GRU-FR-YBHX: a working run with no permission keeps the Info level and raises nothing", () => {
    const run = makeRun("r1", "working");
    expect(raiseLevel(run)).toBe("Info");
    expect(raisesForRun(run)).toBe(false);
  });
});
