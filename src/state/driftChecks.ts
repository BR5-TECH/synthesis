/**
 * The drift checks that a surface shows (`DRV-drift-review.md`), outside React,
 * because the side of the Dashboard, the tab, and the card of the conversation
 * show one state (DRV-FR-EFCV). Which differences show is in `driftRules.ts`.
 */
import { useCallback, useSyncExternalStore } from "react";

import {
  continueDriftCheck,
  continueGraduationRun,
  decideDrift,
  discardGraduationRun,
  listDriftChecks,
  planDriftWork,
  questionDrift,
  readDriftCheck,
  rewriteDrift,
  undoDrift,
} from "../api";
import { onMapPlanProposalsChanged } from "../events";
import { onDriftChanged } from "../factoryEvents";
import { logInfo, logWarn } from "../logging";
import type { DriftCheck, DriftDecision, DriftDifference, DriftOutcome } from "../types";
import { editsOf, openTotal, settle, stepOf, toAnswer, type DriftPlace, type DriftStep } from "./driftRules";
import { saveFiles } from "./driftFiles";
import { factoryErrorCode, factoryErrorMessage } from "./factoryErrors";
import { ERR_UNCONFIRMED, runMainBranchWrite, WRITE_CANCELLED, type WriteCancelled } from "./mainBranchWrite";
import { alsoAfterResync } from "./resync";

/** DRV-FR-KMMA: why an answer was refused. */
export interface DriftRefusal {
  code: string;
  message: string;
  /** On `text_changed`: what changed the text. */
  by?: "answer" | "other";
  /** The answer that was refused. */
  answer: DriftDecision;
}

/** DRV-FR-APTU: the last act, as **Undo** takes it back. */
export interface DriftAct {
  words: string;
  ids: string[];
  later: string[];
}

export interface DriftView extends DriftPlace {
  /** Null until the first read answers. */
  check: DriftCheck | null;
  /** Why the check could not be read. */
  error: string | null;
  /** DSD-FR-BRPV: the project has no such check any more. */
  isGone: boolean;
  /** The one open row, or null. */
  openId: string | null;
  /** DRV-FR-GNRR: the choices that the author changed and that are not sent. */
  choices: ReadonlyMap<string, DriftDecision>;
  refused: ReadonlyMap<string, DriftRefusal>;
  /** DRV-FR-KMMA: the differences whose text the agent wrote again and that the author has not answered. */
  fresh: ReadonlySet<string>;
  /** Why an act failed as a whole. */
  failed: string | null;
  isBusy: boolean;
  last: DriftAct | null;
  /** DRV-FR-ZFRP: the plan of the work. `asked` waits for the agent, and `proposed` has its proposal. */
  planning: "idle" | "sending" | "asked" | "proposed" | "failed";
  /** Counts the moves of the page, so that it can move the focus. */
  moved: number;
}

const EMPTY: DriftView = {
  check: null,
  error: null,
  isGone: false,
  step: null,
  isChosen: false,
  shown: [],
  later: new Set(),
  openId: null,
  choices: new Map(),
  refused: new Map(),
  fresh: new Set(),
  failed: null,
  isBusy: false,
  last: null,
  planning: "idle",
  moved: 0,
};

let views = new Map<string, DriftView>();
const readers = new Map<string, number>();
const reads = new Map<string, number>();
/** The newest read of each check. */
const running = new Map<string, Promise<void>>();
const listeners = new Set<() => void>();
let stop: (() => void) | null = null;
/** The check that the author opened, whose page has not taken the focus yet. */
let focusAsked: string | null = null;
/** Counts the projects of this window: an answer about the last project is dropped. */
let project = 0;

export const readDrift = (id: string): DriftView => views.get(id) ?? EMPTY;

function set(id: string, next: Partial<DriftView>): void {
  views = new Map(views).set(id, { ...readDrift(id), ...next });
  listeners.forEach((listener) => listener());
}

