/*
 * The Factory decision surfaces stand-in, for UI auditing only: the Factory
 * Floor and the docked discussion of each Factory surface (FFL), the merge
 * decision tab (MGD), and the Reconcile tab (RCT, RCN).
 *
 * - The Floor thread holds an agent comment `c-1` that carries the queue
 *   proposal `qp-1` of `mock-factory.ts` and reports a pause of new runs.
 * - The task `t1` waits for its merge on `factory/t1` against `main`; its run
 *   `run-t1` has a saved proof (`mock-factory-runs.ts`).
 * - Reconcile holds three findings: an HLD hunk on PAY-1 (proposal `pp-hld-1`
 *   against `flows/payments-hld.md`), an off-HLD defect, a stale feature, and
 *   one in sync.
 *
 * Flags: `?factoryMergeConflict` answers the merge with a conflict,
 * `?factoryMergePartial` refuses it after the first of two writes, and
 * `?factoryMergeSubmodule` refuses the first merge with the guard of the
 * submodule `vendor/ui-kit` (FOR-FR-UXLQ), then merges two writes.
 * `?factoryStart` adds two start proposals to the Floor thread (FFL-FR-MFIK):
 * one with ready, waiting and unknown items, and one with no ready item.
 * `?factoryEvent` adds two event comments and a reply to the Floor thread
 * (FFL-FR-LJHT): one with a short fact and one with a long fact.
 * `?changeSetProposal` seeds the change request discussion of `f1` with a plan
 * proposal that reworks its change requests (`mock-change-set.ts`).
 */

import { changeSetComment, changeSetInvoke } from "./mock-change-set";
import { NOT_HANDLED } from "./mock-github-polling";
import { FACTORY_HLD_BODY, FACTORY_HLD_PATH } from "./mock-factory-surfaces";

const flag = (name: string) => new URLSearchParams(location.search).has(name);
const AT = "2026-12-20T09:30:00Z";
const FOREMAN = { kind: "agent", agentId: "planner", handle: "planner", model: "opus-5", title: "Factory" };
const ME = { kind: "human", login: "" };

function fire(name: string, payload: unknown = {}) {
  queueMicrotask(() => (window as any).__fireBusEvent?.(name, payload));
}

let submoduleRefused = false;

const keyOf = (target: any) => `${target?.surface ?? ""}:${target?.subject ?? ""}`;
const isDecideTarget = (target: any) =>
  target?.kind === "factory" && target.surface !== "roadmap" && target.surface !== "feature";

const threads = new Map<string, any>();
let nextThread = 1;

function thread(target: any, comments: any[] = []) {
  const id = `factory-${target.surface}-${nextThread++}`;
  const t = { id, target, fragmentTarget: null, comments, resolved: false, createdAt: AT, updatedAt: AT };
  threads.set(keyOf(target), t);
  return t;
}

/** FFL-FR-MFIK: an agent comment that carries a start proposal. */
function startComment(id: string, body: string, itemIds: string[]) {
  return { id, author: FOREMAN, body, quotes: [], attachments: [{ kind: "runStartProposal", itemIds }], createdAt: AT };
}

/** FFL-FR-LJHT: the comment that starts an event turn, in the words of `wake.rs`. */
function eventComment(id: string, fact: string) {
  const lead = "An event of the Factory started this turn. The author did not write, and does not wait for an answer.";
  return { id, author: { ...FOREMAN, agentId: "synthesis", handle: "synthesis" }, body: `${lead}\n\n- ${fact}`, quotes: [], attachments: [], createdAt: AT };
}

