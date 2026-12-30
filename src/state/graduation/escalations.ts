/**
 * The questions a run stopped to ask, and the answers the author gives
 * (`../../../specifications/ui/GEA-graduation-escalation-answering.md`).
 */

import { runTitle } from "./merge";
import { isPullRequestWindowOpenFor } from "../pullRequestSessions";
import type {
  EscalationAnswerInput,
  GraduationEscalation,
  GraduationRun,
} from "../../types/graduation";
import { interruptionCause, isFailureStop } from "./stages";
import { checksNotPassedRestOf, totalTimeLimitRestOf } from "./rest";
import { planRaiseStatement, planRestOf } from "./planRest";
import { waitsForPermission } from "./liveTurn";
import { holdsOpenToolEscalation, liveUntilOf } from "./liveEscalation";
import type { NotificationLevel } from "../toasts";
import type { QuestionDraftAnswer } from "../questionAnswerDrafts";
import { assistRestHeadline, attemptTriggerWords } from "./assist";

/** The questions this run is waiting on, or none. */
export function questionsOf(run: GraduationRun) {
  return run.escalation?.questions ?? [];
}

/**
 * GEA-FR-VWQH: the whole ordered set of answers from the draft, or `null` while
 * it does not cover every recorded question. The backend records nothing from
 * a set that does not cover them all, so composing one would only be refused.
 *
 * GEA-FR-TSQO: a chosen proposed response sends its own answer and summary, and
 * the note where one was written. The own answer sends its text, its first 120
 * characters as the summary (GEA-FR-NXFQ), and no note (GEA-FR-PLTO).
 *
 * GEA-FR-DNBI: an option's position is its 1-based place in the recorded list.
 */
export function composeEscalationAnswers(
  escalation: GraduationEscalation,
  recall: (position: number) => QuestionDraftAnswer,
): EscalationAnswerInput[] | null {
  const composed: EscalationAnswerInput[] = [];
  for (const question of escalation.questions) {
    const draft = recall(question.position);
    if (question.options.length === 0 || draft.ownWords) {
      const answer = draft.typed.trim();
      if (answer === "") return null;
      // Counted in code points, the unit every escalation limit is counted in
      // (ESU-FR-11), so a cut never splits a character in two.
      const summary = Array.from(answer).slice(0, 120).join("");
      composed.push({ position: question.position, answer, summary });
      continue;
    }
    const option = draft.selected === null ? undefined : question.options[draft.selected - 1];
    // A selection naming an option the re-read run no longer records is none.
    if (!option) return null;
    const note = draft.note.trim();
    composed.push({
      position: question.position,
      answer: option.answer,
      summary: option.summary,
      ...(note === "" ? {} : { note }),
    });
  }
  return composed;
}

/**
 * GRU-FR-BLSS: whether this run raises for the author's attention. An
 * interrupted run raises when it stopped on a failure, and not when the author
 * or the application stopped it on purpose.
 */
export function raisesForRun(run: GraduationRun): boolean {
  // GRU-FR-YBHX / NTF-FR-ACLX: a turn that waits for the author's permission
  // raises, as an escalation does.
  if (waitsForPermission(run)) return true;
  // GRU-FR-YOJH: a turn that waits inside its escalation call raises, as an
  // escalation at rest does.
  if (holdsOpenToolEscalation(run)) return true;
  if (run.state === "interrupted") {
    return run.interruption ? isFailureStop(run.interruption.reason) : false;
  }
  if (startedAttempt(run) !== null) return true;
  // A run raises for its committed work once: not again after each attempt.
  if (run.state === "waiting") return !run.assist?.lastAction;
  return (
    run.state === "awaiting_author" ||
    run.state === "blocked" ||
    run.state === "completed" ||
    run.state === "discarded" ||
    run.state === "failed"
  );
}

/** NTF-FR-KSAW: when the attempt that now works on the run started, or null. */
function startedAttempt(run: GraduationRun): string | null {
  const last = run.assist?.lastAction;
  const triggers = run.assist?.attempt?.triggers;
  if (!triggers || last?.kind !== "attempt_started") return null;
  // The application itself updates a branch that has no conflict (AWK-FR-VKTD), so
  // a moved target alone raises only once an agent works on it.
  const onlyMoved = triggers.length > 0 && triggers.every(({ kind }) => kind === "base_moved");
  if (onlyMoved && run.assist?.waitReason !== "agent_updating_branch") return null;
  return run.state === "queued" || run.state === "working" || run.state === "reviewing"
    ? last.at
    : null;
}

/** NTF-FR-MERG: the pull request that a completed run merged with, or null. */
export function mergedPullRequest(run: GraduationRun): number | null {
  return run.state === "completed" && run.pullRequest?.state === "merged"
    ? run.pullRequest.number
    : null;
}

