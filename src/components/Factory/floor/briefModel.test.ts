/** The words of the brief (`FFL-factory-floor.md`). */
import { describe, expect, it } from "vitest";

import { factoryBrief } from "../../../test/factoryBriefFixtures";
import type { FactoryBrief, OutsideMerge } from "../../../types/factoryBrief";
import { changeText, headline, outsideRequest, reminderRows, rootText, sinceOf } from "./briefModel";

const label = (id: string) => id.toUpperCase();
const merge = (n: number, featureIds: string[] = []): OutsideMerge => ({
  commit: `c${n}`,
  title: `Work ${n}`,
  at: "2026-12-21T09:00:00Z",
  pullRequest: n,
  featureIds,
});

describe("the brief in words", () => {
  it.each<[string, Partial<FactoryBrief>, string[]]>([
    ["nothing", {}, []],
    [
      "each count that is not zero, in order",
      {
        changed: [{ itemId: "t1", before: "ready", after: "merged", at: "" }],
        running: [{ itemId: "t2", latestRun: null }],
        waits: { counts: { blocks_work: 1, approvals: 2, merges: 0 }, first: [] },
        stuck: [{ itemId: "t3", root: { kind: "tracker_status", itemId: "t3" } }],
      },
      ["1 changed", "1 running", "3 wait for you", "1 stuck"],
    ],
    ["one decision", { waits: { counts: { blocks_work: 0, approvals: 0, merges: 1 }, first: [] } }, ["1 waits for you"]],
    ["a part that is not read", { changed: null }, []],
  ])("FFL-FR-KXTI: the headline shows %s", (_name, extra, expected) => {
    expect(headline(factoryBrief(extra))).toEqual(expected);
  });

  it("FFL-FR-LFSD: a row says what an item waits for and what changed", () => {
    expect(rootText({ kind: "item", itemId: "t1", status: "failed" }, label)).toBe("waits for T1: failed");
    expect(rootText({ kind: "external", title: "API v2", url: "https://x/1" }, label)).toBe("waits for API v2");
    expect(rootText({ kind: "tracker_status", itemId: "t1" }, label)).toBe("T1 is Blocked on GitHub");
    expect(changeText("ready", "merged")).toBe("ready → merged");
    expect(changeText(null, "not_approved")).toBe("new, to approve");
  });

  it("FFL-FR-OLMZ: one row for each kind of reminder, and none for a zero", () => {
    expect(reminderRows(factoryBrief())).toEqual([]);
    const rows = reminderRows(
      factoryBrief({
        reminders: {
          unplanned: 3,
          changedSincePlanned: 0,
          offHldSpecifications: 1,
          changeSets: [
            { itemId: "f1", count: 1 },
            { itemId: "f2", count: 2 },
          ],
          notes: [{ runId: "r1", noteId: "n1", itemId: "t1" }],
          shelfDue: [{ target: { kind: "item", itemId: "t9" }, note: null, until: "2026-12-01", at: "" }],
        },
      }),
    );
    expect(rows.map((r) => r.text)).toEqual([
      "HLD: 3 not planned, 1 spec not in the HLD",
      "3 change requests have no task yet",
      "1 warning of run agents to read",
      "1 shelf entry to look at again",
    ]);
    const due = [{ target: { kind: "hld_feature" as const, featureId: "FA-9" }, note: null, until: "2026-12-01", at: "" }];
    const [row] = reminderRows(factoryBrief({ reminders: { ...factoryBrief().reminders!, shelfDue: due } }));
    expect(row).toMatchObject({ itemId: null, hldFeatureId: "FA-9" });
  });

  it("FFL-FR-VDUV: the request names the commits with their HLD features, and says how many it leaves out", () => {
    const text = outsideRequest([merge(1, ["FA-1", "FA-2"]), merge(2)]);
    expect(text).toContain("- c1 Work 1 (FA-1, FA-2)\n- c2 Work 2");
    expect(outsideRequest(Array.from({ length: 33 }, (_, n) => merge(n)))).toContain("- and 3 more");
  });

  it("FFL-FR-RNUD: the last visit is the choice of the core, and a day starts at midnight", () => {
    const now = new Date(2026, 11, 25, 15, 30);
    expect(sinceOf("visit", now)).toBeUndefined();
    expect(sinceOf("today", now)).toBe(new Date(2026, 11, 25).toISOString().replace(".000Z", "Z"));
    expect(sinceOf("week", now)).toBe(new Date(2026, 11, 18, 15, 30).toISOString().replace(".000Z", "Z"));
  });
});
