import { describe, expect, it } from "vitest";

import { makeEscalation, makeRun } from "../../test/graduationFixtures";
import type { GraduationRun, GraduationRunState } from "../../types";
import {
  raiseEntry,
  raiseLevel,
  raiseStatement,
  raisesForRun,
  seedRaisedEntries,
} from "./escalations";
import {
  holdsOpenToolEscalation,
  liveUntilOf,
  minutesLeft,
  toolEscalationSentence,
} from "./liveEscalation";
import { conditionSentence } from "./stages";

const NOW = Date.parse("2026-09-06T09:20:00Z");
const IN_25_MIN = "2026-09-06T09:45:00Z";
const RAISED = "2026-09-06T09:16:00Z";

/** A run that holds a tool-form escalation, live where `liveUntil` is given. */
function toolRun(
  state: GraduationRunState = "working",
  liveUntil: string | null = IN_25_MIN,
): GraduationRun {
  return makeRun("r1", state, {
    escalation: makeEscalation({
      route: "tool",
      raisedAt: RAISED,
      ...(liveUntil ? { liveUntil } : {}),
    }),
  });
}

describe("an open tool-form escalation (GRU-FR-TWVA)", () => {
  it("GRU-FR-TWVA: a working or reviewing run with a tool-form escalation holds one", () => {
    expect(holdsOpenToolEscalation(toolRun("working"))).toBe(true);
    expect(holdsOpenToolEscalation(toolRun("reviewing"))).toBe(true);
    // GXD-FR-SDJY: the escalation stays open after its wait ends.
    expect(holdsOpenToolEscalation(toolRun("working", null))).toBe(true);
  });

  it("GRU-FR-TWVA: a run at rest, an envelope escalation, or no escalation holds none", () => {
    expect(holdsOpenToolEscalation(toolRun("awaiting_author"))).toBe(false);
    expect(holdsOpenToolEscalation(toolRun("proving"))).toBe(false);
    const envelope = makeRun("r1", "working", { escalation: makeEscalation() });
    expect(holdsOpenToolEscalation(envelope)).toBe(false);
    const result = makeRun("r1", "working", { escalation: makeEscalation({ route: "result" }) });
    expect(holdsOpenToolEscalation(result)).toBe(false);
    expect(holdsOpenToolEscalation(makeRun("r1", "working"))).toBe(false);
  });

  it("GXD-FR-QPXW: live_until is read only from an open tool-form escalation", () => {
    expect(liveUntilOf(toolRun("working"))).toBe(IN_25_MIN);
    expect(liveUntilOf(toolRun("working", null))).toBeNull();
    expect(liveUntilOf(toolRun("awaiting_author"))).toBeNull();
  });
});

describe("the minutes left (GRU-FR-APOD)", () => {
  it("GRU-FR-APOD: whole minutes, rounded up, and 0 once the instant passed", () => {
    expect(minutesLeft(IN_25_MIN, NOW)).toBe(25);
    expect(minutesLeft(IN_25_MIN, NOW + 1)).toBe(25);
    expect(minutesLeft(IN_25_MIN, NOW + 60_000)).toBe(24);
    expect(minutesLeft(IN_25_MIN, NOW + 24 * 60_000 + 59_000)).toBe(1);
    expect(minutesLeft(IN_25_MIN, NOW + 25 * 60_000)).toBe(0);
    expect(minutesLeft(IN_25_MIN, NOW + 40 * 60_000)).toBe(0);
  });

  it("GRU-FR-APOD: no instant, or one that cannot be read, gives no count", () => {
    expect(minutesLeft(null, NOW)).toBeNull();
    expect(minutesLeft(undefined, NOW)).toBeNull();
    expect(minutesLeft("", NOW)).toBeNull();
    expect(minutesLeft("not a time", NOW)).toBeNull();
  });
});

