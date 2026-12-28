// CFR-synthesis-conflicts.md: things of the project that two people changed. `?conflicts`
// starts with the four of the design. `?conflicts=all` shows one of each kind,
// `?conflicts=plain` has no suggestion of the agent, and `?conflicts=notice` shows only
// what a colleague decided.

/* eslint-disable @typescript-eslint/no-explicit-any */
type Item = any;

const today = (clock: string) => `${new Date().toISOString().slice(0, 10)}T${clock}:00Z`;
const anna = (value: unknown, at: string): Item => ({ value, by: "Anna Weber", you: false, at: today(at), commit: "c1" });
const me = (value: unknown, at: string): Item => ({ value, by: "Mia Lind", you: true, at: today(at), commit: "c2" });

const PLAN: Item[] = [
  { id: "m1", kind: "milestone", name: "Beta", due: "2027-03-15" },
  { id: "m0", kind: "milestone", name: "Alpha", due: "2027-01-31" },
  { id: "m2", kind: "milestone", name: "GA", due: "2027-06-30" },
  { id: "e1", kind: "epic", name: "Checkout", parentId: "m1" },
  { id: "f1", kind: "feature", name: "Card capture", parentId: "e1" },
  { id: "f2", kind: "feature", name: "Fraud rules", parentId: "e1" },
  { id: "f3", kind: "feature", name: "Refunds", parentId: "e1" },
  { id: "t1", kind: "task", name: "Card form", parentId: "f1" },
  { id: "t2", kind: "task", name: "3-D Secure challenge", parentId: "f2" },
  { id: "t3", kind: "task", name: "Refund form", parentId: "f3" },
  { id: "t4", kind: "task", name: "Refund receipt", parentId: "f3" },
];

const TEXT = "# Refunds in parts\n\nA shop can give back a part of a payment.\n\n## Behavior\n\nA refund has an amount. With no amount, it gives back all that is left.\n\nThe sum of all refunds is at most the payment, less the fee of the card network.\n\nA refund is possible for 90 days after the payment.\n";
const TASK = { kind: "task", id: "d1", name: "Refunds in parts", path: ".synthesis/drafts/Refunds/d1" };
const plan = (...key: string[]) => ({ unit: { kind: "plan", name: "", path: ".synthesis/plan.flow" }, key });