/** Put a check into the view. `place` is what an act changed before. */
function take(id: string, check: DriftCheck, place: Partial<DriftPlace> = {}): void {
  const held = readDrift(id);
  // DRV-FR-KMMA: the agent ended its work on these. The author decides the new text, also where it was left for later.
  const wasWriting = (row: string) => held.check?.differences.find((d) => d.id === row && d.rewriting);
  const isNew = check.differences.filter((d) => !d.rewriting && d.state === "open" && (wasWriting(d.id)?.basis ?? d.basis) !== d.basis).map((d) => d.id);
  const fresh = isNew.length > 0 ? new Set([...held.fresh, ...isNew]) : held.fresh;
  const refused = isNew.length > 0 ? new Map([...held.refused].filter(([row]) => !isNew.includes(row))) : held.refused;
  const later = isNew.some((row) => held.later.has(row)) ? new Set([...held.later].filter((row) => !isNew.includes(row))) : held.later;
  const next = settle(check, { step: held.step, isChosen: held.isChosen, shown: held.shown, later, ...place });
  const isNewSet = next.step !== held.step || !next.shown.some((x) => held.shown.includes(x));
  const isShown = held.openId !== null && next.shown.includes(held.openId);
  // DRV-FR-ZACW: the first row of a new set is open at first.
  const read = next.shown.find((row) => isNew.includes(row));
  const openId = read ?? (isNewSet ? (next.step === "old_text" ? (next.shown[0] ?? null) : null) : isShown ? held.openId : null);
  // DRF-FR-CWCD: the work is to plan again, so the turn of the agent made no proposal.
  const planning = (held.planning === "asked" || held.planning === "proposed") && check.summary.toPlan > 0 ? "failed" : held.planning;
  set(id, { check, error: null, isGone: false, ...next, openId, planning, fresh, refused });
}

/** Read a check again. It ends with the newest read, because an event can start one more. */
function refresh(id: string): Promise<void> {
  const at = (reads.get(id) ?? 0) + 1;
  reads.set(id, at);
  const of = project;
  const isNewest = () => reads.get(id) === at && of === project;
  // The answer of an act can also overtake a read, and then no other read runs.
  const newer = () => (running.get(id) === run ? undefined : running.get(id));
  const run: Promise<void> = readDriftCheck(id).then(
    (check) => (isNewest() ? take(id, check) : newer()),
    (e: unknown) => {
      if (!isNewest()) return newer();
      const code = factoryErrorCode(e);
      set(id, { error: factoryErrorMessage(e), isGone: code === "unknown_check" });
      logWarn(["frontend", "backend"], "a drift check could not be read", { code });
    },
  );
  running.set(id, run);
  return run;
}

export const refreshDrift = (id: string): Promise<void> => refresh(id);

const isPlanned = ({ planning }: DriftView) => planning === "sending" || planning === "asked";

/** DRV-FR-ZFRP: the agent has the work of this check, so its next proposal is the plan of it. */
export const waitsForPlan = (id: string): boolean => isPlanned(readDrift(id)) || readDrift(id).planning === "proposed";

function start(): void {
  const readAll = () => readers.forEach((_, id) => void refresh(id));
  const unlisten = alsoAfterResync(
    onDriftChanged(({ checkId }) => {
      if (readers.has(checkId)) void refresh(checkId);
    }),
    readAll,
  );
  const proposals = onMapPlanProposalsChanged(() => {
    for (const id of readers.keys()) if (isPlanned(readDrift(id))) set(id, { planning: "proposed" });
  });
  stop = () => [unlisten, proposals].forEach((pending) => void pending.then((fn) => fn()).catch(() => undefined));
}

function subscribe(id: string, listener: () => void): () => void {
  if (stop === null) start();
  listeners.add(listener);
  readers.set(id, (readers.get(id) ?? 0) + 1);
  if (readers.get(id) === 1) void refresh(id);
  return () => {
    listeners.delete(listener);
    const left = (readers.get(id) ?? 1) - 1;
    if (left > 0) readers.set(id, left);
    else {
      readers.delete(id);
      // Nobody hears the proposal from here on, so the page does not wait for it later.
      if (readDrift(id).planning === "asked") views = new Map(views).set(id, { ...readDrift(id), planning: "proposed" });
    }
    if (readers.size === 0) {
      stop?.();
      stop = null;
    }
  };
}

export function useDrift(id: string): DriftView {
  const follow = useCallback((listener: () => void) => subscribe(id, listener), [id]);
  const read = useCallback(() => readDrift(id), [id]);
  return useSyncExternalStore(follow, read, read);
}

/** DSD-FR-BRPV: whether the check of the side is gone. */
export function useDriftGone(id: string | null): boolean {
  return useSyncExternalStore(
    useCallback((listener: () => void) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    }, []),
    () => id !== null && readDrift(id).isGone,
  );
}

// ---- what the page shows ----

