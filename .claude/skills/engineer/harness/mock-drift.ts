/*
 * A drift check of the Dashboard conversation (DRF, DRV, DCC), for UI auditing only.
 *
 * - `?drift` ends the conversation with a check of 10 differences: 5 old texts,
 *   3 things that are not built, and 2 questions.
 * - `?drift=large` has 100 differences and 37 parts that are left.
 * - `?drift=running` works on its parts, and finds one more difference each 4 seconds.
 *   `window.__driftNext()` gives the next one at once, and `window.__driftEnd()` ends it.
 * - `?drift=part` has a part that was not checked.
 * - `?drift=refuse` refuses the first answers: edits that wait, a text that is gone,
 *   and a difference that changed.
 * - `?drift=guard` refuses the first HLD edits for a main branch of another repository.
 * - `?drift=none` found nothing, and `=noplan` gives no proposal for the work.
 */
import { NOT_HANDLED } from "./mock-github-polling";

type Item = Record<string, any>;
const mode = new URLSearchParams(location.search).get("drift");
export const talksDrift = mode !== null;
export const DRIFT_RUN = "g-drift";
const MIN = 60_000;
const ago = (min: number) => new Date(Date.now() - min * MIN).toISOString();
const HLD = "flows/payments-hld.md";
const REQUEST = mode === "large" ? "Check everything against the HLD." : "Compare how work is merged, trust, and agents with the HLD. Leave voice out.";

const said = (level: string, path: string | null, line: number | null, ref: string | null, quote: string | null) => ({ level, path, line, ref, quote });
const edit = (old: string, next: string, heading: string | null = null) => ({ path: HLD, heading, old, new: next });
const answer = (label: string, consequence: string, edits: Item[] = [], work: string | null = null) => ({ label, consequence, edits, work });

let made = 0;
function difference(kind: string, statement: string, over: Item = {}): Item {
  made += 1;
  return {
    id: `dc1-${made}`,
    kind,
    question: `Which one is right: ${statement}`,
    statement,
    featureIds: ["PAY-1"],
    sides: [
      said("hld", HLD, 12, "PAY-1", "The author merges finished work on this computer."),
      said("specification", "specifications/CAP-card-capture.md", 21, "CAP-FR-04", "A finished run opens a pull request to its target branch."),
      said("code", "src/runs/finish.rs", 88, null, "open_pull_request(&run, &target)?;"),
    ],
    decision: kind === "old_text" ? { name: "Pull request at the end of a run", commit: "a1b2c3d", at: ago(9000) } : null,
    answers: {
      design: answer("Build it", "This makes one task.", [], statement),
      built: answer("Drop it", "The sentence leaves the HLD.", [edit(statement, "")]),
    },
    recommended: null,
    state: "open",
    answer: null,
    reason: null,
    decidedAt: null,
    basis: `b${made}`,
    ...over,
  };
}

const old = (statement: string, task: string, edits: Item[], work: string | null = null) =>
  difference("old_text", statement, {
    decision: { name: task, commit: "a1b2c3d", at: ago(9000) },
    answers: { design: answer("Keep the HLD", "The code goes back.", [], "Go back"), built: answer("Update the HLD", "The text follows your decision.", edits, work) },
    recommended: { answer: "built", reason: "You decided it later." },
  });
const promise = (statement: string, reason: string, best = "design") => difference("missing_work", statement, { recommended: { answer: best, reason } });

