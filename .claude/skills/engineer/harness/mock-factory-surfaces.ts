/*
 * Factory surfaces stand-in (FDS, MPR on a Factory discussion, HLI text), for
 * UI auditing only: the HLD editor (HLE-hld-editor.md) and the roadmap
 * proposal tab (RMP-roadmap-proposal.md).
 *
 * The HLD file `flows/payments-hld.md` holds the six features PAY-1 to PAY-6
 * of `mock-factory.ts`, under three capabilities. The roadmap discussion
 * `factory-roadmap-1` holds one planner comment with one plan proposal: two
 * new features in the milestone GA and one change of an issue. Accept,
 * reject, and reopen change the rows in memory and emit
 * `map-plan-proposals-changed`. An accepted new feature becomes a plan item of
 * the Factory state (`addFactoryFeature`), which `approve_factory_item` then
 * approves.
 *
 * Flags: `?roadmapNone` answers `open_factory_discussion` with
 * `no_project_open`, and `?seesFails` refuses `get_factory_discussion_context`
 * so the Sees line shows what the surface knows itself.
 */

import { NOT_HANDLED } from "./mock-github-polling";
import { addFactoryFeature } from "./mock-factory";

const flag = (name: string) => new URLSearchParams(location.search).has(name);

export const FACTORY_HLD_PATH = "flows/payments-hld.md";

export const FACTORY_HLD_BODY = [
  "# Payments v2 HLD",
  "",
  "The target state of card payments for the EU launch.",
  "",
  "## Capabilities",
  "",
  "### Checkout",
  "",
  "- **PAY-1 Card capture.** The hosted checkout captures the card and tokenizes it before any server sees the number.",
  "  - The token is stored per merchant.",
  "- **PAY-2 Refunds.** A merchant refunds a capture in full or in part, once per capture.",
  "",
  "### Risk",
  "",
  "- **PAY-3 Fraud rules.** Velocity rules hold a card that is used too often in a short window.",
  "",
  "### Settlement",
  "",
  "- **PAY-4 Payouts.** Settled funds reach the merchant on a daily schedule.",
  "- **PAY-5 Disputes.** The merchant answers a chargeback with evidence before the deadline of the scheme.",
  "- **PAY-6 Chargeback alerts.** The merchant gets an alert as soon as a chargeback arrives.",
  "",
].join("\n");

/** HPN-FR-UTAO: the other HLD documents of `?hldMany`, by their headings. */
export const MORE_HLD_FILES: { path: string; headings: [number, string][] }[] = [
  {
    path: "flows/ledger-hld.md",
    headings: [[1, "Ledger HLD"], [2, "Books"], [3, "Double entry"], [3, "Settlement accounts"], [3, "Reconciliation"], [2, "Ledger decisions"]],
  },
  { path: "flows/risk-and-compliance-hld.md", headings: [[2, "Signals"], [2, "Rules of the card schemes and of the acquiring banks in the EU"]] },
];

/** The body of one of `MORE_HLD_FILES`, or null. */
export function moreHldBody(path: string): string | null {
  const file = MORE_HLD_FILES.find((f) => f.path === path);
  return file ? file.headings.map(([level, title]) => `${"#".repeat(level)} ${title}\n\nThe text of this section.\n`).join("\n") : null;
}

const PLANNER = { kind: "agent", agentId: "planner", handle: "planner", model: "opus-5", title: "Planning" };
const ME = { kind: "human", login: "" };
const ROADMAP_ID = "factory-roadmap-1";
const TARGET = { kind: "factory", surface: "roadmap", subject: null };
const AT = "2026-12-20T09:30:00Z";

const BODY_ALERTS = [
  "The merchant gets an alert as soon as a chargeback arrives, so the evidence window is never missed.",
  "",
  "Value: no dispute is lost to a late answer",
  "After: f5",
  "Open HLD decision: which channel the alert uses",
  "",
  "### S1 Alert on arrival",
  "",
  "As a merchant, I want an alert when a chargeback arrives, so that I answer in time.",
  "",
  "```gherkin",
  "Scenario: A chargeback arrives",
  "  Given a capture of 40 EUR",
  "  When the scheme sends a chargeback",
  '  Then the merchant gets the alert "Chargeback received"',
  "",
  "Scenario: The alert names the deadline",
  "  Given a chargeback with a deadline in 7 days",
  "  When the alert is sent",
  "  Then the alert names the deadline",
  "```",
  "",
  "### S2 Quiet hours",
  "",
  "```gherkin",
  "Scenario: An alert in quiet hours waits",
  "  Given the merchant set quiet hours from 22:00 to 07:00",
  "  When a chargeback arrives at 23:00",
  "  Then the alert is sent at 07:00",
  "```",
  "",
  "## Qualities",
  "",
  "- An alert leaves within one minute of the chargeback.",
  "",
  "## Out of scope",
  "",
  "- Answering the chargeback.",
  "",
  "## Open questions",
  "",
  "- Which channel does the alert use?",
].join("\n");

const BODY_REPORT = [
  "A daily report of the payouts of the merchant, with each settled capture.",
  "",
  "Value: the merchant reconciles a payout without support",
  "",
  "### S1 Daily report",
  "",
  "```gherkin",
  "Scenario: The report lists the captures of a payout",
  "  Given a payout of 3 captures",
  "  When the merchant opens the report",
  "  Then the report lists the 3 captures",
  "```",
].join("\n");

const row = (key: string, kind: string, fields: any) => ({
  key,
  kind,
  fields,
  state: "waiting",
  blockedBy: null,
  error: null,
  result: null,
});

