/** Conflicts of the `synthesis` branch for tests, as the backend sends them. */
import type { Conflict, ConflictList, ConflictPlanEntry, ConflictVersion } from "../types";

export const PLAN: ConflictPlanEntry[] = [
  { id: "m1", kind: "milestone", name: "Beta", due: "2027-03-15" },
  { id: "m2", kind: "milestone", name: "GA", due: "2027-06-30" },
  { id: "f1", kind: "feature", name: "Card capture", parentId: "m1" },
  { id: "f2", kind: "feature", name: "Fraud rules", parentId: "m1" },
  { id: "t1", kind: "task", name: "Card form", parentId: "f1" },
  { id: "t2", kind: "task", name: "Secure challenge", parentId: "f2" },
];

export const anna = (value: unknown): ConflictVersion => ({ value, by: "Anna Weber", you: false, at: "2026-12-28T10:42:00Z" });
export const mine = (value: unknown): ConflictVersion => ({ value, by: "Mia Lind", you: true, at: "2026-12-28T11:05:00Z" });

/** A setting with two values, unless `over` says what else. */
export function conflictOf(over: Partial<Conflict> = {}): Conflict {
  return {
    id: "c1",
    unit: { kind: "setting", name: "", path: ".synthesis/project.toml" },
    piece: { kind: "value", key: ["graduationConcurrencyLimit"] },
    before: 4,
    inUse: anna(2),
    waiting: mine(6),
    shared: true,
    ...over,
  };
}

const plan = { kind: "plan" as const, name: "", path: ".synthesis/plan.flow" };
const task = { kind: "task" as const, id: "d1", name: "Refunds", path: ".synthesis/drafts/Pay/In/d1" };

/** One conflict of each kind that the branch can have. */
export const EACH_KIND: Record<string, Conflict> = {
  date: conflictOf({ unit: plan, piece: { kind: "value", key: ["items", "m1", "due"] }, before: "2027-02-01", inUse: anna("2027-03-15"), waiting: mine("2027-02-28") }),
  setting: conflictOf(),
  limit: conflictOf({ piece: { kind: "value", key: ["graduationTotalTimeLimitMs"] }, inUse: anna(36_000_000), waiting: mine(5_400_000) }),
  tree: conflictOf({ unit: plan, piece: { kind: "place", key: ["items", "t2", "parentId"] }, before: null, inUse: anna("f2"), waiting: mine("f1") }),
  folder: conflictOf({ unit: task, piece: { kind: "place", key: ["folder"] }, before: "Pay", inUse: anna("Pay/In"), waiting: mine("") }),
  links: conflictOf({ unit: plan, piece: { kind: "links", key: ["edges", "e2"] }, before: null, inUse: anna({ id: "e1", from: "t1", to: "t2", type: "blocks" }), waiting: mine({ id: "e2", from: "t2", to: "t1", type: "blocks" }) }),
  presence: conflictOf({ unit: plan, piece: { kind: "presence", key: ["items", "t9"] }, before: { id: "t9", kind: "task", name: "Receipt" }, inUse: anna(null), waiting: mine({ id: "t9", kind: "task", name: "Receipt", description: "The buyer gets a mail.", below: [{ id: "a" }, { id: "b" }] }) }),
  passage: conflictOf({ unit: task, piece: { kind: "text", key: ["text"], passage: { text: "# Refunds\n\n## Rules\n\nAbove.\n\nTheirs is **new**.\n\nBelow.\n", span: { start: 6, len: 1 } } }, before: "The old text is here.\n", inUse: anna("The old text is there.\n"), waiting: mine("The old text is gone.\n") }),
  image: conflictOf({ unit: task, piece: { kind: "image", key: ["files/images/a.png"] }, before: null, inUse: anna({ blob: "a", size: 1 }), waiting: mine({ blob: "b", size: 2 }) }),
  edits: conflictOf({ unit: task, piece: { kind: "edits", key: ["text"] }, before: "A\n", inUse: anna("A\n"), waiting: mine("A\nB\n") }),
  agent: conflictOf({ unit: { kind: "agent", id: "a1", name: "Helga", path: ".synthesis/agents/a1.toml" }, piece: { kind: "value", key: ["title"] }, before: null, inUse: anna("Designer"), waiting: mine("Engineer") }),
  note: conflictOf({ unit: { kind: "note", id: "n1", name: "Ask", path: ".synthesis/notes/n1.toml" }, piece: { kind: "text", key: ["body"] }, before: "Ask", inUse: anna("Ask Ben"), waiting: mine("Ask the bank") }),
  fileType: conflictOf({ unit: { kind: "file_type", name: "", path: ".synthesis/library.toml" }, piece: { kind: "value", key: ["assignments", "docs/rules.md", "type"] }, before: null, inUse: anna("spec"), waiting: mine("doc") }),
  hld: conflictOf({ unit: { kind: "hld", name: "", path: ".synthesis/hld/state.json" }, piece: { kind: "value", key: ["decisions", "Export"] }, before: null, inUse: anna("no_ticket"), waiting: mine("gap") }),
  other: conflictOf({ unit: { kind: "other", name: "labels.toml", path: ".synthesis/labels.toml" }, piece: { kind: "file", key: [] }, before: null, inUse: anna({ blob: "a", size: 9, text: "same\na = 1\n" }), waiting: mine({ blob: "b", size: 9, text: "same\na = 2\n" }) }),
  binary: conflictOf({ unit: { kind: "other", name: "x.bin", path: "x.bin" }, piece: { kind: "file", key: [] }, before: null, inUse: anna({ blob: "a", size: 1200 }), waiting: mine({ blob: "b", size: 9 }) }),
};

export const listOf = (conflicts: Conflict[], over: Partial<ConflictList> = {}): ConflictList => ({
  conflicts,
  notices: [],
  joined: 14,
  plan: PLAN,
  ...over,
});