/** DRV-FR-PFOO: the author opens a step. What was left for later in it is asked again. */
export function openDriftStep(id: string, step: DriftStep): void {
  const { check, later } = readDrift(id);
  if (!check) return;
  const again = new Set([...later].filter((x) => !check.differences.some((d) => d.id === x && stepOf(d) === step)));
  take(id, check, { step, isChosen: true, shown: [], later: again });
  set(id, { moved: readDrift(id).moved + 1 });
}

export const openDriftRow = (id: string, row: string | null): void => set(id, { openId: row });

export function chooseDrift(id: string, row: string, choice: DriftDecision): void {
  set(id, { choices: new Map(readDrift(id).choices).set(row, choice) });
}

/** Go on from a set with nothing to answer: each row moved to Your call, or the agent writes it again. */
export function leaveDriftSet(id: string): void {
  const { check, shown, later } = readDrift(id);
  if (!check) return;
  const writing = check.differences.filter((d) => d.rewriting && shown.includes(d.id)).map((d) => d.id);
  take(id, check, { isChosen: false, shown: [], later: new Set([...later, ...writing]) });
  set(id, { moved: readDrift(id).moved + 1 });
}

/** DRV-FR-VWEJ: the author opens the page, so the focus goes to its title. */
export function askDriftFocus(id: string): void {
  focusAsked = id;
  if (readers.has(id)) set(id, { moved: readDrift(id).moved + 1 });
}

export const isDriftFocusAsked = (id: string): boolean => focusAsked === id;

export function endDriftFocus(): void {
  focusAsked = null;
}

// ---- the acts ----

export interface DriftEntry {
  difference: DriftDifference;
  answer: DriftDecision;
  reason?: string;
}

/** DRV-FR-NKHV: kinds and counts alone. */
const countsOf = (entries: readonly DriftEntry[]) => {
  const count = (answer: DriftDecision) => entries.filter((e) => e.answer === answer).length;
  return { design: count("design"), built: count("built"), keep: count("keep"), later: count("later") };
};

const refusalOf = (e: unknown) => ({ code: factoryErrorCode(e), message: factoryErrorMessage(e) });

const idsIn = (outcomes: readonly DriftOutcome[], result: DriftOutcome["result"]) => new Set(outcomes.filter((o) => o.result === result).map((o) => o.id));

/**
 * MBW-FR-RMCO, MBW-FR-YSMC: send entries that can write the HLD. The core refuses an
 * unconfirmed write for each entry and not for the call, so the author confirms, and the
 * refused entries alone go again. An entry in no outcome was not sent, or was cancelled.
 */
async function writeHld(ids: string[], writes: boolean, call: (ids: string[]) => Promise<DriftOutcome[]>): Promise<DriftOutcome[] | WriteCancelled> {
  if (!writes) return call(ids);
  const done: DriftOutcome[] = [];
  let open: DriftOutcome[] = [];
  try {
    const answer = await runMainBranchWrite("accept_change", async () => {
      const outcomes = await call(open.length > 0 ? open.map((o) => o.id) : ids);
      open = outcomes.filter((o) => o.error?.code === ERR_UNCONFIRMED);
      done.push(...outcomes.filter((o) => !open.includes(o)));
      if (open.length > 0) throw open[0].error;
      return done;
    });
    return answer === WRITE_CANCELLED && done.length > 0 ? done : answer;
  } catch (e) {
    // The branch is confirmed, and the core refuses it all the same.
    if (open.length === 0) throw e;
    return [...done, ...open];
  }
}

/** One act at a time. A failure of the act as a whole keeps what shows. */
async function act<T>(id: string, kind: string, paths: string[], call: () => Promise<T | WriteCancelled>, then: (answer: T) => Promise<void>): Promise<void> {
  if (readDrift(id).isBusy) return;
  const of = project;
  set(id, { isBusy: true, failed: null });
  const fail = (code: string, message: string) => {
    logWarn(["frontend", "backend"], "an act of the drift review failed", { act: kind, code });
    // The act took the focus of its button.
    if (of === project) set(id, { failed: message, moved: readDrift(id).moved + 1 });
  };
  try {
    if (!(await saveFiles(paths))) return fail("not_saved", "Your text of the HLD file could not be saved, so nothing was changed.");
    const answer = await call();
    if (of !== project) return;
    if (answer === WRITE_CANCELLED) return set(id, { moved: readDrift(id).moved + 1 });
    await then(answer);
  } catch (e) {
    const { code, message } = refusalOf(e);
    fail(code, message);
  } finally {
    if (of === project) set(id, { isBusy: false });
  }
}

