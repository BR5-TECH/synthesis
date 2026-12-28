/** The rest of the project `acme`: its files, commits, notes, runs, and settings. */
import { ago } from "./demo-change";

type Row = Record<string, any>;
type Answer = (answer: any, args: Row) => unknown;

const DAY = 24;
const asked = (name: string) => new URLSearchParams(location.search).get(name);

/** `RET-vault-retries.md`, the document with a diagram. */
const RETRIES = `# Retries of the card vault

The card form gets a token from the vault. When the vault does not answer, the form tries again two times, and then it tells the shopper.

\`\`\`mermaid
flowchart LR
  Form[Card form] --> Vault{Vault answers?}
  Vault -- yes --> Pay[Take the payment]
  Vault -- no --> Form
  Vault -- no, two times --> Say[Tell the shopper]
\`\`\`

## Requirements

1. **RET-FR-01** The form waits 2 seconds before each new try.
2. **RET-FR-02** After the second try, the message says that no money moved.
`;

const CAPTURE = `# Card capture

The hosted checkout takes a card and sends a token to the payment service. No server of the shop sees the number of the card.

## Requirements

1. **CAP-FR-01** The card form gets a token before it sends the order.
2. **CAP-FR-02** A declined card shows the reason in words that a shopper understands.
3. **CAP-FR-03** No log holds the number of a card.
`;

const BODIES: Row = {
  "specifications/ui/DIA-diagrams.md": RETRIES,
  "specifications/ui/LIB-library.md": CAPTURE,
};

const HIDDEN_FILES = [
  ...(asked("openspec") ? [] : ["openspec/changes/add-logout-3f2a"]),
  "handbook",
  "api",
  "architecture",
  "specifications/ui/CLM-calm-fence.md",
  "specifications/ui/MKP-markup.md",
];

const changed = (path: string, addedLines: number, removedLines: number, changeStatus = "modified") => ({
  id: path,
  path,
  name: path.split("/").pop(),
  changeStatus,
  addedLines,
  removedLines,
  isBinary: false,
  ...(path.endsWith(".md") ? { artifactType: "spec", typeSource: "inferred" } : {}),
  repository: "",
  entryKind: "file",
});

const UNCOMMITTED = [
  changed("specifications/checkout/REF-refunds.md", 18, 4),
  changed("specifications/checkout/RET-vault-retries.md", 9, 3),
  changed("specifications/checkout/RCP-receipts.md", 42, 0, "untracked"),
  changed("src/refunds/create.ts", 61, 12),
  changed("tests/refunds.test.ts", 48, 0),
];

const LANDED: [title: string, kind: string, days: number][] = [
  ["Refund API", "draft", 1],
  ["Card fingerprint", "draft", 2],
  ["Card vault", "draft", 4],
  ["Update the test cards", "direct", 5],
];

const COMMITS: [subject: string, author: string, hours: number][] = [
  ["Reserve the amount before a refund", "Mia", 2],
  ["Refuse a refund that is larger than the payment", "Mia", 5],
  ["Describe the retries of the card vault", "Leo", 22],
  ["Keep the currency of the payment in a refund", "Mia", 27],
  ["Show the reason of a declined card", "Leo", 46],
  ["Add the card fingerprint", "Mia", 52],
  ["Limit the tries for each card", "Leo", 70],
];

const file = (path: string, status: string) => ({ path, status, isBinary: false });

const note = (id: string, body: string, days: number, over: Row = {}, list: Row = {}) => ({
  note: {
    id,
    body,
    scope: { kind: "project" },
    createdAt: ago(days * DAY),
    updatedAt: ago(days * DAY),
    ...over,
  },
  unresolved: false,
  ...list,
});

const on = (path: string) => ({ scope: { kind: "entity", entityId: path, entityPath: path } });

const NOTES = () => [
  note("n-1", "Ask the bank if a refund in yen can have decimals.", 0.2, on("specifications/checkout/REF-refunds.md"), {
    entityName: "REF-refunds.md",
  }),
  note("n-2", "Send the **test cards** to the QA team.", 1, { reminder: ago(-22.5) }),
  note("n-3", "Ideas for the start page:\n\n- Payouts of this week\n- Open disputes", 3),
];

