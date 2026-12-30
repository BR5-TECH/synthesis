/*
 * A drift check of the Dashboard conversation (DRF, DRV, DCC), for UI auditing only.
 *
 * - `?drift` ends the conversation with a check of 10 differences: 5 old texts,
 *   3 things that are not built, and 2 questions.
 * - `?drift=large` has 100 differences of each kind, and 37 parts that are left.
 * - `?drift=running` works on its parts, and finds one more difference each 4 seconds.
 *   `window.__driftNext()` gives the next one at once, and `window.__driftEnd()` ends it.
 * - `?drift=part` has a part that was not checked.
 * - `?drift=refuse` refuses the first answers: edits that wait, a text that is gone,
 *   and a difference that changed.
 * - `?drift=guard` refuses the first HLD edits for a main branch of another repository.
 * - `?drift=none` found nothing, and `=noplan` gives no proposal for the work.
 * - `?drift=small` adds 5 small corrections, and `=gaps` has each row of Missing work.
 * - `?drift=design` is a check of the default agent, with features. 2 of its 5 parts are left.
 *   `=designRunning` works, and `__driftNext()` gives its differences.
 * - `?drift=known` found only differences that an earlier check holds.
 * - `?drift=paused` and `=failed` stopped after 2 parts, and `&driftEmpty` with no difference.
 * - `window.__driftCheck`, set before the page loads, is a check of the real core.
 */
import { corrections, design, gaps, hundred, ten } from "./mock-drift-seeds";
import { NOT_HANDLED } from "./mock-github-polling";

type Item = Record<string, any>;
const mode = new URLSearchParams(location.search).get("drift");
export const talksDrift = mode !== null;
export const DRIFT_RUN = "g-drift";
const MIN = 60_000;
const ago = (min: number) => new Date(Date.now() - min * MIN).toISOString();
const REQUEST = mode === "large" ? "Check everything against the HLD." : "Compare how work is merged, trust, and agents with the HLD. Leave voice out.";

const part = (title: string, state = "checked", over: Item = {}) => ({ title, featureIds: [], specifications: [], codePaths: [], state, cause: null, dropped: 0, notChecked: [], ...over });
const NAMES = ["Merges", "Trust", "Agents", "OpenSpec archives", "Runs"];
const isStopped = mode === "paused" || mode === "failed";
const partsOf = (): Item[] => {
  if (mode === "large") return Array.from({ length: 41 }, (_, i) => part(`Capability ${i + 1}`, i < 4 ? "checked" : "waiting"));
  if (mode === "running") return NAMES.map((name, i) => part(name, i === 0 ? "checked" : "waiting"));
  if (mode === "design") return NAMES.map((name, i) => part(name, i < 3 ? "checked" : "waiting"));
  if (mode === "designRunning") return [];
  if (isStopped) return NAMES.map((name, i) => part(name, i < 2 ? "checked" : "waiting"));
  if (mode === "part")
    return NAMES.map((name) =>
      name === "OpenSpec archives" ? part(name, "not_checked", { cause: "execution_timeout" }) : name === "Trust" ? part(name, "checked", { notChecked: [{ what: "the key of the sandbox", why: "Its file is not in the repository." }] }) : part(name),
    );
  return NAMES.map((name) => part(name));
};

