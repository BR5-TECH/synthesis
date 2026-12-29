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

const GERALD = { kind: "agent", id: MEMORY_OWNER, name: "Gerald", model: "sonnet" };
const person = (name: string, over: Any = {}) => ({ kind: "person", id: `github.com/${name}`, name, ...over });
const said = (name: string, at: string) => ({ actor: person(name), at: `${at}T09:00:00Z`, commentId: "c" });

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
    tags: [],
    checkAt: null,
    people: [],
    writer: { actor: GERALD, at: "2026-12-20T09:00:00Z" },
    checks: [],
    imported: null,
    ...over,
  },
  trust: "none",
  checked: null as Any | null,
  checkDue: false,
  needsCheck: [] as Any[],
});

let entries = [
  entry("m1", "author", "preference", "Short answers", "At most four sentences, with one recommendation and its reason.", { pinned: true }),
  entry("m2", "author", "preference", "Simplified Technical English", "Use it in each document, comment, and commit message."),
  entry("m3", "author", "fact", "Working hours", "The author reviews in the morning, Warsaw time.", { discussionId: "d" }),
  entry("m4", "project", "decision", "Exports keep the page width of the editor", "A page of an export has the width that the author set for the editor, because a narrow table was not readable. The PDF export keeps its own margins.", { discussionId: "d", tags: ["export"], people: [said("ann", "2026-12-20")], pinned: true }),
  {
    ...entry("m5", "project", "fact", "Lab projects are throwaway", "Each run of the lab makes its projects again, so no data in them matters."),
    needsCheck: [{ kind: "file", ref: "docs/development.md", state: "changed" }],
  },
  entry("m6", "project", "decision", "Freeze before the fair", "No release goes out before the fair in May.", { expiresAt: "2027-05-10T23:59:59Z", people: [said("raver119", "2026-12-22"), said("ben", "2026-12-23")], tags: ["release"] }),
  {
    ...entry("m8", "project", "fact", "The GitHub stacks API needs Enterprise Server 3.21", "Older servers answer with 404. The app then uses normal pull requests.", {
      sources: [{ kind: "url", ref: "https://docs.github.com/en/rest/stacks" }], checkAt: "2026-12-28T00:00:00Z", tags: ["github"],
    }),
    trust: "agent",
    checked: { actor: GERALD, at: "2026-12-26T09:00:00Z" },
    checkDue: true,
  },
  entry("m9", "project", "fact", "The staging system has test data only", "It is safe to erase it at any time.", {
    imported: { by: person("raver119"), at: "2026-12-28T09:00:00Z", importId: "i0" },
    people: [{ ...said("ben", "2026-11-02"), actor: person("ben", { claimed: true }) }],
    writer: { actor: person("ben", { claimed: true }), at: "2026-11-02T09:00:00Z" },
  }),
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

/** OKF contract surface `ImportPreview`: one concept for each group and reason. */
function demoPreview() {
  const claimed = (name: string) => ({ ...said(name, "2026-12-09"), actor: person(name, { claimed: true }) });
  const concept = (path: string, title: string, body: string, over: Any = {}) => ({
    path, title, body, kind: "fact", type: "Fact", outcome: "new", reason: null, similarTo: [] as string[], rule: false,
    people: [claimed("ben")], writer: { ...GERALD, claimed: true }, keysLeftOut: false, ...over,
  });
  return {
    title: "Payments",
    okfVersion: "0.3",
    digest: "d1",
    concepts: [
      concept("decisions/refunds.md", "Refunds go through the ledger service", "The ledger is the one place that knows the balance.", { kind: "decision", type: "Decision" }),
      concept("facts/vault.md", "The card vault runs in one region", "It is in Frankfurt, and a second region is planned.", { outcome: "similar", similarTo: ["Card vault runs in Frankfurt"] }),
      concept("metrics/margin.md", "Gross margin", "Net amount less the full cost of the goods.", { type: "Metric", people: [], writer: { kind: "agent", id: "docs-agent/1.0", name: "docs-agent/1.0", claimed: true }, keysLeftOut: true }),
      concept("decisions/freeze.md", "Freeze before the fair", "No release goes out in May.", { kind: "decision", type: "Decision", outcome: "newer", similarTo: ["Freeze before the fair"] }),
      concept("preferences/risk.md", "Name the risk before the solution", "Say first what can go wrong.\nThen give one solution.", { kind: "preference", type: "Preference", rule: true }),
      concept("playbooks/incident.md", "Incident playbook", "", { type: "Playbook", outcome: "skipped", reason: "too_long" }),
      concept("facts/old.md", "Old margin formula", "", { outcome: "skipped", reason: "not_current" }),
      concept("facts/lab.md", "Lab projects are throwaway", "Each run makes them again.", { outcome: "unchanged" }),
    ],
  };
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
    case "confirm_agent_memory_entry": {
      if (!found) throw "memory_not_found";
      const checked = { actor: person("raver119"), at: new Date().toISOString() };
      const next = { ...found, trust: "person", checked, checkDue: false, needsCheck: [] };
      entries = entries.map((e) => (e === found ? next : e));
      return next.entry;
    }
    case "export_agent_memory":
      if (String(a.destination).includes("readonly")) throw "write_failed";
      return { path: a.destination, count: entries.filter(({ entry: e }) => e.scope === a.scope && (a.includeInactive || e.status === "active")).length };
    case "preview_agent_memory_import":
      return demoPreview();
    case "import_agent_memory": {
      const added = demoPreview().concepts.filter((c) => a.selected.some((s: Any) => s.path === c.path));
      const imported = { by: person("raver119"), at: new Date().toISOString(), importId: "i1" };
      entries = [
        ...added.map((c, at) => entry(`i1-${at}`, a.scope, c.kind, c.title, c.body, { imported, people: c.people, writer: { actor: c.writer, at: imported.at } })),
        ...entries,
      ];
      return { importId: "i1", added: added.length, updated: 0, leftOut: 0 };
    }
    case "undo_agent_memory_import": {
      const before = entries.length;
      entries = entries.filter((e) => e.entry.imported?.importId !== a.importId);
      return { undone: before - entries.length, stayed: 0 };
    }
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