const document = (id: string, name: string, format: string) => ({
  id: `doc-${id.repeat(16)}`,
  path: `/Users/mia/reference/${name}`,
  name,
  format,
  status: "available",
  revision: "r1",
});

/** The runs that the Runs panel shows, with the hours since they started. */
const RUNS: Record<string, number> = { "rt-work": 1.7, "rt-ask": 1.7, "run-t7": 1.2, "run-t1": 20, "rt-done": 30 };

/** `answer` with other words for the `label` of each thing that work waits on. */
const each = (answer: any, labels: Record<string, string>): any =>
  JSON.parse(JSON.stringify(answer), (key, value) => (key === "label" ? (labels[value] ?? value) : value));

const hosts = (rows: Row[]) =>
  rows
    .filter((row) => ["gpu", "lab"].includes(row.alias))
    .map((row) => ({ ...row, user: "mia", alias: { gpu: "workstation", lab: "office" }[row.alias as string] }));

/** The feature "Card capture" of the plan. */
const STORIES = [
  "The shop shows the checkout of acme, and no server of the shop sees the number of a card.",
  "",
  "Value: a shop needs no card audit of its own",
  "",
  "### S1 Pay with a card",
  "",
  "```gherkin",
  "Scenario: a card is accepted",
  "  Given an order of 40 EUR",
  "  When the shopper pays",
  "  Then the shop gets a token",
  "",
  "Scenario: a card is declined",
  "  Given a card with no money",
  "  When the shopper pays",
  "  Then the form says why",
  "```",
  "",
  "## Qualities",
  "",
  "- No log holds the number of a card.",
].join("\n");

/** What one commit changes in one file. */
const DIFF = {
  isBinary: false,
  hunks: [
    {
      header: "@@ -14,6 +14,7 @@ createRefund",
      lines: [
        "  const left = await amountLeft(payment);",
        "  if (amount.isMoreThan(left)) {",
        "    throw new RefundTooLarge(left);",
        "  }",
        "-  return bank.refund(payment, amount);",
        "+  const held = await reserve(payment, amount);",
        "+  return bank.refund(payment, held);",
        " }",
      ].map((text, i) => ({
        kind: text[0] === "-" ? "del" : text[0] === "+" ? "add" : "context",
        ...(text[0] === "+" ? {} : { oldLineno: 14 + i - (i > 6 ? 2 : 0) }),
        ...(text[0] === "-" ? {} : { newLineno: 14 + i - (i > 4 ? 1 : 0) }),
        content: text.slice(text[0] === " " && i < 4 ? 0 : 1),
      })),
    },
  ],
};

const entry = (row: Row, over: Row) => ({ ...row, ...over, card: undefined });

const agents = (rows: Row[]) =>
  rows
    .filter((row) => row.agent.id !== "agt-long")
    .map((row) => {
      const over = {
        "agt-scribe": { nickname: "writer", title: "Technical writer", modelId: "claude-sonnet-5" },
        "agt-sec": { nickname: "security", title: "Security reviewer" },
        "agt-arch": { nickname: "architect", title: "Software architect" },
      }[row.agent.id as string];
      return over ? { ...row, availability: "ready", agent: entry(row.agent, over) } : row;
    });

const MEMORY: Record<string, [title: string, body: string]> = {
  m2: ["Plain words", "No jargon in a text that a shop reads."],
  m3: ["Working hours", "Mia reads the open questions in the morning."],
};

const bus = (name: string, payload: unknown) => (window as any).__fireBusEvent?.(name, payload);
let searches = 0;

/** SCH: the results of a search come as an event. */
function search() {
  const searchId = `demo-search-${++searches}`;
  const found = (path: string, group: string, line: number, snippet: string, over: Row = {}) => ({
    id: path,
    name: path.split("/").pop(),
    path,
    ordinal: line,
    group,
    matchKind: "content",
    line,
    snippet,
    ...over,
  });
  const spec = { subtype: "spec", editContext: "standalone" };
  const hits = [
    found("specifications/checkout/REF-refunds.md", "artifact", 9, "A refund has an amount. With no amount, it gives back all that is left.", spec),
    found("specifications/checkout/RCP-receipts.md", "artifact", 21, "The receipt of a refund names the amount that stays paid.", spec),
    found("src/refunds/create.ts", "file", 14, "export async function createRefund(payment: Payment, amount: Money) {"),
  ];
  setTimeout(() => {
    bus("search-results", { searchId, hits });
    bus("search-ended", { searchId, reason: "completed", total: hits.length });
  }, 30);
  return searchId;
}

