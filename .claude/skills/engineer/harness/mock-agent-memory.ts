/**
 * The memory of the default agent for the UI harness (`MEM-agent-memory.md`).
 *
 * The entries are seeded. A discussion shows demo memory lines only while the
 * flag is set, so other verifications see none:
 *
 * ```js
 * localStorage.setItem("harness.memory", "1")  // then open a discussion
 * localStorage.setItem("harness.memory", "broken")  // the file can not be read
 * ```
 */
type Any = Record<string, any>;

/** AGR-FR-KILA: the identity of the default agent, which owns the entries. */
export const MEMORY_OWNER = "6f0d4a52-8b1e-4c0e-9d5b-2f6f7f1c3a90";

let settings = { enabled: true, review: true };
let seq = 0;

const entry = (id: string, scope: string, kind: string, title: string, body: string, over: Any = {}) => ({
  entry: {
    id,
    scope,
    kind,
    title,
    body,
    status: "active",
    supersededBy: null,
    sources: [],
    discussionId: null,
    expiresAt: null,
    pinned: false,
    createdAt: "2026-12-02T09:00:00Z",
    updatedAt: "2026-12-02T09:00:00Z",
    confirmedAt: "2026-12-20T09:00:00Z",
    usedAt: "2026-12-24T09:00:00Z",
    ...over,
  },
  needsCheck: [] as Any[],
});

let entries = [
  entry("m1", "author", "preference", "Short answers", "At most four sentences, with one recommendation and its reason.", { pinned: true }),
  entry("m2", "author", "preference", "Simplified Technical English", "Use it in each document, comment, and commit message."),
  entry("m3", "author", "fact", "Working hours", "The author reviews in the morning, Warsaw time.", { discussionId: "d" }),
  entry("m4", "project", "decision", "Exports keep the page width of the editor", "A page of an export has the width that the author set for the editor, because a narrow table was not readable. The PDF export keeps its own margins.", { discussionId: "d" }),
  {
    ...entry("m5", "project", "fact", "Lab projects are throwaway", "Each run of the lab makes its projects again, so no data in them matters."),
    needsCheck: [{ kind: "file", ref: "docs/development.md", state: "changed" }],
  },
  entry("m6", "project", "decision", "Freeze before the fair", "No release goes out before the fair in May.", { expiresAt: "2027-05-10T23:59:59Z" }),
  entry("m7", "project", "decision", "Payments use Stripe", "Payments go through Stripe in every region.", { status: "superseded", supersededBy: "m4" }),
];

const flag = () => (typeof localStorage === "undefined" ? null : localStorage.getItem("harness.memory"));
const undone = new Set<string>();

function demoEvents() {
  const at = new Date(Date.now() + 1000).toISOString();
  const event = (id: string, change: string, title: string, over: Any = {}) => ({
    id, owner: MEMORY_OWNER, scope: "project", at, change, entryId: "m4", title, cause: "agent", turnId: "t",
    dreamId: null, reason: null, kind: "decision", merged: false,
    undoable: change !== "erased" && !undone.has(id), undone: undone.has(id), ...over,
  });
  return [
    event("ev1", "superseded", "Payments use Stripe", { entryId: "m7" }),
    event("ev2", "added", "Exports keep the page width of the editor"),
    event("ev3", "erased", ""),
  ];
}

/** DRM: what the agent did with its memory in the night. */
function demoDream() {
  const at = new Date(Date.now() - 5.5 * 60 * 60_000).toISOString();
  const change = (id: string, title: string, reason: string, over: Any = {}) => ({
    id, owner: MEMORY_OWNER, scope: "project", at, change: "added", entryId: "m4", title, cause: "dream", turnId: null, dreamId: "n1",
    reason, kind: "decision", merged: false, undoable: !undone.has(id), undone: undone.has(id), ...over,
  });
  const changes = [
    change("dr1", "Ask one question at a time about money rules", "You answered only the first of several questions on 3 days.", { kind: "practice" }),
    change("dr2", "A restart helps when the test database is not reachable", "It helped in 2 of 2 runs.", { kind: "observation" }),
    change("dr3", "Buttons that pay are green", "You changed the colour in 2 edits on 26 December."),
    change("dr4", "Refunds until 48 hours before the start", "2 entries said the same. The newer words stay.", { merged: true }),
    change("dr5", "Refunds until 24 hours before the start", "", { change: "superseded" }),
  ];
  return { id: "n1", startedAt: at, endedAt: at, outcome: "done", calls: 6, inputTokens: 41_000, changes };
}

/** `undefined` for a command that is not one of the memory. */
export function memoryCommand(cmd: string, a: Any): unknown {
  if (!cmd.includes("agent_memory") && cmd !== "list_agent_dreams") return undefined;
  if (flag() === "broken" && !cmd.endsWith("settings")) throw "memory_unavailable";
  if (!cmd.endsWith("settings") && a.owner !== MEMORY_OWNER) throw "memory_unknown_owner";
  const found = entries.find((e) => e.entry.id === a.id);
  switch (cmd) {
    case "load_agent_memory_settings":
      return settings;
    case "save_agent_memory_settings":
      return (settings = a.settings);
    case "list_agent_memory": {
      const words = String(a.query ?? "").toLowerCase().split(/\s+/).filter(Boolean);
      return entries.filter(({ entry: e }) => {
        const text = `${e.title} ${e.body}`.toLowerCase();
        return e.scope === a.scope && (!a.status || e.status === a.status) && words.every((w) => text.includes(w));
      });
    }
    case "save_agent_memory_entry": {
      if (/sk-|ghp_|password/i.test(`${a.draft.title} ${a.draft.body}`)) throw "memory_secret";
      const now = new Date().toISOString();
      const next = entry(found?.entry.id ?? `n${++seq}`, a.scope, a.draft.kind, a.draft.title, a.draft.body, {
        expiresAt: a.draft.expiresAt ? `${a.draft.expiresAt}T23:59:59Z` : null,
        updatedAt: now,
        confirmedAt: now,
      });
      entries = found ? entries.map((e) => (e === found ? next : e)) : [next, ...entries];
      return next.entry;
    }
    case "pin_agent_memory_entry":
      if (!found) throw "memory_not_found";
      entries = entries.map((e) => (e === found ? { ...e, entry: { ...e.entry, pinned: a.pinned } } : e));
      return found.entry;
    case "erase_agent_memory":
      entries = entries.filter((e) => (a.id ? e.entry.id !== a.id : e.entry.scope !== a.scope));
      return null;
    case "retire_agent_memory_entry":
      if (!found) throw "memory_not_found";
      entries = entries.map((e) => (e === found ? { ...e, entry: { ...e.entry, status: "retired" } } : e));
      return { ...found.entry, status: "retired" };
    case "list_agent_dreams":
      return flag() === "1" ? [demoDream()] : [];
    case "list_agent_memory_events":
      return flag() === "1" ? demoEvents() : [];
    case "undo_agent_memory_change":
      undone.add(a.eventId);
      return null;
    default:
      return undefined;
  }
}
