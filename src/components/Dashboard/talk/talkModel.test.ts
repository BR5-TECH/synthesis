/** The pure parts of the Dashboard conversation (`DSH-dashboard.md`). */
import { describe, expect, it } from "vitest";

import { factoryState, inboxItem, plan } from "../../../test/factoryFixtures";
import type { Comment } from "../../../types";
import type { DecisionEntry, Topic } from "../../../types/conversation";
import type { FactoryBrief } from "../../../types/factoryBrief";
import { decisionOf, topicOfSet } from "./RestParts";
import {
  changeRows,
  cutAfterPause,
  cutValue,
  dayWords,
  decisionGroups,
  decisionSummary,
  decisionTimes,
  firstShown,
  headingOf,
  keepSame,
  lineWords,
  looseEntries,
  mergeEarlier,
  mergeLater,
  mergeNewest,
  placeEntries,
  planUpdateRequest,
  readCut,
  sinceWords,
  type Cut,
  type Held,
} from "./talkModel";

const comment = (id: string, createdAt = "2026-12-26T10:00:00Z") =>
  ({ id, createdAt, body: "", author: { kind: "human", login: "me" } }) as unknown as Comment;
const part = (ids: string, earlier = 0, later = 0): Held => ({ comments: [...ids].map((id) => comment(id)), earlier, later });
const show = ({ comments, earlier, later }: Held) => `${earlier}|${comments.map((c) => c.id).join("")}|${later}`;

describe("the parts of the conversation", () => {
  it.each<[string, Held | null, Held, string]>([
    ["the first read", null, part("cd", 2), "2|cd|0"],
    ["a new comment joins what is held", part("abcd"), part("cde", 2), "0|abcde|0"],
    ["a changed comment replaces the held one", part("abcd", 1), part("cd", 3), "1|abcd|0"],
    ["a gap replaces what is held", part("ab"), part("yz", 9), "9|yz|0"],
    ["after a jump the page stays, and counts the new ones", part("ab", 0, 3), part("def", 3), "0|ab|4"],
  ])("DSH-FR-QJEY: %s", (_name, held, newest, expected) => {
    expect(show(mergeNewest(held, { comments: newest.comments, earlier: newest.earlier }))).toBe(expected);
  });

  it("DSH-FR-QJEY: an earlier and a later part join with no comment two times", () => {
    expect(show(mergeEarlier(part("cd", 2, 1), { comments: part("abc").comments, earlier: 0 }))).toBe("0|abcd|1");
    expect(show(mergeLater(part("cd", 2, 3), { comments: part("def").comments, later: 1 }))).toBe("2|cdef|1");
  });
});

it("keeps the object of a comment that did not change, so its block is not drawn again", () => {
  const held = [comment("a"), comment("b")];
  const newest = [comment("a"), { ...comment("b"), body: "Other." }];
  const kept = keepSame(held, newest);
  expect([kept[0] === held[0], kept[1] === newest[1]]).toEqual([true, true]);
});