describe("the state sentence (GRU-FR-APOD)", () => {
  it("GRU-FR-APOD: a live wait says that the agent waits and the minutes left", () => {
    expect(toolEscalationSentence(toolRun("working"), NOW)).toBe(
      "The agent waits for your answer · 25 min left",
    );
    expect(conditionSentence(toolRun("reviewing"), null, false, NOW)).toBe(
      "The agent waits for your answer · 25 min left",
    );
  });

  it("GRU-FR-APOD: after live_until, or where it was cleared, the agent stops to wait", () => {
    expect(conditionSentence(toolRun("working"), null, false, NOW + 25 * 60_000)).toBe(
      "The agent stops to wait for your answer",
    );
    expect(conditionSentence(toolRun("working", null), null, false, NOW)).toBe(
      "The agent stops to wait for your answer",
    );
  });

  it("GRU-FR-APOD: any other run keeps the sentence of its state", () => {
    expect(toolEscalationSentence(makeRun("r1", "working"), NOW)).toBeNull();
    expect(conditionSentence(makeRun("r1", "working"), null, false, NOW)).toBe(
      "Working · pass 1 of 2",
    );
    expect(conditionSentence(toolRun("awaiting_author"), null, false, NOW)).toBe(
      "Waiting for your answer",
    );
  });

  it("GRU-FR-APOD, RSG-FR-GTLH: a permission that also waits is added to the sentence", () => {
    const run: GraduationRun = {
      ...toolRun("working"),
      pendingPermissions: [
        { id: "p1", title: "Run the tests", kind: "execute", paths: [], options: [], requestedAt: RAISED },
      ],
    };
    expect(conditionSentence(run, null, false, NOW)).toBe(
      "The agent waits for your answer · 25 min left · waiting for your permission",
    );
  });
});

describe("the raise of a live escalation (GRU-FR-YOJH)", () => {
  it("GRU-FR-YOJH: a run whose escalation becomes live raises at the level Warn", () => {
    const run = toolRun("working");
    expect(raisesForRun(run)).toBe(true);
    expect(raiseLevel(run)).toBe("Warn");
    expect(raiseLevel(toolRun("reviewing"))).toBe("Warn");
    // A working run with nothing to answer stays Info and does not raise.
    expect(raisesForRun(makeRun("r1", "working"))).toBe(false);
    expect(raiseLevel(makeRun("r1", "working"))).toBe("Info");
  });

  it("GRU-FR-YOJH: the raise body says that the agent waits for an answer", () => {
    expect(raiseStatement(toolRun("working"))).toBe("The agent of “Run r1” waits for your answer.");
    expect(raiseStatement(toolRun("working", null))).toBe("“Run r1” is waiting for your answer.");
  });

  it("GRU-FR-YOJH: the live wait, its end, and the rest that follows are one entry", () => {
    const live = raiseEntry(toolRun("working"));
    expect(raiseEntry(toolRun("working", null))).toBe(live);
    expect(raiseEntry(toolRun("awaiting_author", null))).toBe(live);
    expect(raiseEntry(toolRun("reviewing"))).toBe(live);
  });

  it("GRU-FR-YOJH, GRU-FR-KWQX: a later escalation is a new entry", () => {
    const later = makeRun("r1", "working", {
      escalation: makeEscalation({ route: "tool", raisedAt: "2026-09-06T10:00:00Z", liveUntil: IN_25_MIN }),
    });
    expect(raiseEntry(later)).not.toBe(raiseEntry(toolRun("working")));
  });

  it("GRU-FR-BLSS: a rest on an envelope escalation keeps its own entry", () => {
    const envelope = makeRun("r1", "awaiting_author", {
      escalation: makeEscalation({ raisedAt: RAISED }),
    });
    expect(raiseEntry(envelope)).not.toBe(raiseEntry(toolRun("awaiting_author")));
  });

  it("GRU-FR-YOJH, GRU-FR-BLSS: a live escalation that is open when the project opens is no news", () => {
    const raised = new Map<string, string>();
    expect(seedRaisedEntries(raised, [toolRun("working")])).toBe(1);
    expect(raised.get("r1")).toBe(raiseEntry(toolRun("awaiting_author", null)));
  });
});