export const PROJECT: Record<string, Answer> = {
  // `?panel=<pixels>` is the height of the bottom panel, `?side=<fraction>` is the
  // width of the side panel, and `?side=0` hides it.
  load_layout_preferences: (answer) => ({
    ...answer,
    ...(asked("panel") ? { bottomPanelHeight: Number(asked("panel")) } : {}),
    ...(asked("side") === "0" ? { verticalPanelHidden: true } : {}),
    ...(Number(asked("side")) > 0 ? { verticalPanelFraction: Number(asked("side")) } : {}),
  }),
  // `?activeBranch=<name>`: the harness reads it too, for the guard of a main branch.
  get_active_worktree: (answer) => ({ ...answer, branch: asked("activeBranch") ?? answer.branch }),
  list_worktrees_and_branches: (answer) => ({
    ...answer,
    worktrees: answer.worktrees.map((row: Row) =>
      row.isActive && asked("activeBranch") ? { ...row, branch: asked("activeBranch") } : row,
    ),
  }),
  list_recent_projects: () => [
    { name: "acme", path: "/Users/demo/dev/acme", lastOpenedAt: ago(1), pinned: true },
    { name: "storefront", path: "/Users/demo/dev/storefront", lastOpenedAt: ago(20) },
    { name: "shop-app", path: "/Users/demo/dev/shop-app", lastOpenedAt: ago(4 * DAY) },
    { name: "handbook", path: "/Users/demo/dev/handbook", lastOpenedAt: ago(16 * DAY) },
  ],
  list_tree_children: (rows) =>
    rows
      .filter((row: Row) => !HIDDEN_FILES.includes(row.id))
      .map((row: Row) => ({ ...row, name: { ui: "checkout", core: "platform" }[row.name as string] ?? row.name })),
  load_artifact_contents_by_id: (answer, { id }) => (BODIES[id] ? { ...answer, body: BODIES[id] } : answer),
  list_work_streams: (rows) => {
    const [first] = rows;
    const own = (id: string, name: string, busyRunId: string | null) => ({
      ...first,
      queuedRunCount: 0,
      stream: {
        ...first.stream,
        id,
        name,
        branch: `synthesis/stream/${name}`,
        worktreePath: `/Users/mia/.synthesis/streams/${name}`,
        busyRunId,
      },
    });
    return [own("s-rt", "refund-api", "rt-work"), own("s-4", "payouts", null), own("s-1", "receipts", null)];
  },
  list_graduation_queue: (answer) => ({
    ...answer,
    runs: answer.runs
      .filter((run: Row) => run.id in RUNS)
      .map((run: Row) => ({ ...run, enqueuedAt: ago(RUNS[run.id]) })),
  }),
  list_uncommitted_changes: (answer) => ({
    ...answer,
    repositories: answer.repositories?.filter((row: Row) => row.path === ""),
    entries: UNCOMMITTED,
  }),
  get_uncommitted_diff_totals: (answer) => ({ ...answer, addedLines: 178, removedLines: 19 }),
  list_branch_completed_runs: (_, { branch }) =>
    LANDED.map(([title, kind, days], i) => ({
      runId: `g-done-${i + 1}`,
      title,
      draftId: "",
      draftName: kind === "draft" ? title : "",
      kind,
      landing: { branch: branch ?? "main", commit: String(i + 1).repeat(40), at: ago(days * DAY) },
      runSummary: { title, description: `${title}.` },
    })),
  list_commit_history: (answer) => ({
    ...answer,
    commits: answer.commits.slice(0, COMMITS.length).map((commit: Row, i: number) => {
      const [subject, author, hours] = COMMITS[i];
      return {
        ...commit,
        subject,
        message: `${subject}\n\nTwo people can refund the same payment at the same time.\nEach refund now reserves its amount first.`,
        authorName: author,
        authorEmail: `${author.toLowerCase()}@example.com`,
        authoredAt: Math.floor(Date.parse(ago(hours)) / 1000),
        refs: i === 0 ? ["feature/partial-refunds"] : i === 3 ? ["main", "origin/main"] : [],
      };
    }),
  }),
  list_commit_files: () => [
    file("specifications/checkout/REF-refunds.md", "modified"),
    file("src/refunds/create.ts", "modified"),
    file("src/refunds/store.ts", "added"),
    file("tests/refunds.test.ts", "modified"),
  ],
  get_commit_file_diff: () => DIFF,
  load_feature_stories: (answer) => ({ ...answer, text: STORIES }),
  // Only the picture of an OpenSpec change needs a project that uses OpenSpec.
  get_openspec_status: (answer) => (asked("openspec") ? answer : { ...answer, usesOpenspec: false, active: false }),
  load_project_config: (answer) => ({ ...answer, graduationConcurrencyLimit: 3 }),
  get_graduation_capacity: () => ({ limit: 3, inUse: 2, executorsFull: false, waitingForSlot: [] }),
  list_all_notes: NOTES,
  list_project_notes: NOTES,
  list_notes_for_entity: () => [],
  list_documents: () => ({
    sources: [{ kind: "folder", path: "/Users/mia/reference", status: "available", origin: "manual" }],
    documents: [
      document("a1", "bank-api.pdf", "pdf"),
      document("b2", "card-network-rules.pdf", "pdf"),
      document("c3", "decline-codes.md", "markdown"),
      document("d4", "shop-interviews.txt", "text"),
    ],
  }),
  start_search: search,

  list_personal_agents: agents,
  list_project_agents: agents,
  list_ai_api_integrations: (rows) =>
    rows.map((row: Row) => (row.verifiedAt ? { ...row, verifiedAt: "2026-12-20T10:00:00Z" } : row)),
  load_project_docker_images: (rows) =>
    rows.map((row: Row) =>
      row.vendor === "claude_code" ? { ...row, dockerfile: "docker/agent.Dockerfile", dockerfileState: "valid" } : row,
    ),
  terminal_persistence_status: () => "available",
  list_terminals: (rows) =>
    rows
      .filter((row: Row) => row.state === "running")
      .map((row: Row) => ({ ...row, label: { "Host shell 1": "Tests", "Claude Code 1": "Claude Code" }[row.label as string] })),
  list_host_sources: (answer) => ({ ...answer, config: hosts(answer.config) }),
  list_ssh_config_hosts: (answer) => hosts(answer),
  // The names of the changes that the tasks of the plan have.
  open_draft: (answer, { id }) => {
    const name = { "d-tok": "Tokenize card numbers", "d-card": "Card form", "d-payout": "Payout schedule" }[id as string];
    return { ...answer, sequence: null, superseded: null, ...(name ? { id, name, promptPath: `${name}.md` } : {}) };
  },
  preview_factory_go: (answer) => each(answer, { t1: "Tokenize card numbers", "Publish the refund API": "Get the test server of the bank" }),
  // Nobody writes an answer now.
  list_agent_turns: () => [],
  list_agent_memory: (rows) =>
    rows.map((row: Row) => {
      const words = MEMORY[row.entry.id];
      return words ? { ...row, entry: { ...row.entry, title: words[0], body: words[1] } } : row;
    }),
  list_github_tokens: (rows) =>
    rows.slice(0, 1).map((row: Row) => ({ ...row, addedAt: "2026-11-02T08:00:00Z", lastVerifiedAt: "2026-12-27T10:00:00Z" })),
  list_github_apps: (rows) =>
    rows.map((row: Row) => ({
      ...row,
      missingPermissions: [],
      installations: row.installations.map((held: Row) => ({ ...held, missingPermissions: [] })),
    })),
  list_mcp_servers: (rows) => rows.filter((row: Row) => ["tracker", "docs", "notes"].includes(row.id)),
  load_executor_pool: (answer) => ({
    ...answer,
    executors: answer.executors.map((row: Row) =>
      row.providerId ? { ...row, state: "ready", message: null, code: undefined } : row,
    ),
  }),
};
