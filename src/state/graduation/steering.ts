/**
 * The rules of the steer composer and the steering log
 * (`../../../specifications/ui/RSG-run-steering.md`).
 *
 * Pure: everything here is read from the text in the field or from the run
 * as the backend reports it.
 */

import type {
  GraduationRun,
  SteeringEntry,
  SteeringMode,
  SteeringState,
} from "../../types/graduation";
import { turnStageWord } from "./liveTurn";

/** RST-FR-MWAE / RSG-FR-SMOD: the most characters a message can hold. */
export const STEERING_TEXT_LIMIT = 8000;

/** RSG-FR-SMOD: the length after which the counter shows. */
export const STEERING_COUNTER_FROM = 7000;

/**
 * RSG-FR-SMOD: the length of a message as the backend counts it: the
 * characters of the trimmed text, not its UTF-16 units.
 */
export function steeringLength(text: string): number {
  return Array.from(text.trim()).length;
}

/** RSG-FR-SMOD: whether the text can be sent. */
export function steeringSendable(text: string): boolean {
  const length = steeringLength(text);
  return length > 0 && length <= STEERING_TEXT_LIMIT;
}

/** RSG-FR-SMOD: whether the counter shows for the text. */
export function steeringCounterShows(text: string): boolean {
  return steeringLength(text) > STEERING_COUNTER_FROM;
}

/** RSG-FR-PLXY: the words of a refused send or a refused withdrawal. */
export function steeringRefusalWords(error: string): string {
  const code = error.split(":")[0].trim();
  switch (code) {
    case "no_live_turn":
      return "The turn ended before the message could be sent.";
    case "steering_unsupported":
      return "This turn cannot take messages.";
    case "text_empty":
      return "Write a message before you send it.";
    case "text_too_long":
      return `The message is longer than ${STEERING_TEXT_LIMIT} characters.`;
    case "run_not_found":
      return "This run no longer exists.";
    case "not_queued":
      return "This message was already sent or ended, so it cannot be withdrawn.";
    case "not_found":
      return "This message is no longer in the run's steering log.";
    default:
      return `The message could not be sent: ${error}`;
  }
}

/** RSG-FR-ERBM: a mode in words. */
export function steeringModeWords(mode: SteeringMode | string): string {
  switch (mode) {
    case "interrupt":
      return "Send now";
    case "after_step":
      return "After current step";
    default:
      return String(mode).replace(/_/g, " ");
  }
}

/** RSG-FR-FWUN: the words of a pending row's mode. */
export function pendingModeWords(mode: SteeringMode | string): string {
  return mode === "after_step" ? "Queued after current step" : "Queued to send now";
}

/** RSG-FR-ERBM: a state in words. */
export function steeringStateWords(state: SteeringState | string): string {
  switch (state) {
    case "queued":
      return "Queued";
    case "delivered":
      return "Delivered";
    case "withdrawn":
      return "Withdrawn";
    case "undelivered":
      return "Not delivered";
    default:
      return String(state).replace(/_/g, " ");
  }
}

/** RSG-FR-ERBM: the turn and the pass an entry was given to, in words. */
export function steeringTurnWords(entry: Pick<SteeringEntry, "turnKind" | "pass">): string {
  return `${turnStageWord(entry.turnKind)} turn, pass ${entry.pass}`;
}

/** RSG-FR-FWUN: the first line of a text, trimmed. */
export function firstLine(text: string): string {
  return text.trim().split(/\r?\n/)[0] ?? "";
}

/** RSG-FR-ERBM: the steering log of a run, in the order it was written. */
export function steeringLogOf(run: GraduationRun): SteeringEntry[] {
  return run.steering ?? [];
}

/** RSG-FR-FWUN: the entries that wait for delivery, in submission order. */
export function queuedSteeringOf(run: GraduationRun): SteeringEntry[] {
  return steeringLogOf(run).filter((entry) => entry.state === "queued");
}