describe("the cut", () => {
  const LAST = comment("z", "2026-12-26T10:00:00.000Z");
  const EVENT = "An event of the Factory started this turn.\n\n- t1 merged.";
  const event = (id: string, createdAt: string, body = `${EVENT}\n\nNothing to do: the next task starts by itself.`) =>
    ({ id, createdAt, body, author: { kind: "agent", agentId: "synthesis", handle: "Synthesis" } }) as unknown as Comment;
  const at = (hours: number) => Date.parse(LAST.createdAt) + hours * 3_600_000;
  it.each<[string, Cut, Comment | null, number, boolean, Cut]>([
    ["after 4 hours", null, LAST, at(4), false, { at: LAST.createdAt }],
    ["not before", null, LAST, at(3.9), false, null],
    ["not while an answer is on its way", null, LAST, at(9), true, null],
    ["not one more time after the author opened the messages", { shownUpTo: "z" }, LAST, at(9), false, null],
    ["one more time after a later message", { shownUpTo: "y" }, LAST, at(9), false, { at: LAST.createdAt }],
    ["not where a later cut stands", { at: "2026-12-26T11:00:00.000Z" }, LAST, at(9), false, null],
    ["not with no message", null, null, at(9), false, null],
  ])("DSH-FR-HELS, DSH-FR-LQRT, DSH-FR-IVLU: %s", (_name, cut, last, now, answering, expected) => {
    expect(cutAfterPause(cut, last ? [last] : [], now, answering)).toEqual(expected);
  });

  it("DSH-FR-LQRT: the kept value reads back, and a value that is no cut is none", () => {
    for (const cut of [null, { at: LAST.createdAt }, { shownUpTo: "z" }]) expect(readCut(cutValue(cut))).toEqual(cut);
    expect(readCut("yesterday")).toBeNull();
  });

  it("DSH-FR-LQRT: a message below the cut leaves the messages before it hidden", () => {
    const comments = [comment("a", "2026-12-26T10:00:00Z"), comment("b", "2026-12-26T12:00:00Z")];
    expect(firstShown(comments, { at: "2026-12-26T10:00:00Z" })).toBe(1);
    expect(firstShown(comments, { at: "2026-12-26T12:00:00Z" })).toBe(2);
    expect(firstShown(comments, { shownUpTo: "b" })).toBe(0);
  });

  it("DSH-FR-PXVV: an event with nothing to do ends no pause and no rest", () => {
    const comments = [LAST, event("quiet", "2026-12-26T13:00:00Z")];
    expect(cutAfterPause(null, comments, at(4), false)).toEqual({ at: "2026-12-26T13:00:00Z" });
    expect(cutAfterPause({ shownUpTo: "z" }, comments, at(9), false)).toBeNull();
    expect(firstShown(comments, { at: LAST.createdAt })).toBe(2);
    const acted = [LAST, event("acted", "2026-12-26T13:00:00Z", EVENT)];
    expect(cutAfterPause(null, acted, at(4), false)).toBeNull();
    expect(firstShown(acted, { at: LAST.createdAt })).toBe(1);
  });

  it("DSH-FR-JIEE: a cut stands before the first new message", () => {
    const comments = [comment("a", "2026-12-26T01:00:00Z"), LAST];
    expect(cutAfterPause(null, comments, at(9), false, "z")).toEqual({ at: "2026-12-26T01:00:00Z" });
    expect(cutAfterPause(null, comments, at(9), false, "a")).toBeNull();
  });
});

it("DSH-FR-CBGK, DSH-FR-BGUK, DSH-FR-RDFH: dates in words", () => {
  const now = new Date(2026, 11, 26, 9, 5);
  const of = (day: number, month = 11, year = 2026) => new Date(year, month, day, 18, 10).toISOString();
  expect([of(26), of(25), of(24), of(18), of(3, 10, 2025)].map((iso) => dayWords(iso, now))).toEqual([
    "Today", "Yesterday", "Thursday", "18 December", "3 November 2025",
  ]);
  expect(sinceWords(of(25), now)).toBe("yesterday, 18:10");
  expect(headingOf(now)).toBe("Saturday 26 December");
});