/**
 * CPR-FR-VOEB: a completed PR summary run whose head has its Create a PR window
 * open raises nothing. The window already shows the result, and a toast there
 * would cover the window's own controls. With the window closed, it raises.
 */
export function shownInOpenPullRequestWindow(run: GraduationRun): boolean {
  const head = run.prSummary?.head;
  return run.state === "completed" && !!head && isPullRequestWindowOpenFor(head);
}

/**
 * GRU-FR-BLSS: the level a run's raise carries. A run that waits on the author
 * or whose publication stopped is Warn. A run that failed, or that stopped on a
 * failure reason, is Error. A completed or discarded run is Info.
 */
export function raiseLevel(run: GraduationRun): NotificationLevel {
  switch (run.state) {
    case "awaiting_author":
    case "blocked":
      return "Warn";
    // NTF-FR-ACLX: a turn that waits for the author's permission.
    case "working":
    case "reviewing":
    case "proving":
      // GRU-FR-YOJH: a turn that waits for the author's answer.
      return waitsForPermission(run) || holdsOpenToolEscalation(run) ? "Warn" : "Info";
    case "failed":
    case "interrupted":
      return "Error";
    default:
      return "Info";
  }
}

/** A stable key for the raise a run currently carries. */
export function raiseKey(run: GraduationRun): string {
  return `${run.id}:${run.state}`;
}

/**
 * GRU-FR-BLSS / GRU-FR-KWQX: what identifies one entry of a run into the state
 * it raises for. A run raises when it enters a state, not on each change while
 * it stays there: a resting run that the backend saves again (an answer handed
 * over, a field written) keeps the same entry. A new rest, a new escalation, a
 * new blocker attempt, or a new stop is a new entry.
 */
export function raiseEntry(run: GraduationRun): string {
  // GRU-FR-YOJH: a tool-form escalation is one entry from the moment it
  // becomes live, through the end of its wait, to the rest in
  // `awaiting_author` that can follow it. So it raises once.
  if (
    run.escalation?.route === "tool" &&
    (holdsOpenToolEscalation(run) || run.state === "awaiting_author")
  ) {
    return JSON.stringify([
      run.id,
      "tool_escalation",
      run.escalation.raisedAt,
      waitsForPermission(run),
    ]);
  }
  // NTF-FR-KSAW: one entry for an attempt, whatever state it passes.
  const attempt = startedAttempt(run);
  if (attempt !== null) return JSON.stringify([run.id, "assist_attempt", attempt]);
  return JSON.stringify([
    run.id,
    run.state,
    mergedPullRequest(run),
    run.rest?.reason ?? null,
    run.rest?.at ?? null,
    run.escalation?.raisedAt ?? null,
    run.blocker?.code ?? null,
    run.blocker?.attempt ?? null,
    run.interruption?.reason ?? null,
    run.interruption?.at ?? null,
    // GRU-FR-YBHX: one entry while any permission waits, so a request that
    // arrives while another waits raises nothing.
    waitsForPermission(run),
  ]);
}

/**
 * GRU-FR-BLSS: the runs a project holds in a raising state when it opens are
 * no news to this session, so their present entry counts as raised. A later
 * save of the same rest then raises nothing, and a new entry still raises.
 */
export function seedRaisedEntries(
  raised: Map<string, string>,
  runs: readonly GraduationRun[],
): number {
  let seeded = 0;
  for (const run of runs) {
    if (!raisesForRun(run) || raised.has(run.id)) continue;
    raised.set(run.id, raiseEntry(run));
    seeded += 1;
  }
  return seeded;
}

/**
 * GRU-FR-BLSS: the title the notification carries.
 *
 * A merge run's reads as a merge, and no wording of it calls it a graduation
 * of a draft (GRU-FR-ZKYU).
 */
export function raiseTitle(run: GraduationRun, stateWord: string): string {
  return run.merge ? `Merge · ${stateWord}` : `Implementation · ${stateWord}`;
}

/**
 * NTF-FR-BDNY / GXD-FR-QUCP: the cause a sandbox launch failure names, read
 * from the run's detail, or `null` where the detail is not a sandbox failure.
 */
export function sandboxFailureCause(run: GraduationRun): string | null {
  const interruption = run.interruption;
  if (!interruption || interruption.reason !== "launch_failed") return null;
  const match = /^The Microsandbox VM could not start: (.+?)\.(?: |$)/.exec(interruption.detail ?? "");
  return match ? match[1] : null;
}

/**
 * GRU-FR-PTFJ / NTF-FR-TFIY / GXD-FR-ZPYN: the cause a dev container launch
 * failure names, read from the run's detail, or `null` where the detail is not
 * one.
 */