thread({ kind: "factory", surface: "floor", subject: null }, [
  { id: "c-0", author: ME, body: "Can T3 start before T2 merges?", quotes: [], attachments: [], createdAt: AT },
  {
    id: "c-1",
    author: FOREMAN,
    body: "No. T2 and T3 both change the card form, so T3 should wait on T2. I propose that edge. I paused new runs while you decide.",
    quotes: [],
    attachments: [],
    createdAt: AT,
    toolCalls: [{ tool: "pause_factory_runs", keyInput: null, state: "done" }],
  },
  ...(flag("factoryStart")
    ? [
        startComment("c-2", "The payout change request can start now.", ["t8", "t2", "gone-item-with-a-long-identifier-that-is-not-in-the-plan"]),
        startComment("c-3", "This one is next.", ["t2"]),
      ]
    : []),
  ...(flag("factoryEvent")
    ? [
        eventComment("c-4", "The run of T7 failed."),
        eventComment("c-5", "The turn of run-t7 has had no output for 24 minutes, and its last tool call `cargo nextest run --profile ci graduation::tests::e2e` did not end."),
        { id: "c-6", author: FOREMAN, body: "I restarted the turn of T7.", quotes: [], attachments: [], createdAt: AT },
      ]
    : []),
]);
thread({ kind: "factory", surface: "reconcile", subject: null }, [
  {
    id: "rc-1",
    author: { ...FOREMAN, title: "Reconcile" },
    body: "I compared the merge of T1 with the HLD. PAY-1 should say where the token is kept.",
    quotes: [],
    attachments: [],
    createdAt: AT,
  },
]);
if (flag("changeSetProposal")) {
  const t = thread({ kind: "factory", surface: "change_request", subject: "f1" });
  t.comments.push(changeSetComment(t.id, FOREMAN));
}

const byId = (id: string) => [...threads.values()].find((t) => t.id === id);

/**
 * AGC-FR-NNBD: the backend starts the slot agent for a factory comment that
 * names no agent. The stand-in answers once, a moment later, as that agent.
 */
function slotReply(t: any, body: string) {
  if (/(^|\s)@\w/.test(body)) return;
  setTimeout(() => {
    const at = new Date().toISOString();
    t.comments = [...t.comments, { id: `${t.id}-c${t.comments.length + 1}`, author: FOREMAN, body: "I read the plan for this. Nothing else changes.", quotes: [], attachments: [], createdAt: at }];
    t.updatedAt = at;
    fire("discussion-changed", structuredClone(t));
  }, 1200);
}

let findings: any[] = [
  {
    id: "rf-hunk",
    kind: "hld_hunk",
    featureId: "PAY-1",
    itemIds: ["t1"],
    evidence: { commits: ["9f2c1ab77e"], runId: "run-t1", hasProof: true, answers: [{ question: "Where is the token kept?", answer: "Per merchant.", pass: 1 }] },
    proposalRef: { proposalId: "pp-hld-1", path: FACTORY_HLD_PATH },
    mergedAt: AT,
  },
  { id: "rf-off", kind: "off_hld", featureId: null, itemIds: ["x1"], evidence: { commits: ["1b3d5f7a90"], runId: "run-x1", hasProof: false, answers: [] }, proposalRef: null, mergedAt: AT },
  { id: "rf-stale", kind: "changed_since_planned", featureId: "PAY-5", itemIds: ["f5"], evidence: { commits: [], runId: null, hasProof: false, answers: [] }, proposalRef: null, mergedAt: AT },
];

const HUNK = {
  id: "hk-1",
  kind: "replace",
  revision: 1,
  note: null,
  before: "  - The token is stored per merchant.",
  after: "  - The token is stored per merchant, in the vault of the payment provider.",
  anchor: { lead: "", trail: "", hint_start: 0, hint_end: 0 },
};
const proposal: any = {
  id: "pp-hld-1",
  artifactId: FACTORY_HLD_PATH,
  path: FACTORY_HLD_PATH,
  agent: FOREMAN,
  rationale: "The run answered that the token lives in the vault of the provider, and the HLD does not say where it is kept.",
  threadId: "factory-reconcile-2",
  commentId: "rc-1",
  state: "pending",
  legacy: false,
  hunkCount: 1,
  counts: { pending: 1, discussing: 0, accepted: 0, rejected: 0, withdrawn: 0 },
  ledger: [{ id: "hk-1", kind: "replace", state: "pending", edited: false, revision: 1 }],
  candidateEdited: false,
  commentOwed: false,
  createdAt: AT,
};