/** DRF-FR-OKNP: send the answers of the author. `say` gives the words of what was applied. */
export function decideDifferences(id: string, entries: readonly DriftEntry[], say: (applied: readonly DriftEntry[]) => string): Promise<void> {
  const paths = entries.flatMap(({ difference, answer }) => editsOf(difference, answer).map((edit) => edit.path));
  const answers = entries.map(({ difference, answer, reason }) => ({ id: difference.id, answer, basis: difference.basis, ...(reason ? { reason } : {}) }));
  const send = (ids: string[]) => decideDrift(id, answers.filter((a) => ids.includes(a.id)));
  return act(id, "decide", paths, () => writeHld(answers.map((a) => a.id), paths.length > 0, send), async (outcomes: DriftOutcome[]) => {
    const isApplied = idsIn(outcomes, "applied");
    const isRefused = new Map(outcomes.filter((o) => o.result === "refused").map((o) => [o.id, o.error]));
    const applied = entries.filter((e) => isApplied.has(e.difference.id));
    const held = readDrift(id);
    const refused = new Map([...held.refused].filter(([row]) => !entries.some((e) => e.difference.id === row)));
    for (const { difference, answer } of entries) {
      const error = isRefused.get(difference.id);
      if (error !== undefined) refused.set(difference.id, { ...refusalOf(error), by: error?.by, answer });
    }
    const left = applied.filter((e) => e.answer === "later").map((e) => e.difference.id);
    const decided = applied.filter((e) => e.answer !== "later").map((e) => e.difference.id);
    logInfo(["frontend"], "drift differences answered", { ...countsOf(entries), applied: applied.length, refused: isRefused.size });
    set(id, {
      refused,
      last: applied.length > 0 ? { words: say(applied), ids: decided, later: left } : held.last,
      planning: decided.length > 0 ? "idle" : held.planning,
      isChosen: false,
      later: new Set([...held.later, ...left]),
      fresh: new Set([...held.fresh].filter((row) => !isApplied.has(row))),
      // The rows that moved to Your call leave with the act.
      shown: held.shown.filter((row) => !isApplied.has(row) && entries.some((e) => e.difference.id === row)),
    });
    await refresh(id);
    const now = readDrift(id);
    // DRV-FR-KMMA: the first refused row is open, with its reason.
    set(id, { moved: now.moved + 1, openId: now.shown.find((row) => isRefused.has(row)) ?? now.openId });
  });
}

/** DRV-FR-QITE: the author does not agree, so the difference becomes a question. */
export function questionDifference(id: string, row: string): Promise<void> {
  return act(id, "question", [], () => questionDrift(id, row), async (check) => {
    reads.set(id, (reads.get(id) ?? 0) + 1);
    logInfo(["frontend"], "a drift difference moved to your call", {});
    take(id, check);
    set(id, { openId: null, moved: readDrift(id).moved + 1 });
  });
}

/** DRV-FR-KMMA: the edit of a difference fits no more, so the default agent writes its text again. */
export function rewriteDifference(id: string, row: string): Promise<void> {
  return act(id, "rewrite", [], () => rewriteDrift(id, row), async () => {
    logInfo(["frontend"], "a new text of a drift difference asked", {});
    await refresh(id);
    set(id, { moved: readDrift(id).moved + 1 });
  });
}

/** DRV-FR-APTU: take decided differences back. `later` alone changes nothing in the core. */
export function undoDifferences(id: string, { ids, later }: Pick<DriftAct, "ids" | "later">): Promise<void> {
  const { check } = readDrift(id);
  const of = (row: string) => check?.differences.find((d) => d.id === row);
  const paths = ids.flatMap((row) => {
    const d = of(row);
    return d ? editsOf(d, d.answer).map((edit) => edit.path) : [];
  });
  const call = () => (ids.length > 0 ? writeHld(ids, paths.length > 0, (rows) => undoDrift(id, rows)) : Promise.resolve([]));
  return act(id, "undo", paths, call, async (outcomes: DriftOutcome[]) => {
    const isApplied = idsIn(outcomes, "applied");
    const refused = outcomes.filter((o) => o.result === "refused");
    const back = [...ids.filter((row) => isApplied.has(row)), ...later];
    logInfo(["frontend"], "drift answers taken back", { applied: back.length, refused: refused.length });
    const held = readDrift(id);
    // The first one that is open again shows first.
    const first = back.map(of).find((d) => d !== undefined);
    set(id, {
      last: null,
      failed: refused[0] ? refusalOf(refused[0].error).message : null,
      isChosen: false,
      later: new Set([...held.later].filter((row) => !later.includes(row))),
      ...(first ? { planning: "idle", step: stepOf(first), shown: first.kind === "your_call" ? [first.id] : [] } : {}),
    });
    await refresh(id);
    set(id, { moved: readDrift(id).moved + 1 });
  });
}