const ten = () => [
  old("Work reaches the target branch by pull request.", "Pull request at the end of a run", [
    edit("After a ready review, the author selects a merge commit or uncommitted changes in the base worktree.", "After a ready review, the pull request of the stream takes the work to the target branch."),
  ]),
  old("A stream is removed after its pull request merges.", "Pull request at the end of a run", [edit("The author removes a stream by hand.", "A stream is removed after its pull request merges.")]),
  old("A finished change is archived before the push.", "Archive in the pull request", [edit("The change is archived after the merge.", "The change is archived before the push, so the archive is a part of the pull request.")]),
  old("Runs can work on other computers.", "Runs on executors", [edit("", "A run can work on an **executor**: another computer that the author connects.", "Runs")]),
  old("The delivery line stands inside the Dashboard.", "Dashboard with Gerald", [edit("- **PAY-9** The delivery line has a tab of its own.", "- **PAY-9** The delivery line stands on top of the Dashboard.")]),
  promise("The window has a content security policy.", "Agents show web content in this window. A policy keeps a bad page away from your files."),
  promise("Each discussion agent can use your MCP tools.", "Factory discussions have none, and you asked for them twice."),
  promise("The specification map works without OpenSpec.", "It shows an example now. No plan item and no talk asked for it.", "built"),
  difference("your_call", "The HLD says that only you start runs. After a failed archive, Synthesis starts one on its own.", {
    question: "May Synthesis start a repair run without you?",
    answers: {
      design: answer("No, only I start runs", "A failed archive waits until you see it. This makes one task, which removes the automatic start.", [], "Remove the automatic start"),
      built: answer("Yes, for a repair", "A failed archive repairs itself while you are away. It uses tokens, and you still review the result. The HLD gets this exception.", [edit("Only the author starts a run.", "Only the author starts a run. A failed archive is the exception.")]),
    },
    recommended: { answer: "built", reason: "The run changes only its own stream, and nothing merges without you." },
    sides: [
      said("hld", HLD, 41, "PAY-3", "Only the author starts the run."),
      said("specification", "specifications/CAP-card-capture.md", 57, "CAP-FR-11", "For a repair cause, the notice also starts a repair run."),
      said("code", "src/openspec/archive.rs", 204, null, "if cause.is_repair() {\n    start_repair_run(&stream)?;\n}"),
    ],
  }),
  difference("your_call", "The HLD says that a refund needs a reason. The API takes one without it.", {
    question: "Does each refund need a reason?",
    answers: {
      design: answer("Yes, always", "The API refuses a refund with no reason. This makes one task.", [], "Refuse a refund with no reason"),
      built: answer("No, it can stay empty", "The HLD says that the reason is optional.", [edit("Each refund has a reason.", "A refund can have a reason.")]),
    },
    sides: [
      said("hld", HLD, 66, "PAY-5", "Each refund has a reason."),
      said("specification", null, null, null, null),
      said("code", "src/refunds/api.rs", 31, null, "pub reason: Option<String>,"),
    ],
  }),
];

const TOPICS = ["A payout", "A refund", "A dispute", "The ledger", "A merchant", "A card token", "The fraud check", "A receipt", "An invoice", "A chargeback"];
const RULES = ["is final when the bank confirms it", "waits 3 days after a failed check", "is paid from the next balance", "has one calendar for each currency", "closes a day at midnight UTC", "takes the fee back"];
const hundred = () =>
  Array.from({ length: 100 }, (_, i) => {
    const text = `${TOPICS[i % 10]} ${RULES[i % 6]}, as part ${i + 1} of the rules says.`;
    if (i < 63) {
      const edits = Array.from({ length: i === 0 ? 12 : (i % 4) + 1 }, (_, n) => edit(`${TOPICS[i % 10]} is final when it is sent, rule ${n + 1}.`, `${TOPICS[i % 10]} ${RULES[i % 6]}, rule ${n + 1}.`));
      return old(text, ["Bank confirmations", "Payout holds", "Negative balances", "Ledger days"][i % 4], edits, i % 9 === 4 ? "Adapt the report" : null);
    }
    return i < 85 ? promise(text, "Two open requests of shops ask for it.", i % 3 === 0 ? "built" : "design") : difference("your_call", text, { question: `Must ${TOPICS[i % 10].toLowerCase()} follow rule ${i + 1}?`, answers: { design: answer("Yes", "This makes one task.", [], text), built: answer("No", "The HLD follows the code.", [edit("Rule.", "No rule.")]) } });
  });

const part = (title: string, state = "checked", over: Item = {}) => ({ title, featureIds: [], specifications: [], codePaths: [], state, cause: null, dropped: 0, notChecked: [], ...over });
const NAMES = ["Merges", "Trust", "Agents", "OpenSpec archives", "Runs"];
const partsOf = (): Item[] => {
  if (mode === "large") return Array.from({ length: 41 }, (_, i) => part(`Capability ${i + 1}`, i < 4 ? "checked" : "waiting"));
  if (mode === "running") return NAMES.map((name, i) => part(name, i === 0 ? "checked" : "waiting"));
  if (mode === "part")
    return NAMES.map((name) =>
      name === "OpenSpec archives" ? part(name, "not_checked", { cause: "execution_timeout" }) : name === "Trust" ? part(name, "checked", { notChecked: [{ what: "the key of the sandbox", why: "Its file is not in the repository." }] }) : part(name),
    );
  return NAMES.map((name) => part(name));
};