describe("what changed", () => {
  const brief = {
    since: "2026-12-25T18:00:00Z",
    changed: [
      { itemId: "t3", before: "ready", after: "running" },
      { itemId: "t2", before: "running", after: "merged" },
      // The card of the question says it already.
      { itemId: "t4", before: "ready", after: "running" },
    ],
    maintainer: [
      { id: "a1", kind: "hold", itemId: "t1", until: ["t2"] },
      { id: "a2", kind: "pause", itemId: null, until: [] },
    ],
    outside: [{ commit: "abc123", title: "Fix the form", featureIds: ["FA-1"] }],
  } as unknown as FactoryBrief;
  const all = {
    brief,
    inbox: [
      inboxItem("i-gate", "cost_gate", { itemId: null }),
      inboxItem("i-merge", "merge", { itemId: "t1", title: "Tokenize" }),
      inboxItem("i-q", "run_question", { itemId: "t4", title: "Which window?" }),
    ],
    plan: plan(),
    state: factoryState(),
    reminders: [{ noteId: "n1", text: "Ask legal", entity: null, at: "2026-12-26T08:00:00Z" }],
    agent: "Gerald",
  };

  it("DSH-FR-WYXZ, DSH-FR-YEAM, DSH-FR-KPEZ: the rows in their order, each with its place", () => {
    expect(changeRows(all).map((r) => [r.word, `${r.before}${r.name ?? ""}${r.after}`, r.open])).toEqual([
      ["asks", "Payout schedule needs an answer from you.", { kind: "card", inboxId: "i-q" }],
      ["ready", "Tokenize can merge.", { kind: "card", inboxId: "i-merge" }],
      ["limit", "The limit is reached. New runs are paused.", { kind: "card", inboxId: "i-gate" }],
      ["merged", "Card form is merged.", { kind: "item", itemId: "t2" }],
      ["started", "Refund API runs now.", { kind: "item", itemId: "t3" }],
      ["Gerald", "Holds Tokenize until other work merges.", { kind: "item", itemId: "t1" }],
      ["Gerald", "Paused new runs.", null],
      ["outside", "1 commit merged with no task of the plan.", null],
      ["remind", "Ask legal", { kind: "note", noteId: "n1" }],
    ]);
    expect(changeRows({ ...all, brief: null, inbox: null, reminders: null })).toEqual([]);
  });

  it("DSH-FR-RNZW: the request names the commits and their HLD features", () => {
    expect(planUpdateRequest(brief)).toContain("- abc123 Fix the form (FA-1)");
  });
});