const proposals: any[] = [
  {
    id: "pp-roadmap-1",
    discussionId: ROADMAP_ID,
    owner: { target: TARGET },
    source: "file",
    commentId: `${ROADMAP_ID}-c1`,
    createdAt: AT,
    rows: [
      row("F-31", "create_issue", {
        title: "Chargeback alerts",
        type: "Feature",
        milestone: { number: "m2", title: "GA" },
        labels: [],
        body: BODY_ALERTS,
        hld: ["PAY-6"],
      }),
      row("F-32", "create_issue", {
        title: "Payout report",
        type: "Feature",
        milestone: { number: "m2", title: "GA" },
        labels: [],
        body: BODY_REPORT,
        hld: ["PAY-4"],
      }),
    ],
  },
];

const thread: any = {
  id: ROADMAP_ID,
  target: TARGET,
  fragmentTarget: null,
  comments: [
    {
      id: `${ROADMAP_ID}-c1`,
      author: PLANNER,
      body: "PAY-6 has no plan item. I propose two features for GA: chargeback alerts for PAY-6, and a payout report for PAY-4.",
      quotes: [],
      attachments: [{ kind: "mapPlanProposal", proposalId: "pp-roadmap-1" }],
      createdAt: AT,
    },
  ],
  resolved: false,
  createdAt: AT,
  updatedAt: AT,
};

const isFactory = (target: any) => target?.kind === "factory";

function fireChanged() {
  queueMicrotask(() => (window as any).__fireBusEvent?.("map-plan-proposals-changed", { discussionId: ROADMAP_ID }));
}

/** MPR-FR-QUYY / MPR-FR-MVRX: one decision on a row of the roadmap proposal. */
function decide(cmd: string, a: Record<string, any>): unknown {
  const p = proposals.find((x) => x.id === a.proposalId);
  const r = p?.rows.find((x: any) => x.key === a.rowKey);
  if (!p || !r) return Promise.reject({ code: "row_not_found", message: "The row is gone." });
  if (cmd === "reopen_map_plan_row") {
    if (r.state !== "rejected") return Promise.reject({ code: "row_not_rejected", message: "Only a rejected row can be reopened." });
    r.state = "waiting";
  } else if (r.state !== "waiting") {
    return Promise.reject({ code: "row_decided", message: "The row is decided." });
  } else if (cmd === "reject_map_plan_row") {
    r.state = "rejected";
  } else {
    const edits = a.edits ?? {};
    if (edits.milestone) r.fields.milestone = edits.milestone;
    if (typeof edits.body === "string") r.fields.body = edits.body;
    r.state = "accepted";
    const itemId = `f-${r.key.toLowerCase()}`;
    r.result = { issueNumber: itemId };
    addFactoryFeature(itemId, r.fields.hld ?? []);
  }
  fireChanged();
  return structuredClone(p);
}

/** FDS-FR-NGPJ: the Sees list of a selection. */
function sees(a: Record<string, any>) {
  const selection = a.selection ?? {};
  const entries: any[] = [{ kind: "plan", label: "roadmap proposal GA", ref: null }];
  if (selection.itemId) entries.push({ kind: "item", label: `${selection.itemId} selected`, ref: selection.itemId });
  if (selection.featureId) entries.push({ kind: "hld", label: `HLD ${selection.featureId}`, ref: selection.featureId });
  if (selection.scenario) entries.push({ kind: "feature", label: `scenario ${selection.scenario}`, ref: null });
  entries.push({ kind: "coverage", label: "HLD coverage 5/6", ref: null });
  entries.push({ kind: "isolation", label: "no source code", ref: null });
  return { slot: "planning", agent: { id: "planner", nickname: "planner" }, entries };
}

/** Handle one command of the Factory surfaces, or answer NOT_HANDLED. */
export function factorySurfacesInvoke(cmd: string, a: Record<string, any>): unknown {
  switch (cmd) {
    case "open_factory_discussion":
      if (flag("roadmapNone")) return Promise.reject({ code: "no_project_open", message: "No project is open." });
      return structuredClone(thread);
    case "get_factory_discussion_context":
      if (flag("seesFails")) return Promise.reject({ code: "invalid_factory_target", message: "The target is not valid." });
      return sees(a);
    case "list_discussions":
      return isFactory(a.target) ? (a.target.surface === "roadmap" ? [structuredClone(thread)] : []) : NOT_HANDLED;
    case "read_discussion":
      return a.discussionId === ROADMAP_ID ? structuredClone(thread) : NOT_HANDLED;
    case "open_discussion":
      // FDS-FR-CNWP: a new thread of a Factory surface; the harness keeps the one roadmap thread.
      return isFactory(a.target) ? structuredClone(thread) : NOT_HANDLED;
    case "add_comment": {
      if (a.discussionId !== ROADMAP_ID) return NOT_HANDLED;
      const at = new Date().toISOString();
      thread.comments = [
        ...thread.comments,
        { id: `${ROADMAP_ID}-c${thread.comments.length + 1}`, author: ME, body: String(a.body ?? ""), quotes: a.quotes ?? [], attachments: a.attachments ?? [], createdAt: at },
      ];
      thread.updatedAt = at;
      return structuredClone(thread);
    }
    case "list_map_plan_proposals":
      return a.discussionId === ROADMAP_ID ? structuredClone(proposals) : NOT_HANDLED;
    case "accept_map_plan_row":
    case "reject_map_plan_row":
    case "reopen_map_plan_row":
      return a.discussionId === ROADMAP_ID ? decide(cmd, a) : NOT_HANDLED;
    default:
      return NOT_HANDLED;
  }
}
