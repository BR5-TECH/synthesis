/**
 * The parts of the move dialog that only show something
 * (`../../../specifications/ui/MPU-move-project-ui.md`).
 */
import { type ReactNode } from "react";

import type { MoveBlocker, MoveCheck, MoveDiverged, ProjectMove } from "../../types";
import { Icon } from "../icons";
import {
  blockerText,
  placeTitle,
  differsText,
  goesText,
  sizeText,
  staysText,
  stepText,
  STEPS,
  VM_STEPS,
  vmStepText,
  type BlockerAction,
  type VmStep,
} from "./moveText";

/** MPU-FR-HLRZ. */
export function MoveSummary({ check, isRemote }: { check: MoveCheck; isRemote: boolean }) {
  return (
    <dl className="move-summary">
      <dt>Goes along</dt>
      <dd>{goesText(check)}</dd>
      <dt>{isRemote ? "Stays there" : "Stays here"}</dt>
      <dd>{staysText(check)}</dd>
    </dl>
  );
}

interface MoveBlockersProps {
  blockers: readonly MoveBlocker[];
  onAct: (action: BlockerAction, blocker: MoveBlocker) => void;
}

/** MPU-FR-IZDQ. */
export function MoveBlockers({ blockers, onAct }: MoveBlockersProps) {
  return (
    <div className="move-block">
      <p className="move-block__head" role="status">
        <span className="move-dot" data-tone="warn" aria-hidden="true" />
        {blockers.length === 1
          ? "1 thing to finish before the move"
          : `${blockers.length} things to finish before the move`}
      </p>
      <ul>
        {blockers.map((blocker, at) => {
          const { title, note, button, action } = blockerText(blocker);
          return (
            <li key={`${blocker.kind}:${blocker.runId ?? blocker.title ?? at}`}>
              <span className="move-block__what">
                <span className="move-block__title">{title}</span>
                <span className="env-note">{note}</span>
              </span>
              {button && (
                <button
                  type="button"
                  className="btn btn--default btn--sm"
                  aria-label={`${button.replace("…", "")}: ${title}`}
                  onClick={() => onAct(action, blocker)}
                >
                  {button}
                </button>
              )}
            </li>
          );
        })}
      </ul>
      <p className="env-note move-block__foot">Each line goes away when it is done.</p>
    </div>
  );
}

export interface ShownMoveStep {
  key: string;
  text: string;
  state: "done" | "now" | "wait" | "away";
  detail?: string;
}

const stateOf = (at: number, now: number, isAway = false): ShownMoveStep["state"] =>
  at < now ? "done" : at > now ? "wait" : isAway ? "away" : "now";

/** The steps of a move that runs. */
export function stepsOf(move: ProjectMove, place: string): ShownMoveStep[] {
  const now = STEPS.indexOf(move.step);
  return STEPS.map((step, at) => {
    const bytes =
      at === now && move.total
        ? `${sizeText(move.done ?? 0)} of ${sizeText(move.total)}`
        : step === "records" && at > now && move.records
          ? sizeText(move.records)
          : undefined;
    return { key: step, text: stepText(step, place), state: stateOf(at, now, move.waits), detail: bytes };
  });
}

/** The part of the move that is done, from 0 to 1. */
export function shareOf({ step, done = 0, total }: ProjectMove): number {
  const part = total ? Math.min(1, done / total) : 0;
  switch (step) {
    case "connect":
      return 0;
    case "check":
      return 0.04;
    case "code":
      return 0.08 + 0.62 * part;
    case "records":
      return 0.7 + 0.22 * part;
    case "open":
      return 0.95;
  }
}

export interface NewVmStep {
  provider: string;
  /** Such as `16 CPUs, 32 GB`. */
  size: string;
  /** The step in progress, or `null` once the VM is ready. */
  step: VmStep | null;
  detail?: string;
}

/** The creation of a VM, and then the move to it. */
export function vmSteps(
  vm: NewVmStep,
  move: ProjectMove | null,
  place: string | null,
): ShownMoveStep[] {
  const now = vm.step ? VM_STEPS.indexOf(vm.step) : VM_STEPS.length;
  const rest: ProjectMove = move ?? { project: "", to: "", step: "connect", waits: false };
  // A VM with no project ends with its settings.
  const later = (place === null ? [] : stepsOf(rest, place))
    // The check came first, and the VM is connected.
    .filter((step) => step.key !== "connect" && step.key !== "check")
    .map((step) => (vm.step ? { ...step, state: "wait" as const } : step));
  // The transfer has no bytes yet, and the author sees where it goes on.
  const starts = !vm.step && (rest.step === "connect" || rest.step === "check");
  if (starts && later.length > 0) later[0] = { ...later[0], state: rest.waits ? "away" : "now" };
  return [
    ...(place === null
      ? []
      : [{ key: "check", text: stepText("check", place), state: "done" as const }]),
    ...VM_STEPS.map((step, at) => ({
      key: step,
      text: vmStepText(step, vm.provider),
      state: stateOf(at, now),
      detail: step === "create" ? vm.size : at === now ? vm.detail : undefined,
    })),
    ...later,
  ];
}

/** A new VM takes the first part of the bar. */
export function vmShare(vm: NewVmStep, move: ProjectMove | null, isAlone = false): number {
  const made = vm.step ? { create: 0.12, set_up: 0.4, settings: 0.88 }[vm.step] : 1;
  return isAlone ? made : 0.4 * made + 0.6 * (move ? shareOf(move) : 0);
}

/** MPU-FR-QAXE. No state shows by colour alone: each one has its own word. */
const STATE_WORD = { done: "Done", now: "In progress", wait: "Waits", away: "No connection" };

export function MoveSteps({
  steps,
  share,
  children,
}: {
  steps: readonly ShownMoveStep[];
  /** The part that is done, from 0 to 1. */
  share: number;
  children?: ReactNode;
}) {
  const isAway = steps.some((step) => step.state === "away");
  const now = steps.find((step) => step.state === "now" || step.state === "away");
  return (
    <>
      <ol className="move-steps">
        {steps.map((step) => (
          <li key={step.key} data-state={step.state}>
            {step.state === "done" ? (
              <Icon.Check size={14} />
            ) : (
              <span className="move-dot" aria-hidden="true" />
            )}
            <span>{step.text}</span>
            <span className="sr-only">{STATE_WORD[step.state]}</span>
            {step.detail && <span className="move-steps__detail">{step.detail}</span>}
          </li>
        ))}
      </ol>
      <div
        className="move-bar"
        role="progressbar"
        aria-label="Progress of the move"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(share * 100)}
        data-away={isAway}
      >
        <span style={{ width: `${share * 100}%` }} />
      </div>
      <span className="sr-only" role="status">
        {now && `${now.text}: ${STATE_WORD[now.state]}`}
      </span>
      {children}
    </>
  );
}

/** MPU-FR-KVHF. */
export function MoveDifferences({
  differences,
  from,
  to,
}: {
  differences: readonly MoveDiverged[];
  from: string;
  to: string;
}) {
  return (
    <table className="move-differs">
      <thead>
        <tr>
          <th scope="col">What differs</th>
          <th scope="col">{placeTitle(from)}</th>
          <th scope="col">{placeTitle(to)}</th>
        </tr>
      </thead>
      <tbody>
        {differences.map((one) => {
          const { name, source, target } = differsText(one);
          return (
            <tr key={`${one.kind}:${one.name}`}>
              <th scope="row">{name}</th>
              <td>{source}</td>
              <td>{target}</td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}