describe("the decisions between the messages", () => {
  const entry = (id: string, extra: Partial<DecisionEntry> = {}): DecisionEntry => ({
    id,
    at: "2026-12-26T10:30:00Z",
    kind: "merge",
    outcome: "done",
    subject: { kind: "item", ref: "t1", name: "Tokenize" },
    words: "You merged Tokenize",
    ...extra,
  });

  it("DSH-FR-SFTB: a decision on a card of a held comment, and one that was taken back, have no line", () => {
    const entries = [
      entry("other"),
      entry("card", { commentId: "a" }),
      entry("card-not-held", { commentId: "x" }),
      entry("taken-back"),
      entry("undo", { outcome: "undone", undoes: "taken-back" }),
      entry("answers-here", { kind: "answer", discussionId: "d1" }),
      entry("answers-there", { kind: "answer", discussionId: "d2" }),
    ];
    expect(looseEntries(entries, [comment("a")], "d1").map((e) => e.id)).toEqual(["other", "card-not-held", "answers-there"]);
  });

  const decided = (at: string, kind: DecisionEntry["kind"], words: string, group = "Card form", extra: Partial<DecisionEntry> = {}) =>
    ({ id: at, at: `2026-12-26T${at}:00`, kind, outcome: "done", subject: { kind: "item", ref: "t1", name: "Card form" }, words, group: { key: group, title: group }, ...extra }) as DecisionEntry;
  const project = { kind: "project" as const, ref: null, name: "the project" };

  it("DSH-FR-HKZM, DSH-FR-QWVA: a row divides its decisions by their group, and equal neighbours are one line", () => {
    const run = { subject: { kind: "run" as const, ref: "r1", name: "Card form" } };
    const entries = [
      decided("10:00", "go", "You gave the go for Card form: 2 items approved"),
      decided("10:01", "limit", "You set the limit", "You set the limit", { subject: project }),
      decided("10:02", "discard", "You discarded the run of Card form", "Card form", run),
      decided("10:03", "discard", "You discarded the run of Card form", "Card form", run),
      decided("10:04", "answer", "You answered: Card form first", "Card form", run),
      decided("10:05", "plan", "You did not take Card form into the plan", "Card form", { outcome: "refused", reason: "Not now.", subject: { ...project, kind: "item", name: "Card form" } }),
    ];
    const groups = decisionGroups(entries);
    expect(groups.map((g) => [g.title, g.opens?.id ?? null, ...g.lines.map(lineWords)])).toEqual([
      ["Card form", "10:04", "Go given: 2 items approved", "2 runs discarded", "You answered: Card form first", "Rejected: Not now."],
      ["You set the limit", null, "You set the limit"],
    ]);
    expect(decisionSummary(entries, groups)).toBe("6 decisions on 2 topics");
    const one = [entries[0], entries[2]];
    expect(decisionSummary(one, decisionGroups(one))).toBe("2 decisions: Card form");
    // A host of an earlier build gives no group, so the name of the subject is one.
    expect(decisionGroups(one.map((e) => ({ ...e, group: undefined }))).map((g) => g.title)).toEqual(["Card form", "Card form"]);
  });

  it("DSH-FR-QWVA: the times name the day where the row has several, or stands under another one", () => {
    const now = new Date("2026-12-26T12:00:00");
    const today = decided("10:00", "merge", "x");
    expect(decisionTimes([today], now, null)(today.at)).toBe("10:00");
    // Under the line of another day, the time of the row alone would lie.
    expect(decisionTimes([today], now, "2026-12-25T09:00:00")(today.at)).toBe("Today 10:00");
    const before = { ...today, at: "2026-12-25T09:30:00" };
    expect([before, today].map((e) => decisionTimes([before, today], now, null)(e.at))).toEqual(["Yesterday 09:30", "Today 10:00"]);
  });

  it("DSH-FR-SFTB: a decision stands at its time", () => {
    const comments = [comment("a", "2026-12-26T10:00:00Z"), comment("b", "2026-12-26T11:00:00Z")];
    const { before, tail } = placeEntries([entry("1"), entry("2", { at: "2026-12-26T12:00:00Z" })], comments);
    expect([...before].map(([id, list]) => [id, list.map((e) => e.id)])).toEqual([["b", ["1"]]]);
    expect(tail.map((e) => e.id)).toEqual(["2"]);
  });
});

describe("the open topics", () => {
  const topic = (id: string, extra: Partial<Topic> = {}): Topic => ({
    id,
    title: "Refunds in parts",
    state: "open",
    discussionId: "d1",
    place: null,
    startedAt: "2026-12-20T10:00:00Z",
    lastAt: "2026-12-20T10:00:00Z",
    firstCommentId: "a",
    lastCommentId: "a",
    waitsFor: null,
    outcome: null,
    raised: [],
    ...extra,
  });

  it("TPL-FR-QHKG, DCC-FR-PVGX: a question set belongs to the topic of its record, else to the open one with the newest message", () => {
    const topics = [topic("old"), topic("new", { lastAt: "2026-12-26T10:00:00Z" }), topic("there", { discussionId: "d2", lastAt: "2026-12-27T10:00:00Z" })];
    expect(topicOfSet(topics, "d1")?.id).toBe("new");
    expect(topicOfSet(topics, "d1", "old")?.id).toBe("old");
    expect(topicOfSet(topics, "d1", "gone")).toBeNull();
    expect(topicOfSet([topic("x", { state: "decided" })], "d1")).toBeNull();
  });

  it("DSH-FR-JNMK: a topic is decided by its question set, or by the inbox item that it names", () => {
    const inbox = [inboxItem("i1", "merge", { title: "Card form" })];
    expect(decisionOf(topic("a"), inbox, "a")).toBe("questions");
    expect(decisionOf(topic("a", { waitsFor: "the merge of Card form" }), inbox, null)).toBe(inbox[0]);
    expect(decisionOf(topic("a"), inbox, null)).toBeNull();
  });
});