function decideHunk(state: "accepted" | "rejected" | "discussing" | "pending") {
  proposal.ledger[0].state = state;
  const open = state === "pending" || state === "discussing";
  proposal.state = open ? "pending" : state;
  proposal.counts = { pending: state === "pending" ? 1 : 0, discussing: state === "discussing" ? 1 : 0, accepted: state === "accepted" ? 1 : 0, rejected: state === "rejected" ? 1 : 0, withdrawn: 0 };
  if (!open) {
    findings = findings.filter((f) => f.id !== "rf-hunk");
    fire("reconcile-findings-changed", { open: findings.length, running: false });
  }
  fire("prompt-change-proposals-changed", { artifactId: FACTORY_HLD_PATH, proposal: structuredClone(proposal), cause: state });
  return { proposal: structuredClone(proposal), resolved: !open, commentId: open ? undefined : "rc-2", originKind: "artifact_discussion" };
}

/** FDS-FR-NGPJ: the Sees list of each surface of this module. */
function sees(a: Record<string, any>) {
  const surface = a.target?.surface;
  const s = a.selection ?? {};
  const entries: any[] =
    surface === "merge"
      ? [{ kind: "verdicts", label: "1 verdict", ref: null }, { kind: "hld", label: "HLD PAY-1", ref: "PAY-1" }]
      : surface === "reconcile"
        ? [{ kind: "finding", label: s.findingId ? `finding ${s.findingId}` : "findings", ref: null }, { kind: "hld", label: s.featureId ? `HLD ${s.featureId}` : "HLD", ref: s.featureId ?? null }]
        : [{ kind: "plan", label: "plan GA", ref: null }, { kind: "inbox", label: "inbox 8", ref: null }, { kind: "runs", label: "3 runs", ref: null }, { kind: "spend", label: "spend GA", ref: null }];
  if (s.runId) entries.push({ kind: "run", label: `run ${s.runId}`, ref: s.runId });
  if (s.itemId) entries.push({ kind: "item", label: s.itemId, ref: s.itemId });
  entries.push({ kind: "isolation", label: "no source code", ref: null });
  const slot = surface === "reconcile" ? "reconcile" : surface === "change_request" ? "planning" : "floor";
  return { slot, agent: { id: "planner", nickname: "planner" }, entries };
}

