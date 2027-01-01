/**
 * The pure parts of the list of what waits (`INB-decision-inbox.md`).
 */
import { describe, expect, it } from "vitest";

import { hldIndex, inboxItem } from "../../../test/factoryFixtures";
import type { InboxGo, InboxItem, MergeState } from "../../../types";
import { conflictFacts, conflictTitle, driftFacts, goFacts, hasNoCard, hldFileOf, keepSelection, KIND_LOOK, mergeFacts, rejectWords, requestFacts, sections } from "./waitsModel";

describe("waitsModel", () => {
  it("INB-FR-OGRH: groups in order, an empty group left out, the order inside a group kept", () => {
    const items = [
      inboxItem("b", "merge"),
      inboxItem("a2", "hld_hunk"),
      inboxItem("a1", "go"),
      inboxItem("q", "run_question"),
    ];
    const s = sections(items);
    expect(s.map((g) => g.label)).toEqual(["Blocks work", "Approvals", "Merges"]);
    expect(s[1].items.map((i) => i.id)).toEqual(["a2", "a1"]);
    expect(sections([inboxItem("b", "merge")]).map((g) => g.label)).toEqual(["Merges"]);
  });

  it("INB-FR-LRMQ, INB-FR-AFJU: each kind has its badge word, tone, and action", () => {
    expect(KIND_LOOK.run_question).toEqual({ badge: "question", tone: "danger", action: "Answer" });
    expect(KIND_LOOK.failed_run).toEqual({ badge: "failed", tone: "danger", action: "Decide" });
    expect(KIND_LOOK.cost_gate).toEqual({ badge: "cost limit", tone: "warn", action: "Decide" });
    expect(KIND_LOOK.merge).toEqual({ badge: "merge", tone: "accent", action: "Review" });
    expect(KIND_LOOK.go).toEqual({ badge: "go", tone: "accent", action: "Review and go" });
    const neutral = { hld_hunk: "edits", queue_proposal: "queue", focus_proposal: "goal", follow_up: "follow-up", drift: "drift" } as const;
    for (const [kind, badge] of Object.entries(neutral)) {
      expect(KIND_LOOK[kind as keyof typeof neutral]).toEqual({ badge, tone: null, action: "Review" });
    }
  });

  it("INB-FR-PJWW: a go row counts what it waits for, less the zeros and the feature itself; a package is a new feature", () => {
    const facts = (go: Partial<InboxGo>) =>
      goFacts(inboxItem("g", "go", { go: { scope: { kind: "feature", itemId: "f1" }, approves: [], starts: [], withoutTask: 0, ...go } }));
    expect(facts({ approves: ["f1", "t1", "t2"], starts: ["t3"], withoutTask: 2 })).toEqual([
      "2 tasks to approve",
      "2 not in the plan",
      "1 can start",
    ]);
    expect(facts({ approves: ["f1", "t1"] })).toEqual(["1 task to approve"]);
    expect(facts({ scope: { kind: "items", itemIds: ["x1"] }, approves: ["x1"] })).toEqual(["1 task to approve"]);
    const scope = { kind: "package", discussionId: "d", proposalId: "p", rowKey: "a" } as const;
    expect(facts({ scope, withoutTask: 1 })).toEqual(["new feature", "1 not in the plan"]);
    expect(facts({ scope, makes: "task", ticket: 290 })).toEqual(["ticket #290"]);
    expect(goFacts(inboxItem("p", "go"))).toEqual([]);
  });

  it("INB-FR-OYWQ: a merge row names PR open, PR closed, or no PR; a row whose answer has no field names none", () => {
    const words = (extra: Partial<InboxItem>) => mergeFacts(inboxItem("m", "merge", extra));
    expect(words({ pullRequestState: "open" })).toContain("PR open");
    expect(words({ pullRequestState: "closed" })).toContain("PR closed");
    expect(words({ pullRequestState: null })).toContain("no PR");
    expect(words({})).toEqual([]);
    const merge = (extra: Partial<MergeState>) => words({ merge: { state: "not_green", head: "abc", reasons: [], rule: "ask", ...extra } });
    expect(merge({ state: "green" })).toEqual(["green, ready to merge"]);
    const conflict = { code: "conflict", detail: null } as const;
    const failed = { code: "check_failed", detail: "build" } as const;
    expect(merge({ reasons: [failed] })).toEqual(["a check failed: build"]);
    expect(merge({ reasons: [conflict, failed] })).toEqual(["it has a conflict with its target +1"]);
    expect(mergeFacts(inboxItem("q", "failed_run", { pullRequestState: "open" }))).toEqual([]);
  });

  it("INB-FR-YBGZ, INB-FR-PJWW: a request says who sent it and what it asks; its package says what it makes", () => {
    const request = (questions: number) =>
      inboxItem("q", "request_question", { from: "claude", request: { id: "r", discussionId: "d", questions } });
    expect(requestFacts(request(1))).toEqual(["From claude", "1 question"]);
    expect(requestFacts(request(3))).toEqual(["From claude", "3 questions"]);
    expect(KIND_LOOK.request_question).toEqual({ badge: "request", tone: "accent", action: "Answer" });
    const scope = { kind: "package" as const, discussionId: "d", proposalId: "p", rowKey: "f" };
    const go: InboxGo = { scope, approves: [], starts: [], withoutTask: 0, makes: "defect" };
    expect(goFacts(inboxItem("g", "go", { go, from: "claude" }))).toEqual(["new defect", "From claude"]);
    expect(requestFacts(inboxItem("g", "go", { go }))).toEqual([]);
  });

  it.each([
    ["Anna Weber", 1, 0, "1 conflict with Anna Weber", []],
    ["Anna Weber", 3, 1, "3 conflicts with Anna Weber", ["1 answer of the agent"]],
    ["Anna Weber, Ben Ott", 3, 2, "3 conflicts", ["2 answers of the agent"]],
    ["", 2, 0, "2 conflicts", []],
  ])("INB-FR-HOTX: the row of the conflicts with %j counts %i, with %i answers", (title, open, suggested, name, facts) => {
    const row = inboxItem("c", "conflict", { title, conflict: { open, suggested } });
    expect(conflictTitle(row)).toBe(name);
    expect(conflictFacts(row)).toEqual(facts);
  });

  it("INB-FR-VRUM: a drift row counts what it asks, less the zeros", () => {
    const drift = { oldText: 5, missingWork: 0, missingTest: 1, yourCall: 2, small: 3, toPlan: 1 };
    expect(driftFacts(inboxItem("d", "drift", { drift }))).toEqual(["5 old text", "1 missing work", "2 your call", "3 small", "1 to plan"]);
  });

  it("INB-FR-LFYP: only a go item of the rows outside each package has no card", () => {
    const go: InboxGo = { scope: { kind: "feature", itemId: "f1" }, approves: ["t1"], starts: [], withoutTask: 0 };
    expect(hasNoCard(inboxItem("p", "go", { proposalRef: { kind: "plan", id: "p1" } }))).toBe(true);
    expect(hasNoCard(inboxItem("g", "go", { go }))).toBe(false);
    expect(hasNoCard(inboxItem("h", "hld_hunk"))).toBe(false);
  });

  it("INB-FR-LFYP, DIB-FR-FSBB: HLD hunks name their file by the title, and never a missing file", () => {
    const hunk = (title: string) => inboxItem("h", "hld_hunk", { title });
    expect(hldFileOf(hunk("server/HLD.md"), hldIndex())).toBe("server/HLD.md");
    const index = hldIndex();
    index.files[0] = { ...index.files[0], missing: true, parts: [] };
    expect(hldFileOf(hunk("other.md"), index)).toBe("server/HLD.md");
    expect(hldFileOf(hunk("other.md"), { files: [], duplicates: [], legacyIds: false })).toBeNull();
    // With no index at hand, the title is the path.
    expect(hldFileOf(hunk("docs/HLD.md"), null)).toBe("docs/HLD.md");
  });

  it("INB-FR-KSJG: a row still in the answer stays selected, else the row at the same position", () => {
    const a = inboxItem("a", "merge");
    const b = inboxItem("b", "merge");
    const c = inboxItem("c", "merge");
    expect(keepSelection([a, b, c], "b", [c, b])).toBe("b");
    expect(keepSelection([a, b, c], "b", [a, c])).toBe("c");
    expect(keepSelection([a, b, c], "c", [a])).toBe("a");
    expect(keepSelection([a], "a", [])).toBeNull();
    expect(keepSelection([a], null, [a])).toBeNull();
    expect(keepSelection([a], "z", [a])).toBeNull();
  });

  it.each([
    ["go", 1, 0, "This archives 1 task. You can bring it back."],
    ["go", 2, 1, "This archives 2 tasks and puts 1 task on the shelf. You can bring them back."],
    ["go", 0, 1, "This puts 1 task on the shelf. You can bring it back."],
    ["go", 0, 0, "This rejects the proposed work. Nothing of it goes into the plan."],
    ["hld_hunk", 0, 0, "This rejects the edits. The document stays as it is."],
    ["queue_proposal", 0, 0, "The order of the work stays as it is."],
    ["focus_proposal", 0, 0, "The goal stays as it is."],
    ["follow_up", 0, 0, "This dismisses the follow-up. No task is made."],
  ] as const)("INB-FR-LYFU: the rejection of a %s that archives %i and shelves %i", (kind, archives, shelves, words) => {
    expect(rejectWords(inboxItem("x", kind, { reject: { archives, shelves, basis: "b" } }))).toBe(words);
  });
});
