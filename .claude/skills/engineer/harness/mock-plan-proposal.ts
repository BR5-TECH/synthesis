/*
 * A plan proposal of the Dashboard conversation (DPR), for UI auditing only.
 *
 * `?talkPlan` ends the conversation with a new feature and two tasks.
 * `?talkPlan=large` has a new milestone with three features, `=change` a
 * change of an approved task, and `=stops` a Go that stops at the second task.
 * `=ticket` takes the ticket #290 with one new task, and waits in the inbox too.
 * `=ticketLong` does so with long texts and more changed fields. `&goOverlap`
 * gives its preview an overlap, so its Go opens the Go window.
 * `window.__changePlan()` changes the text of one task, as the agent does.
 */

import { NOT_HANDLED } from "./mock-github-polling";

const THREAD = "factory-floor-1";
const ID = "pp-plan";
const mode = new URLSearchParams(location.search).get("talkPlan");
export const talksPlan = mode !== null;
/** `?drift` ends with the plan of its work (see mock-drift.ts). */
const plansDrift = new URLSearchParams(location.search).has("drift");
let stops = mode === "stops";
const takesTicket = mode === "ticket" || mode === "ticketLong";
const overlaps = new URLSearchParams(location.search).has("goOverlap");

const row = (key: string, kind: string, fields: any) => ({ key, kind, fields, state: "waiting", blockedBy: null, error: null, result: null });

const FEATURE = `The application reads the model lists of each configured provider in the background when it starts. A list is then as new as the provider, and you do not press Verify for it.

Value: you see a new model on the day of its release.

### S1 Refresh at start

As an author, I want new models in each selector, so that I do not press Verify.

\`\`\`gherkin
Scenario: a new model shows after a start
  Given Anthropic released a model after the last Verify
  When the author starts the application
  Then the model selector shows the new model

Scenario: a refresh that fails changes no list
  Given the computer is offline
  When the author starts the application
  Then each selector shows the old list with its age
\`\`\`

## Out of scope

- A refresh while the application runs.
- A list of a provider with no key.
`;
const TASK = (who: string, day = "one day") => `## What the system must do

- Read the model list of each ${who} provider that has a key, after the window shows.
- Replace a stored list only when the provider sends at least one model.
- Show the age of a list that is older than ${day}.

## Qualities

- The start of the application does not wait for a provider.
- No log line holds a key.
`;

const feature = (key: string, title: string, over: any = {}) =>
  row(key, "create_issue", { title, body: FEATURE, type: "Feature", milestone: { number: 1, title: "Beta" }, labels: [], hld: ["PAY-1"], ...over });
const task = (key: string, name: string, parentRow: string, who: string, after: string[] = []) =>
  row(key, "new_draft", { name, body: TASK(who), parentRow, after: after.map((r) => ({ row: r })) });

/** MPR-FR-XTPU: a defect that takes the ticket #290, with its one task. */
const ticketRows = (title: string, body: string, was: any, over: any = {}) => [
  row("f", "create_issue", {
    title,
    body,
    type: "Bug",
    labels: [],
    ticket: { number: 290, url: "https://github.com/acme/widgets/issues/290", type: "Bug", labels: [], milestone: null, parent: null, hld: [], updatedAt: at, inPlan: false, ...was },
    ...over,
  }),
  task("t1", "End the export when the disk is full", "f", "AI"),
];
const at = new Date(Date.now() - 4 * 60_000).toISOString();
const TICKET_WAS = "The export hangs when the disk is full.\n\nI must stop the application to go on.\n";
const TICKET_NOW = "The export hangs when the disk is full, and shows no message.\n\nI must stop the application to go on.\n\n## Acceptance checks\n\n- The export ends with an error that names the full disk.\n- The application stays usable.\n";
const LONG_PATH = "/Users/demo/Library/Application-Support/acme/exports/2026-12-30T10-15-00.000Z/comments-export-with-a-very-long-name-and-no-space-at-all.partial.json";
const long = (text: string) => `${text}\n\n## Steps\n\n${Array.from({ length: 24 }, (_, i) => `${i + 1}. Export the comments of the project number ${i + 1} to a disk that has less space than the export needs, and wait for the end.`).join("\n")}\n\n\`\`\`\nError: ENOSPC: no space left on device, write '${LONG_PATH}'\n\`\`\`\n\nThe file is ${LONG_PATH}\n\n| Disk | Free space | Result of the export |\n| --- | --- | --- |\n| Internal | 12 MB | hangs with no message |\n`;