/** Handle one command of the decision surfaces, or answer NOT_HANDLED. */
export function factoryDecideInvoke(cmd: string, a: Record<string, any>): unknown {
  switch (cmd) {
    case "open_factory_discussion":
      if (!isDecideTarget(a.target)) return NOT_HANDLED;
      return structuredClone(threads.get(keyOf(a.target)) ?? thread(a.target));
    case "get_factory_discussion_context":
      return isDecideTarget(a.target) ? sees(a) : NOT_HANDLED;
    case "list_discussions": {
      if (!isDecideTarget(a.target)) return NOT_HANDLED;
      const t = threads.get(keyOf(a.target));
      return t ? [structuredClone(t)] : [];
    }
    case "read_discussion": {
      const t = byId(String(a.discussionId ?? ""));
      return t ? structuredClone(t) : NOT_HANDLED;
    }
    case "open_discussion": {
      if (!isDecideTarget(a.target)) return NOT_HANDLED;
      const t = thread(a.target, [{ id: `c-${Date.now()}`, author: ME, body: String(a.body ?? ""), quotes: [], attachments: a.attachments ?? [], createdAt: new Date().toISOString() }]);
      slotReply(t, String(a.body ?? ""));
      return structuredClone(t);
    }
    case "add_comment": {
      const t = byId(String(a.discussionId ?? ""));
      if (!t) return NOT_HANDLED;
      const at = new Date().toISOString();
      t.comments = [...t.comments, { id: `${t.id}-c${t.comments.length + 1}`, author: ME, body: String(a.body ?? ""), quotes: a.quotes ?? [], attachments: a.attachments ?? [], createdAt: at }];
      t.updatedAt = at;
      if (t.target?.kind === "factory") slotReply(t, String(a.body ?? ""));
      return structuredClone(t);
    }
    case "list_reconcile_findings":
      return { findings: structuredClone(findings), inSync: 1 };
    case "dismiss_reconcile_finding": {
      const f = findings.find((x) => x.id === a.id);
      if (!f) return Promise.reject({ code: "finding_not_found", message: "The finding is gone." });
      if (f.kind === "hld_hunk") return Promise.reject({ code: "not_dismissable", message: "Decide the hunk instead." });
      findings = findings.filter((x) => x.id !== a.id);
      fire("reconcile-findings-changed", { open: findings.length, running: false });
      return structuredClone(findings);
    }
    case "start_reconcile":
      fire("reconcile-findings-changed", { open: findings.length, running: true });
      setTimeout(() => fire("reconcile-findings-changed", { open: findings.length, running: false }), 4000);
      return { started: true };
    case "publish_proof":
      return { url: `https://demo.github.io/proofs/${String(a.runId)}.html` };
    case "merge_factory_task":
      if (flag("factoryMergeConflict")) {
        return { result: "conflicted", mergeRunId: "run-merge-1", writes: [{ repository: "", branch: "main", files: 2, state: "failed", reason: "The merge conflicts." }] };
      }
      if (flag("factoryMergePartial")) {
        return Promise.reject({
          code: "merge_failed",
          message: "The second write failed.",
          writes: [
            { repository: "vendor/ui-kit", branch: "main", files: 3, state: "merged", reason: null },
            { repository: "", branch: "main", files: 1, state: "failed", reason: "GitHub refused the push." },
          ],
        });
      }
      if (flag("factoryMergeSubmodule")) {
        const writes = (state: string) => [
          { repository: "vendor/ui-kit", branch: "main", files: 3, state, reason: null },
          { repository: "", branch: "main", files: 2, state, reason: null },
        ];
        if (!submoduleRefused) {
          submoduleRefused = true;
          return Promise.reject({
            code: "main_branch_write_unconfirmed",
            message: "The write to main of vendor/ui-kit is not confirmed.",
            guard: { branch: "main", isDefault: true, protection: "unprotected", isMain: true, confirmed: false, repository: "vendor/ui-kit" },
            writes: writes("pending"),
          });
        }
        return { result: "merged", commit: "5e6f7a8b9c", writes: writes("merged") };
      }
      return { result: "merged", commit: "5e6f7a8b9c", writes: [{ repository: "", branch: "main", files: 2, state: "merged", reason: null }] };
    case "list_branch_compare_files":
      if (a.name !== "factory/t1") return NOT_HANDLED;
      return { branch: "factory/t1", kind: "local", base: "main", sameAsBase: false, files: [{ path: "src/checkout/token.ts", status: "modified", isBinary: false }] };
    case "list_prompt_change_proposals":
      return a.artifactId === FACTORY_HLD_PATH ? [structuredClone(proposal)] : NOT_HANDLED;
    case "load_prompt_change_proposal_hunks":
      if (a.proposalId !== "pp-hld-1") return NOT_HANDLED;
      {
        const at = FACTORY_HLD_BODY.indexOf(HUNK.before);
        const resolution = at === -1 ? { kind: "lost" } : { kind: "resolved", start: at, end: at + HUNK.before.length };
        return { hunks: [{ ...HUNK }], resolutions: [resolution], checksum: "hld-k", legacy: false };
      }
    case "accept_prompt_change_hunk":
      return a.proposalId === "pp-hld-1" ? decideHunk("accepted") : NOT_HANDLED;
    case "reject_prompt_change_hunk":
      return a.proposalId === "pp-hld-1" ? decideHunk("rejected") : NOT_HANDLED;
    case "set_prompt_change_hunk_discussing":
      return a.proposalId === "pp-hld-1" ? decideHunk(a.discussing ? "discussing" : "pending").proposal : NOT_HANDLED;
    default:
      return changeSetInvoke(cmd, a);
  }
}