/**
 * DRV-FR-ZFRP, DRV-FR-VPAJ: the agent plans the work, in the Dashboard conversation.
 * Planned work cannot be taken back, so the last act has no Undo after it.
 */
export async function planDrift(id: string): Promise<void> {
  const { planning } = readDrift(id);
  if (planning === "sending" || planning === "asked") return;
  // The turn of the agent starts with the call, and its proposal can be there before the answer.
  const of = project;
  set(id, { planning: "sending", failed: null, moved: readDrift(id).moved + 1 });
  try {
    const { planned } = await planDriftWork(id);
    if (of !== project) return;
    logInfo(["frontend"], "drift work given to the agent", { planned });
    set(id, { last: null });
    await refresh(id);
    if ((readDrift(id).check?.summary.toPlan ?? 0) > 0) set(id, { planning: "failed" });
    else if (readDrift(id).planning === "sending") set(id, { planning: "asked" });
  } catch (e) {
    const { code, message } = refusalOf(e);
    logWarn(["frontend", "backend"], "drift work was not given to the agent", { code });
    if (of === project) set(id, { planning: "failed", failed: message });
  }
}

/** The proposal of the agent is there. */
export const endDriftPlan = (id: string): void => set(id, { planning: "idle" });

/** DCC-FR-LSPZ: end the run of the check. The differences that it found stay. */
export function stopDrift(id: string, runId: string): Promise<void> {
  return act(id, "stop", [], () => discardGraduationRun(runId), async () => {
    logInfo(["frontend"], "a drift check was stopped", {});
    await refresh(id);
  });
}

/** DCC-FR-NWSK: a run that stopped goes on with the first part that is not finished. */
export function continueDrift(id: string, runId: string): Promise<void> {
  return act(id, "continue", [], () => continueGraduationRun(runId), async () => {
    logInfo(["frontend"], "a drift check goes on", {});
    await refresh(id);
  });
}

/** DRV-FR-PUZE: the newest other check with an open difference or with work to plan (DRF-FR-BVEA). A check that found known ones alone leads there. */
export async function findKnownCheck(id: string): Promise<string | null> {
  let found: string | null = null;
  await act(id, "known", [], listDriftChecks, async ({ checks }) => {
    found = checks.find((c) => c.id !== id && (openTotal({ summary: c }) > 0 || c.toPlan > 0))?.id ?? null;
    if (found === null) set(id, { failed: "No other check has an open difference any more." });
  });
  return found;
}

/**
 * DRV-FR-TJEM: the check of the parts that are left. The agent can have started one
 * already, so the list is read first.
 */
export async function checkNextPart(id: string): Promise<string | null> {
  let next: string | null = null;
  const find = async () => (await listDriftChecks()).checks.find((c) => c.continues === id) ?? continueDriftCheck(id);
  await act(id, "next", [], find, async (summary) => {
    logInfo(["frontend"], "the next part of a drift check opens", { left: readDrift(id).check?.summary.parts.left ?? 0 });
    next = summary.id;
  });
  return next;
}

/** The rows that show and that the act of the step answers. */
export const rowsToAnswer = (view: DriftView): DriftDifference[] => (view.check ? toAnswer(view.check, view) : []);

/** Another project opened in this window: its checks are not the ones of the last project. */
export function forgetDriftChecks(): void {
  project += 1;
  focusAsked = null;
  reads.forEach((at, id) => reads.set(id, at + 1));
  views = new Map();
  listeners.forEach((listener) => listener());
  readers.forEach((_, id) => void refresh(id));
}

/** Forget everything. Tests only. */
export function resetDriftChecksForTest(): void {
  stop?.();
  stop = null;
  listeners.clear();
  readers.clear();
  project += 1;
  focusAsked = null;
  views = new Map();
  running.clear();
}