const SETS: Record<string, any[]> = {
  ticket: ticketRows("Export ends with an error when the disk is full", TICKET_NOW, { title: "Export hangs", body: TICKET_WAS }),
  ticketLong: ticketRows(
    "Export of the comments of a project with many documents ends with a clear error when the disk is full or the folder is read-only",
    long(TICKET_NOW),
    { title: `Export hangs forever and nothing helps, see ${LONG_PATH}`, body: long(TICKET_WAS), labels: ["export"] },
    { labels: ["export", "needs-triage-by-the-platform-team"], priority: "High", hld: ["PAY-1", "PAY-2"], milestone: { number: 1, title: "Beta" } },
  ),
  "": [
    feature("f", "Model lists stay current"),
    task("t1", "Refresh the model lists of AI providers", "f", "AI"),
    task("t2", "Refresh the models and voices of voice providers", "f", "voice", ["t1"]),
  ],
  large: [
    row("m", "create_milestone", { title: "Remote control from a phone", description: "The author answers and starts work away from the desk." }),
    feature("f1", "Phone shows what waits", { milestone: undefined, milestoneRow: "m" }),
    task("a1", "Show the list of decisions", "f1", "phone"),
    task("a2", "Show the last known list offline", "f1", "phone", ["a1"]),
    feature("f2", "Answer a question from the phone", { milestone: undefined, milestoneRow: "m" }),
    task("b1", "Answer a question of a run", "f2", "phone", ["a1"]),
    feature("f3", "Start a run from the phone", { milestone: undefined, milestoneRow: "m" }),
    task("c1", "Start an approved task", "f3", "phone", ["b1"]),
  ],
  change: [
    row("c", "modify_issue", {
      number: "t3",
      title: "3-D Secure challenge",
      baseUpdatedAt: "",
      changes: [
        { field: "priority", before: "normal", after: "high" },
        { field: "body", before: TASK("AI"), after: TASK("AI", "one week") },
      ],
    }),
  ],
};
const DRIFT_ROWS = [
  feature("f", "Build what the HLD promises", { body: "The HLD promises a content security policy and MCP tools in each discussion." }),
  task("d1", "Give the window a content security policy", "f", "window"),
  task("d2", "Give Factory discussions your MCP tools", "f", "discussion"),
];
const rows: any[] = plansDrift ? DRIFT_ROWS : (SETS[mode ?? ""] ?? SETS[""]);
const text: Record<string, string[]> = {
  "": ["Refresh at application start. Keep the old list when it fails. Do the voice providers too.", "4 specifications. No open task, and no run."],
  large: ["A web page and no native app. The relay keeps no message. At most 3 phones.", "6 specifications, and 1 open task: Reconnect after sleep."],
};

/** The last two comments of the conversation. */
export function planComments(say: (author: unknown, body: string, at: string, over?: any) => any, me: unknown, agent: unknown): any[] {
  if (!talksPlan) return [];
  return [
    say(me, "Let's add auto-refresh maybe?", new Date(Date.now() - 6 * 60_000).toISOString()),
    say(agent, "<spoken>Here is the plan.</spoken>\n\nNothing is open any more, so here is the plan. I assumed one thing: a provider with no key stays as it is.", at, {
      id: "plan-1",
      attachments: [{ kind: "mapPlanProposal", proposalId: ID }],
    }),
  ];
}

const proposal = () => {
  const [decided, touches] = text[mode ?? ""] ?? (mode === "change" ? [] : text[""]);
  return structuredClone({ id: ID, discussionId: THREAD, source: takesTicket ? "github" : "file", commentId: "plan-1", createdAt: at, decided, touches, rows });
};
const changed = () => queueMicrotask(() => (window as any).__fireBusEvent?.("map-plan-proposals-changed", { discussionId: THREAD }));
(window as any).__changePlan = () => {
  const r = rows.find((x) => x.kind === "new_draft");
  r.fields.body = TASK("AI", "one week");
  changed();
};

