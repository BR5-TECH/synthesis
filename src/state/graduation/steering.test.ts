/**
 * The pure rules of the steer composer and the steering log
 * (`../../../specifications/ui/RSG-run-steering.md`).
 */
import { describe, expect, it } from "vitest";

import { makeRun } from "../../test/graduationFixtures";
import type { SteeringEntry } from "../../types";
import {
  firstLine,
  pendingModeWords,
  queuedSteeringOf,
  steeringCounterShows,
  steeringLength,
  steeringModeWords,
  steeringRefusalWords,
  steeringSendable,
  steeringStateWords,
  steeringTurnWords,
} from "./steering";

const entry = (id: string, state: SteeringEntry["state"]): SteeringEntry => ({
  id,
  text: id,
  mode: "after_step",
  state,
  turnKind: "work",
  pass: 1,
  submittedAt: "2026-12-18T10:00:00Z",
  deliveredAt: null,
});

describe("the composer rules (RSG-FR-SMOD)", () => {
  it("RSG-FR-SMOD: the length counts the characters of the trimmed text", () => {
    expect(steeringLength("  abc \n")).toBe(3);
    // One character outside the basic plane is one character, as the backend counts it.
    expect(steeringLength("😀")).toBe(1);
  });

  it("RSG-FR-SMOD: a blank text and a text past 8000 characters cannot be sent", () => {
    expect(steeringSendable("")).toBe(false);
    expect(steeringSendable(" \n\t ")).toBe(false);
    expect(steeringSendable("a")).toBe(true);
    expect(steeringSendable("a".repeat(8000))).toBe(true);
    expect(steeringSendable("a".repeat(8001))).toBe(false);
  });

  it("RSG-FR-SMOD: the counter shows once the text passes 7000 characters", () => {
    expect(steeringCounterShows("a".repeat(7000))).toBe(false);
    expect(steeringCounterShows("a".repeat(7001))).toBe(true);
  });
});

describe("the words (RSG-FR-PLXY, RSG-FR-FWUN, RSG-FR-ERBM)", () => {
  it("RSG-FR-PLXY: a refusal reads in words, and an unknown code is kept", () => {
    expect(steeringRefusalWords("no_live_turn")).toBe(
      "The turn ended before the message could be sent.",
    );
    expect(steeringRefusalWords("steering_unsupported")).toBe("This turn cannot take messages.");
    expect(steeringRefusalWords("something_else")).toContain("something_else");
  });

  it("RSG-FR-FWUN, RSG-FR-ERBM: modes, states, turns, and the first line read in words", () => {
    expect(pendingModeWords("after_step")).toBe("Queued after current step");
    expect(pendingModeWords("interrupt")).toBe("Queued to send now");
    expect(steeringModeWords("interrupt")).toBe("Send now");
    expect(steeringModeWords("after_step")).toBe("After current step");
    expect(steeringStateWords("delivered")).toBe("Delivered");
    expect(steeringStateWords("undelivered")).toBe("Not delivered");
    expect(steeringTurnWords({ turnKind: "merge_review", pass: 3 })).toBe("Review turn, pass 3");
    expect(firstLine("\n  one\ntwo")).toBe("one");
  });

  it("RSG-FR-FWUN: only queued entries wait, in submission order", () => {
    const run = makeRun("r1", "working", {
      steering: [entry("a", "queued"), entry("b", "delivered"), entry("c", "queued")],
    });
    expect(queuedSteeringOf(run).map((e) => e.id)).toEqual(["a", "c"]);
    expect(queuedSteeringOf(makeRun("r2", "working"))).toEqual([]);
  });
});
