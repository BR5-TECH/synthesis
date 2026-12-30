/** The lines that the application writes into a discussion for the agent alone. */
import { expect, it } from "vitest";

import contract from "../test/contracts/factoryEvent.json";
import type { Comment } from "../types";
import { factoryEventLines, isForAgentAlone, quietEventReason } from "./factoryEvent";

const by = (agentId: string, body: string) => ({ id: "c", author: { kind: "agent", agentId, handle: agentId }, body }) as unknown as Comment;

it.each<[string, Comment, boolean]>([
  ["the opening line", by("synthesis", `${contract.opening} the project.`), true],
  ["the line of a decided card", by("synthesis", `${contract.decided}\n\n- The author merged Card vault`), true],
  ["the end of a drift check", by("synthesis", `${contract.driftEnded}\n\n- The request was: is it true?`), true],
  ["the follow-up of a plan proposal", by("synthesis", `${contract.followUp} Accepted: #306. @Gerald, go on.`), true],
  ["the request to prepare one change again", by("synthesis", `#7 changed on GitHub. @Gerald, read this issue again ${contract.reprepareEnds[0]}`), true],
  ["the request to prepare changes again", by("synthesis", `#7 and #8 changed. @Gerald, read these issues again ${contract.reprepareEnds[1]}`), true],
  ["an event", by("synthesis", `${contract.lead}\n\n- The run stopped.`), false],
  ["the same words of another agent", by("gerald", `${contract.decided}`), false],
])("CMT-FR-QEVB, DSH-FR-CCGI, DCC-FR-BFIX, DRF-FR-HAVS: %s", (_name, comment, hidden) => {
  expect(isForAgentAlone(comment)).toBe(hidden);
});

it("FFL-FR-LJHT: the facts of an event, one for each line", () => {
  expect(factoryEventLines(by("synthesis", `${contract.lead}\n\n- One.\n- Two.`))).toEqual(["One.", "Two."]);
});

it("FFL-FR-DWCR: an event with nothing to do has its reason, and each other one has none", () => {
  const event = `${contract.lead}\n\n- One.`;
  expect(quietEventReason(by("synthesis", `${event}\n\n${contract.quiet}The queue goes on.`))).toBe("The queue goes on.");
  expect(quietEventReason(by("synthesis", event))).toBeNull();
  expect(quietEventReason(by("gerald", `${contract.quiet}I looked.`))).toBeNull();
});