const accept = (r: any, edits?: any) => {
  Object.assign(r.fields, edits);
  r.state = "accepted";
  r.result = r.kind === "new_draft" ? { draftId: `made-${r.key}` } : { issueNumber: r.fields.number ?? `made-${r.key}` };
};

/** The commands on the proposal, or NOT_HANDLED. */
export function planProposalInvoke(cmd: string, a: Record<string, any>): unknown {
  if (!talksPlan && !plansDrift) return NOT_HANDLED;
  const scope = a.scope;
  if (cmd === "preview_factory_go" && scope?.proposalId === ID && takesTicket) {
    // FOR-FR-DITV: a defect with one task is one row, with the key of the defect.
    return {
      makes: "defect",
      ticket: 290,
      scope,
      planRevision: "r1",
      seen: [{ id: "f", fingerprint: JSON.stringify([rows, scope.edits]) }],
      approves: ["f"],
      creates: [],
      startsNow: ["f"],
      waits: [],
      leftOut: [],
      overlaps: overlaps ? [{ items: ["f", "t3"], paths: ["specifications/ui/LIB-library.md"] }] : [],
      mergeRule: "ask",
      levelBefore: "step",
    };
  }
  if (cmd === "preview_factory_go" && scope?.proposalId === ID) {
    const own = rows.filter((r) => r.state !== "rejected" && (r.key === scope.rowKey || r.fields.parentRow === scope.rowKey));
    const tasks = own.filter((r) => r.kind === "new_draft");
    return {
      makes: "feature",
      scope,
      planRevision: "r1",
      seen: own.map((r) => ({ id: r.key, fingerprint: JSON.stringify(r.fields) })),
      approves: own.map((r) => r.key),
      creates: tasks.map((r) => ({ id: r.key, taskId: null, name: r.fields.name, featureId: scope.rowKey, after: r.fields.after.map((x: any) => x.row) })),
      startsNow: tasks.filter((r) => r.fields.after.length === 0).map((r) => r.key),
      waits: [],
      leftOut: [],
      overlaps: [],
      mergeRule: "ask",
      levelBefore: "step",
    };
  }
  if (cmd === "go_factory" && scope?.proposalId === ID) {
    const ids = a.seen.map((s: any) => s.id);
    for (const r of rows) {
      if (stops && r.key === "t2") continue;
      if (r.state === "waiting" && (ids.includes(r.key) || (takesTicket && r.kind === "new_draft") || r.kind === "create_milestone")) accept(r, scope.edits?.find((e: any) => e.rowKey === r.key)?.edits);
    }
    changed();
    const stopped = stops;
    stops = false;
    return {
      complete: !stopped,
      step: stopped ? "tasks" : null,
      error: stopped ? { code: "io", message: "GitHub did not answer.", id: "t2" } : null,
      statusError: null,
      state: { items: [] },
    };
  }
  if (cmd === "go_feature_tasks") return { tasks: a.taskIds.map((taskId: string) => ({ taskId, itemId: `i-${taskId}` })), complete: true, error: null, statusError: null };
  if (a.discussionId !== THREAD) return NOT_HANDLED;
  if (cmd === "list_map_plan_proposals") return [proposal()];
  const r = rows.find((x) => x.key === a.rowKey);
  if (!r) return NOT_HANDLED;
  if (cmd === "accept_map_plan_row" || cmd === "retry_map_plan_row") accept(r, a.edits);
  else if (cmd === "reject_map_plan_row") r.state = "rejected";
  else if (cmd === "reopen_map_plan_row") r.state = "waiting";
  else return NOT_HANDLED;
  changed();
  return proposal();
}

/** INB-FR-PJWW: the row of the ticket in **Waits for you**. */
export const ticketInbox = (): any[] =>
  !takesTicket || rows[0].state !== "waiting"
    ? []
    : [
        {
          id: `go:plan:${ID}`,
          kind: "go",
          group: "approvals",
          title: rows[0].fields.title,
          itemId: null,
          itemIds: [],
          featureIds: [],
          runId: null,
          proposalRef: { kind: "plan", id: ID, discussionId: THREAD },
          askedBy: null,
          waitingCount: 0,
          liveUntil: null,
          since: at,
          go: { scope: { kind: "package", discussionId: THREAD, proposalId: ID, rowKey: "f" }, approves: ["f"], starts: [], withoutTask: 0, makes: "defect", ticket: 290 },
          reject: { archives: 0, shelves: 0, basis: "go" },
        },
      ];