interface Check { id: string; area: string; continues: string | null; state: string; end: string | null; parts: Item[]; differences: Item[]; endedAt: string | null; planned: number; knownOpen: number; request?: string }
const SEEDS: Record<string, () => Item[]> = { large: hundred, none: () => [], known: () => [], gaps, design, designRunning: design, small: () => [...ten(), ...corrections()] };
const all = isStopped && new URLSearchParams(location.search).has("driftEmpty") ? [] : (SEEDS[mode ?? ""] ?? ten)();
const works = mode === "running" || mode === "designRunning";
let coming: Item[] = works ? all.splice(mode === "running" ? 1 : 0) : [];
const ENDS: Record<string, string | null> = { large: "page_full", design: "turn_end", running: null, designRunning: null, paused: null, failed: null };
const checks: Check[] = [{
  id: "dc1",
  area: mode === "design" || mode === "designRunning" ? "design" : "built",
  continues: null,
  state: works ? "running" : mode === "paused" ? "stopped" : mode === "failed" ? "failed" : "ended",
  end: mode !== null && mode in ENDS ? ENDS[mode] : "all_checked",
  parts: partsOf(),
  differences: all,
  endedAt: works ? null : ago(18),
  planned: mode === "gaps" ? 4 : 0,
  knownOpen: mode === "known" ? 8 : 0,
}];
if (mode === "known") checks.unshift({ ...checks[0], id: "dc0", differences: ten().slice(0, 8), knownOpen: 0 });
const real = (window as any).__driftCheck;
if (real) {
  const { summary: held } = real;
  Object.assign(checks[0], {
    area: held.area ?? "built", state: held.state, end: held.end, endedAt: held.endedAt, parts: real.parts, planned: held.planned ?? 0, knownOpen: held.knownOpen ?? 0, request: held.request,
    differences: real.differences.map((d: Item) => ({ gap: null, behaviors: [], rewriting: false, ...d })),
  });
}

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
  area: c.area,
  request: c.request ?? REQUEST,
  cause: c.continues ? "author" : "agent",
  continues: c.continues,
  runId: c.area === "design" ? null : c.id === "dc1" ? DRIFT_RUN : `g-${c.id}`,
  state: c.state,
  end: c.end,
  parts: { total: c.parts.length, checked: c.parts.filter((p) => p.state === "checked").length, left: c.parts.filter((p) => p.state !== "checked").length },
  open: { oldText: openOf(c, "old_text"), missingWork: openOf(c, "missing_work"), missingTest: openOf(c, "missing_test"), yourCall: openOf(c, "your_call"), small: openOf(c, "small") },
  toPlan: count(c, "to_plan"),
  planned: c.planned,
  knownOpen: c.knownOpen,
  knownIn: c.knownOpen > 0 ? (checks.find((other) => other.id !== c.id)?.id ?? null) : null,
  startedAt: ago(39),
  endedAt: c.endedAt,
});
const view = (c: Check) => structuredClone({ summary: summary(c), commit: "a1b2c3d4", parts: c.parts, differences: c.differences });

const first = checks.find((c) => c.id === "dc1")!;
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
    design: "I compared the HLD and the features of the plan with the specifications. The differences are here, sorted by what they need from you.",
    designRunning: "I compare the HLD and the features of the plan with the specifications.",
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
  if (waits.has("text_changed") && d === c.differences[1]) return waits.delete("text_changed"), { ...refuse("text_changed", "The text is gone."), by: "answer" };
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
      const next: Check = { area: held.area, planned: 0, knownOpen: 0, id: `dc${checks.length + 7}`, continues: held.id, state: "running", end: null, parts: held.parts.filter((p) => p.state !== "checked").map((p) => ({ ...p, state: "waiting" })), differences: [], endedAt: null };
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
    case "rewrite_drift": {
      const d = held!.differences.find((x) => x.id === a.id)!;
      d.rewriting = true;
      changed(held!);
      setTimeout(() => {
        for (const e of d.answers.built.edits) e.new = `${e.new} This is the new text.`;
        Object.assign(d, { rewriting: false, basis: `${d.basis}n` });
        changed(held!);
      }, Number(new URLSearchParams(location.search).get("driftRewriteMs") ?? 1500));
      return view(held!);
    }
    case "continue_graduation_run":
      if (a.runId !== DRIFT_RUN) return NOT_HANDLED;
      first.state = "running";
      changed(first);
      return NOT_HANDLED;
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
export const driftRunData = () => ({ name: REQUEST, checkId: "dc1", commit: "a1b2c3d4", part: works || isStopped ? 2 : 5, parts: 5 });
export const driftRunState = () => (works ? "working" : mode === "paused" ? "interrupted" : mode === "failed" ? "failed" : "completed");
export const driftRunRest = () => ({
  interruption: mode === "paused" ? { reason: "author_pause", at: ago(18), detail: "" } : null,
  failure: mode === "failed" ? { code: "drift_parts_failed", message: "Three parts one after the other gave no answer that can be used.", retryable: false } : null,
});