interface Check { id: string; continues: string | null; state: string; end: string | null; parts: Item[]; differences: Item[]; endedAt: string | null }
const all = mode === "large" ? hundred() : mode === "none" ? [] : ten();
let coming: Item[] = mode === "running" ? all.splice(1) : [];
const checks: Check[] = [{ id: "dc1", continues: null, state: mode === "running" ? "running" : "ended", end: mode === "running" ? null : mode === "large" ? "page_full" : "all_checked", parts: partsOf(), differences: all, endedAt: mode === "running" ? null : ago(18) }];

const fire = (name: string, payload: unknown = {}) => queueMicrotask(() => (window as any).__fireBusEvent?.(name, payload));
const openOf = (c: Check, kind: string) => c.differences.filter((d) => d.kind === kind && d.state === "open").length;
const count = (c: Check, state: string) => c.differences.filter((d) => d.state === state).length;
const runs = (c: Check) => c.state === "running" || c.state === "waiting";
function changed(c: Check) {
  fire("drift-changed", { checkId: c.id, running: runs(c), open: count(c, "open") });
  fire("factory-inbox-changed");
}

const summary = (c: Check) => ({
  id: c.id,
  request: REQUEST,
  cause: c.continues ? "author" : "agent",
  continues: c.continues,
  runId: c.id === "dc1" ? DRIFT_RUN : `g-${c.id}`,
  state: c.state,
  end: c.end,
  parts: { total: c.parts.length, checked: c.parts.filter((p) => p.state === "checked").length, left: c.parts.filter((p) => p.state !== "checked").length },
  open: { oldText: openOf(c, "old_text"), missingWork: openOf(c, "missing_work"), yourCall: openOf(c, "your_call") },
  toPlan: count(c, "to_plan"),
  startedAt: ago(39),
  endedAt: c.endedAt,
});
const view = (c: Check) => structuredClone({ summary: summary(c), commit: "a1b2c3d4", parts: c.parts, differences: c.differences });

const [first] = checks;
function found() {
  const next = coming.shift();
  if (!next) return end();
  first.differences.push(next);
  const at = first.parts.findIndex((p) => p.state === "waiting");
  if (at >= 0 && first.differences.length % 2 === 0) first.parts[at].state = "checked";
  changed(first);
}
function end() {
  if (!runs(first)) return;
  first.state = "ended";
  first.end = "all_checked";
  first.endedAt = new Date().toISOString();
  for (const p of first.parts) if (p.state === "waiting") p.state = "checked";
  coming = [];
  changed(first);
}
(window as any).__driftNext = found;
(window as any).__driftEnd = end;
if (mode === "running" && !new URLSearchParams(location.search).has("driftStill")) {
  const timer = setInterval(() => (runs(first) ? found() : clearInterval(timer)), 4000);
}

export function driftInbox(): Item[] {
  if (!talksDrift) return [];
  return checks
    .filter((c) => count(c, "open") + count(c, "to_plan") > 0)
    .map((c) => ({
      id: `drift:${c.id}`, kind: "drift", group: "approvals", title: REQUEST, itemId: null, itemIds: [], featureIds: [], runId: null, proposalRef: { kind: "drift", id: c.id }, from: null, askedBy: null, waitingCount: 0, liveUntil: null, since: ago(18),
      drift: { ...summary(c).open, toPlan: count(c, "to_plan") },
    }));
}

/** The last two comments of the conversation. */
export function driftComments(say: (author: unknown, body: string, at: string, over?: any) => any, me: unknown, agent: unknown): any[] {
  if (!talksDrift) return [];
  const answers: Record<string, string> = {
    large: "I start with the parts that can do the most harm. A check gives at most 100 differences, and I remember where it stops.",
    none: "Yes, the HLD is still true about merges. I compared 5 parts with their specifications and their code.",
  };
  return [
    say(me, mode === "large" ? "Check everything against the HLD." : "Is the HLD still true about how work is merged? And look at trust and agents too. Leave voice out.", ago(40)),
    say(agent, `<spoken>I look.</spoken>\n\n${answers[mode ?? ""] ?? "I compare the HLD, the specifications, and the code for that. The differences come here, sorted by what they need from you."}`, ago(39), {
      id: "drift-1",
      attachments: [{ kind: "driftCheck", checkId: "dc1", request: REQUEST.slice(0, 200) }],
    }),
  ];
}

let tellPlan: () => void = () => undefined;
/** `mock-conversation.ts` posts the proposal of the agent. */
export const onDriftPlan = (tell: () => void) => void (tellPlan = tell);

