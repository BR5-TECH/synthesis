/** The words of the request tab (`RQT-request-tab.md`). */
import { describe, expect, it } from "vitest";
import { stateTone, stateWords } from "./rqtModel";

describe("the words of a request", () => {
  it.each([
    ["in_work", null, "Gerald works on it", null],
    ["failed", "slot_agent_unavailable", "Not finished: no agent is available to answer. Choose one in the Factory settings.", "danger"],
    ["failed", "cancelled", "Not finished: you stopped the answer.", "danger"],
    ["failed", "turn_lost", "Not finished: Synthesis closed two times during the answer.", "danger"],
    ["failed", "rate_limited", "Not finished: Gerald could not answer. The discussion says why.", "danger"],
    ["needs_answers", null, "Has questions", "accent"],
    ["waits_for_go", null, "Waits for your Go", "accent"],
    ["planned", null, "Planned", null],
    ["done", null, "Done", "ok"],
    ["declined", null, "Declined", null],
    ["answered", null, "Answered", null],
  ] as const)("RQT-FR-ZUXA: %s with %s", (state, failure, words, tone) => {
    expect(stateWords({ state, failure }, "Gerald")).toBe(words);
    expect(stateTone(state)).toBe(tone);
  });
});