/*
 * `?goChange` has a change of the task `d-1` that waits in the discussion of the
 * Go window (BTD-FR-LZQE), and `=other` a new task there, which is no change of a
 * row (MPV-FR-DXRP). The row in **Waits for you** opens its page (DPR-FR-WVMJ).
 */
const goChange = new URLSearchParams(location.search).get("goChange");
const GO_TALK = "go-talk";
const OLD = "`website/package.json` runs `node --test scripts/` in its check. On Node 22 this fails. Either give the images the Node version of CI, or write the script so that it names the test files.";
const goRow =
  goChange === "other"
    ? row("n1", "new_draft", { name: "Update the Codex image too", body: "## Deliverable\n\nAn updated Dockerfile of the Codex image.\n", item: { id: "f1", name: "Card capture", kind: "feature" }, after: [] })
    : row("c1", "modify_draft", {
        draftId: "d-1",
        name: "NAW-new-artifact",
        item: { id: "f1", name: "Card capture", kind: "feature" },
        changes: [
          { field: "name", before: "NAW-new-artifact", after: "Update the Dockerfile of the Claude Code image" },
          { field: "body", before: OLD, after: "## Deliverable\n\nAn updated Dockerfile of the Claude Code image, with Node 26.\n\n## Acceptance checks\n\n- The check of the documentation passes in the image.\n" },
        ],
      });
const goProposal = () => structuredClone({ id: "pp-go", discussionId: GO_TALK, source: "file", commentId: "go-2", createdAt: at, rows: [goRow] });

export const goChangeInbox = (): any[] =>
  goChange === null || goRow.state !== "waiting"
    ? []
    : [{ id: "go:plan:pp-go", kind: "go", group: "approvals", title: "Make the documentation check run", itemId: null, itemIds: [], featureIds: [], runId: null, proposalRef: { kind: "plan", id: "pp-go", discussionId: GO_TALK }, askedBy: null, waitingCount: 0, liveUntil: null, since: at, reject: { archives: 0, shelves: 0, basis: "go" } }];

/** The commands of `?goChange`, or NOT_HANDLED. `thread` makes the discussion of the window. */
export function goChangeInvoke(cmd: string, a: Record<string, any>): unknown {
  if (goChange === null) return NOT_HANDLED;
  const window_ = a.target?.kind === "factory" && a.target.surface === "batch";
  const talk = () => ({
    id: GO_TALK,
    target: { kind: "factory", surface: "batch", subject: a.target?.subject ?? null },
    createdAt: at,
    resolved: false,
    comments: [
      { id: "go-1", author: { kind: "human", login: "demo" }, body: "@Gerald say clearly that the deliverable is the Dockerfile.", createdAt: at, attachments: [], quotes: [], replyTo: null },
      { id: "go-2", author: { kind: "agent", agentId: "a1", handle: "Gerald", model: "m" }, body: "The task now starts with its deliverable.", createdAt: at, attachments: [{ kind: "mapPlanProposal", proposalId: "pp-go" }], quotes: [], replyTo: null },
    ],
  });
  if (window_ && cmd === "open_factory_discussion") return talk();
  if (window_ && cmd === "list_discussions") return [talk()];
  if (a.discussionId !== GO_TALK) return NOT_HANDLED;
  if (cmd === "read_discussion") return talk();
  if (cmd === "list_map_plan_proposals") return [goProposal()];
  if (cmd === "accept_map_plan_row") accept(goRow);
  else if (cmd === "reject_map_plan_row" || cmd === "reject_map_plan_rows") goRow.state = "rejected";
  else return NOT_HANDLED;
  const bus = (window as any).__fireBusEvent;
  queueMicrotask(() => bus?.("map-plan-proposals-changed", { discussionId: GO_TALK }));
  return goProposal();
}