const waits = new Set(mode === "refuse" ? ["proposal_pending", "text_changed", "difference_changed"] : []);
let isConfirmed = false;
function refusal(c: Check, d: Item, basis: string, writes: boolean): Item | null {
  const refuse = (code: string, message: string) => ({ code, message });
  if (mode === "guard" && !isConfirmed && writes)
    return { ...refuse("main_branch_write_unconfirmed", "The branch main needs a confirmation."), guard: { branch: "main", isDefault: true, protection: "unprotected", isMain: true, confirmed: false, repository: "design" } };
  if (d.basis !== basis) return refuse("difference_changed", "The difference changed.");
  if (waits.has("proposal_pending") && d === c.differences[0]) return waits.delete("proposal_pending"), refuse("proposal_pending", "A proposal waits.");
  if (waits.has("text_changed") && d === c.differences[1]) return waits.delete("text_changed"), refuse("text_changed", "The text is gone.");
  if (waits.has("difference_changed") && d.kind === "your_call") {
    waits.delete("difference_changed");
    d.statement = "The HLD says that only you start runs. After a failed archive or a failed push, Synthesis starts one on its own.";
    d.basis += "x";
    return refuse("difference_changed", "The difference changed.");
  }
  return null;
}

/** The commands of `DRF-drift-checks.md`, or NOT_HANDLED. */
export function driftInvoke(cmd: string, a: Record<string, any>): unknown {
  if (cmd === "list_drift_checks" && !talksDrift) return { checks: [], specifications: [] };
  if (!talksDrift) return NOT_HANDLED;
  if (cmd === "list_drift_checks") return { checks: [...checks].reverse().map(summary), specifications: [] };
  const held = checks.find((c) => c.id === (a.checkId ?? a.continues));
  const unknown = () => Promise.reject({ code: "unknown_check", message: "The project has no such drift check." });
  switch (cmd) {
    case "confirm_main_branch_write":
      isConfirmed = true;
      return NOT_HANDLED;
    case "read_drift_check":
      return held ? view(held) : unknown();
    case "start_drift_check": {
      if (!held) return unknown();
      const next: Check = { id: `dc${checks.length + 1}`, continues: held.id, state: "running", end: null, parts: held.parts.filter((p) => p.state !== "checked").map((p) => ({ ...p, state: "waiting" })), differences: [], endedAt: null };
      checks.push(next);
      changed(next);
      return summary(next);
    }
    case "decide_drift": {
      if (!held) return unknown();
      const out = a.answers.map(({ id, answer: key, basis, reason }: Item) => {
        const d = held.differences.find((x) => x.id === id)!;
        const error = refusal(held, d, basis, (d.answers[key]?.edits.length ?? 0) > 0);
        if (error) return { id, result: "refused", error };
        if (key !== "later") Object.assign(d, { state: key === "keep" ? "kept" : d.answers[key].work ? "to_plan" : "decided", answer: key, reason: reason ?? null, decidedAt: new Date().toISOString() });
        return { id, result: "applied", error: null };
      });
      changed(held);
      return out;
    }
    case "question_drift":
      held!.differences.find((d) => d.id === a.id)!.kind = "your_call";
      changed(held!);
      return view(held!);
    case "undo_drift": {
      const out = a.ids.map((id: string) => {
        const d = held!.differences.find((x) => x.id === id)!;
        if (d.state === "planned") return { id, result: "refused", error: { code: "already_planned", message: "The work of this difference is planned already." } };
        Object.assign(d, { state: "open", answer: null, reason: null, decidedAt: null });
        return { id, result: "applied", error: null };
      });
      changed(held!);
      return out;
    }
    case "plan_drift_work": {
      const work = held!.differences.filter((d) => d.state === "to_plan");
      for (const d of work) d.state = "planned";
      changed(held!);
      setTimeout(() => {
        if (mode !== "noplan") return tellPlan();
        for (const d of work) d.state = "to_plan";
        changed(held!);
      }, Number(new URLSearchParams(location.search).get("driftPlanMs") ?? 1500));
      return { planned: work.length };
    }
    case "discard_graduation_run":
      if (a.runId !== DRIFT_RUN) return NOT_HANDLED;
      first.state = "stopped";
      changed(first);
      return NOT_HANDLED;
    default:
      return NOT_HANDLED;
  }
}

/** GRD-FR-VVZH: what makes the run of the check a drift run. */
export const driftRunData = () => ({ name: REQUEST, checkId: "dc1", commit: "a1b2c3d4", part: mode === "running" ? 2 : 5, parts: 5 });
export const driftRunState = () => (mode === "running" ? "working" : "completed");