export function devcontainerFailureCause(run: GraduationRun): string | null {
  const interruption = run.interruption;
  if (!interruption || interruption.reason !== "launch_failed") return null;
  const detail = interruption.detail ?? "";
  if (detail.startsWith("The dev container could not start.")) {
    return "the dev container could not start";
  }
  const missing = /^The dev container does not hold the agent CLI `([^`]+)`/.exec(detail);
  return missing ? `the dev container does not hold the agent CLI ${missing[1]}` : null;
}

/** GRU-FR-FJZD / NTF-FR-BDNY: the stop sentence of an interrupted run. */
function interruptedStatement(run: GraduationRun, title: string): string {
  if (!run.interruption) return `“${title}” stopped.`;
  const devcontainer = devcontainerFailureCause(run);
  if (devcontainer) return `“${title}” stopped: ${devcontainer}.`;
  const sandbox = sandboxFailureCause(run);
  if (sandbox) return `“${title}” stopped: the Microsandbox VM could not start — ${sandbox}.`;
  return `“${title}” stopped: ${interruptionCause(run.interruption.reason)}.`;
}

/**
 * GRU-FR-BLSS / GRU-FR-WKTL: the line of a run that waits on the author. A run
 * at rest on the total time limit says that limit, not a spent pass budget.
 */
function awaitingStatement(run: GraduationRun, title: string): string {
  if (run.escalation) return `“${title}” is waiting for your answer.`;
  // GRU-FR-CMXR: a rest of assisted work needs the author.
  if (assistRestHeadline(run)) return `Assisted work on “${title}” stopped and needs you.`;
  if (totalTimeLimitRestOf(run)) return `“${title}” stopped at its total time limit.`;
  // GRU-FR-WVDV: a run whose required checks did not pass says so.
  if (checksNotPassedRestOf(run)) return `“${title}” stopped: its required checks did not pass.`;
  // GRU-FR-KWQX: a plan rest names the change, and says where it is decided.
  const plan = planRestOf(run);
  if (plan) return planRaiseStatement(plan, title, run.openspec?.change ?? title);
  return `“${title}” is waiting for your decision.`;
}

/** GRU-FR-BLSS: the one line the notification carries. */
export function raiseStatement(run: GraduationRun): string {
  const title = runTitle(run);
  // NTF-FR-ACLX: the body says that the agent asks for permission.
  if (waitsForPermission(run)) return `The agent of “${title}” asks for permission.`;
  // GRU-FR-YOJH: the body says that the agent waits for an answer.
  if (holdsOpenToolEscalation(run)) {
    return liveUntilOf(run)
      ? `The agent of “${title}” waits for your answer.`
      : `“${title}” is waiting for your answer.`;
  }
  if (startedAttempt(run) !== null) {
    return `An agent started on the pull request of “${title}”: ${attemptTriggerWords(run)}.`;
  }
  const merged = mergedPullRequest(run);
  if (merged !== null) return `Pull request #${merged} of “${title}” is merged.`;
  if (run.merge) {
    switch (run.state) {
      case "awaiting_author":
        return awaitingStatement(run, title);
      case "blocked":
        return `“${title}” is blocked.`;
      case "completed":
        return `“${title}” is merged into ${run.merge.baseBranch}.`;
      case "discarded":
        return `“${title}” was discarded.`;
      case "failed":
        return `“${title}” failed.`;
      // GRU-FR-CXLB / NTF-FR-BDNY: a merge run stops on the terms every run has.
      case "interrupted":
        return interruptedStatement(run, title);
      default:
        return `“${title}” changed.`;
    }
  }
  switch (run.state) {
    case "awaiting_author":
      return awaitingStatement(run, title);
    case "blocked":
      return `“${title}” is blocked.`;
    case "waiting":
      return `“${title}” is committed on ${run.streamName} and waits for its pull request.`;
    case "completed":
      // GRU-FR-DQSA: a PR summary run commits nothing; it writes its result.
      if (run.prSummary) return `“${title}” wrote the pull request summary.`;
      // GRU-FR-YREV: a drift run commits nothing either.
      if (run.drift) return `“${title}” ended.`;
      return `“${title}” is committed on ${run.directTarget ? run.directTarget.branch : run.streamName}.`;
    case "discarded":
      return `“${title}” was discarded.`;
    case "failed":
      return `“${title}” failed.`;
    // GRU-FR-FJZD: the run and the cause its headline states.
    case "interrupted":
      return interruptedStatement(run, title);
    default:
      return `“${title}” changed.`;
  }
}

/** The notification address a run's raise carries. */
export function runAddress(run: GraduationRun): string {
  return `run/${run.id}`;
}