const picture = (two: boolean) =>
  `data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 138" width="480" height="276"><rect width="240" height="138" fill="#efebe3"/><rect x="20" y="24" width="200" height="20" rx="4" fill="#fff"/>${
      two
        ? '<rect x="20" y="92" width="94" height="22" rx="4" fill="#4b5bff"/><rect x="126" y="92" width="94" height="22" rx="4" fill="#fff"/>'
        : '<rect x="20" y="92" width="200" height="22" rx="4" fill="#4b5bff"/>'
    }</svg>`,
  )}`;

function all(): Item[] {
  const make = (id: string, unit: Item, kind: string, key: string[], before: unknown, inUse: Item, waiting: Item, suggestion?: Item, more: Item = {}) => ({
    id, unit, piece: { kind, key, ...(more.passage ? { passage: more.passage } : {}) }, before, inUse, waiting, shared: more.shared ?? true, ...(suggestion ? { suggestion } : {}),
  });
  const due = plan("items", "m1", "due");
  return [
    make("c1", due.unit, "value", due.key, "2027-02-15", anna("2027-03-15", "10:42"), me("2027-02-28", "11:05"), {
      use: "in_use",
      reason: "The refunds of this milestone wait for the mail provider, which Anna moved to 8 March this morning. 28 February is no longer possible.",
    }),
    make("c2", plan().unit, "presence", ["items", "t4"], { id: "t4", kind: "task", name: "Refund receipt" }, anna(null, "10:40"), me({ id: "t4", kind: "task", name: "Refund receipt", description: "The buyer gets a receipt for each refund by mail. The shop gets a copy." }, "11:02"), {
      use: "waiting",
      reason: "Refund form waits for this task, and your new text says who gets the receipt. Anna removed it in a cleanup of 6 tasks that had no text.",
    }),
    make("c3", TASK, "text", ["text"], "The sum of all refunds is at most the payment.\n", anna("The sum of all refunds is at most the payment, less the fee of the card network.\n", "10:31"), me("Each refund first reserves its amount, so the sum of all refunds is at most the payment.\n", "10:58"), {
      use: "text",
      text: "Each refund first reserves its amount. The sum of all refunds is at most the payment, less the fee of the card network.\n",
      question: "What limits the sum of all refunds?",
      reason: "Both are true together. You solved two refunds at the same time. Anna added the fee. I joined them in one text.",
    }, { passage: { text: TEXT, span: { start: 8, len: 1 } } }),
    make("c4", { kind: "setting", name: "", path: ".synthesis/project.toml" }, "value", ["graduationConcurrencyLimit"], 4, anna(2, "09:55"), me(6, "10:47"), {
      reason: "I have no reason for one of them. Did you set 6 for this week only?",
    }),
    make("c5", plan().unit, "place", ["items", "t2", "parentId"], null, anna("f2", "10:44"), me("f1", "10:51"), {
      use: "in_use",
      reason: "The specification of card capture sends each challenge to the fraud check first.",
    }),
    make("c6", plan().unit, "links", ["edges", "e9"], null, anna({ id: "e8", from: "t3", to: "t4", type: "blocks" }, "10:46"), me({ id: "e9", from: "t4", to: "t3", type: "blocks" }, "11:01"), {
      use: "in_use",
      reason: "Each link is right alone. Together the two tasks wait for each other. The receipt shows the amount that the form sends.",
    }),
    make("c7", { ...TASK, id: "d2", name: "Refund form", path: ".synthesis/drafts/Refunds/d2" }, "image", ["files/images/form.png"], null, anna({ blob: "a", size: 900 }, "10:27"), me({ blob: "b", size: 950 }, "10:56"), {
      use: "waiting",
      reason: "The text says that the shop can cancel, and only your picture has a second button.",
    }),
    make("c8", { ...TASK, id: "d3", name: "Refund emails", path: ".synthesis/drafts/Refunds/d3" }, "edits", ["text"], "# Refund emails\n\nThe buyer gets a mail.\n", anna("# Refund emails\n\nThe buyer gets a mail.\n", "09:20"), me("# Refund emails\n\nThe buyer gets a mail in the language of the shop.\n", "10:58")),
    make("c9", { kind: "agent", id: "a1", name: "Helga", path: ".synthesis/agents/a1.toml" }, "value", ["title"], "Designer", anna("Design engineer", "10:05"), me("Frontend lead", "10:30")),
    make("c10", { kind: "note", id: "n1", name: "Ask the bank about refunds after 90 days.", path: ".synthesis/notes/n1.toml" }, "text", ["body"], "Ask the bank about refunds after 90 days.", anna("Ask the bank about refunds after 90 days and who pays the fee.", "10:20"), me("The bank said no. Tell the shops in the help text.", "10:52")),
    make("c11", { kind: "file_type", name: "", path: ".synthesis/library.toml" }, "value", ["assignments", "docs/refund-rules.md", "type"], null, anna("spec", "10:12"), me("doc", "10:49"), {
      use: "in_use",
      reason: "The file holds 9 numbered requirements, and 2 tasks point to them.",
    }),
    make("c12", { ...TASK, id: "d4", name: "Save a card", path: ".synthesis/drafts/d4" }, "text", ["text"], "The buyer agrees.\n", me("The buyer agrees again for each shop.\n", "11:04"), anna("The buyer agrees one time, for all shops.\n", "10:14"), undefined, {
      shared: false,
      passage: { text: "# Save a card\n\n## Consent\n\nThe buyer agrees again for each shop.\n", span: { start: 4, len: 1 } },
    }),
    make("c13", { kind: "other", name: "labels.toml", path: ".synthesis/labels.toml" }, "file", [], { blob: "x", size: 40, text: "[labels]\nurgent = \"yellow\"\n" }, anna({ blob: "y", size: 40, text: "[labels]\nurgent = \"orange\"\n" }, "10:08"), me({ blob: "z", size: 38, text: "[labels]\nurgent = \"red\"\n" }, "10:33")),
  ];
}

const flag = new URLSearchParams(location.search).get("conflicts");
const start = (): Item[] => {
  if (flag === null || flag === "notice") return [];
  const list = flag === "all" ? all() : all().slice(0, 4);
  return flag === "plain" ? list.map(({ suggestion: _s, ...c }) => c) : list;
};
let conflicts = start();
let notices: Item[] =
  flag === "notice" || flag === "all"
    ? [{ id: "n1", unit: { kind: "setting", name: "", path: ".synthesis/project.toml" }, piece: { kind: "value", key: ["graduationPassBudget"] }, was: me(4, "09:10"), now: anna(6, "10:50") }]
    : [];

const isOpen = (c: Item) => !c.decision;
export const openConflicts = () => conflicts.filter(isOpen).length;

export const noticeCount = () => notices.length;

export function conflictInbox(): Item[] {
  const open = conflicts.filter(isOpen);
  if (open.length === 0) return [];
  return [{
    id: "conflict", kind: "conflict", group: "approvals", title: "Anna Weber", itemId: null, itemIds: [], featureIds: [], runId: null, proposalRef: null, from: null, askedBy: null,
    waitingCount: open.length, liveUntil: null, since: today("10:42"), conflict: { open: open.length, suggested: open.filter((c) => c.suggestion?.use).length },
  }];
}

const list = () => structuredClone({ conflicts, notices, joined: conflicts.length > 0 ? 14 : 0, plan: PLAN });

export function conflictsCommand(cmd: string, a: any, changed: () => void): { value: unknown } | null {
  switch (cmd) {
    case "list_synthesis_conflicts":
      return { value: list() };
    case "decide_synthesis_conflicts": {
      const refused: Item[] = [];
      conflicts = conflicts.map((c) => {
        const d = a.decisions.find((x: Item) => x.id === c.id);
        if (!d) return c;
        if (d.use === "text" && d.text.trim() === "13") {
          refused.push({ id: c.id, reason: "conflict_result_invalid" });
          return c;
        }
        const value = d.use === "text" ? d.text : d.use === "waiting" ? c.waiting.value : c.inUse.value;
        return { ...c, decision: { use: d.use, text: d.text, at: today("11:10"), value } };
      });
      changed();
      return { value: { list: list(), renewed: [], refused } };
    }
    case "undo_synthesis_conflict":
      conflicts = conflicts.map((c) => (c.id === a.id ? { ...c, decision: undefined } : c));
      changed();
      return { value: { list: list(), renewed: [], refused: [] } };
    case "close_synthesis_conflicts":
      conflicts = conflicts.filter(isOpen);
      notices = [];
      changed();
      return { value: list() };
    case "read_synthesis_conflict_image":
      return { value: picture(a.side === "waiting") };
    default:
      return null;
  }
}
