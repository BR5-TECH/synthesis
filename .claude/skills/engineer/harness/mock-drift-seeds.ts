/** The differences of `mock-drift.ts`, for UI auditing only. */
type Item = Record<string, any>;
const ago = (min: number) => new Date(Date.now() - min * 60_000).toISOString();
export const HLD = "flows/payments-hld.md";

const said = (level: string, path: string | null, line: number | null, ref: string | null, quote: string | null) => ({ level, path, line, ref, quote });
const edit = (old: string, next: string, heading: string | null = null) => ({ path: HLD, heading, old, new: next });
const answer = (label: string, consequence: string, edits: Item[] = [], work: string | null = null) => ({ label, consequence, edits, work });

let made = 0;
function difference(kind: string, statement: string, over: Item = {}): Item {
  made += 1;
  return {
    id: `dc1-${made}`,
    kind,
    gap: null,
    behaviors: [],
    rewriting: false,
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
const promise = (statement: string, reason: string, best = "design", gap: string | null = null) => difference("missing_work", statement, { gap, recommended: { answer: best, reason } });

/** DRF-FR-WNQE: the behaviors of one part that no test proves. */
const BEHAVIORS = [
  ["A refund after 60 days is refused.", "CAP-FR-31", "A refund that starts more than 60 days after the payment is refused with `too_late`."],
  ["Two refunds of one payment never give back more than it.", "CAP-FR-33", "The sum of the refunds of one payment is at most its amount."],
  ["A refund with no reason is refused.", "CAP-FR-34", "Each refund has a reason."],
  ["A refund keeps the currency of the payment.", "CAP-FR-36", "A refund has the currency of its payment."],
  ["A refund of a closed account waits for the shop.", "CAP-FR-38", "The refund of a closed account is held until the shop names another one."],
];
const tests = (name: string, n: number) =>
  difference("missing_test", `${n} behaviors of ${name} have no test.`, {
    behaviors: BEHAVIORS.slice(0, n).map(([text, ref, quote]) => ({ text, ref, path: "specifications/CAP-card-capture.md", quote })),
    recommended: { answer: "design", reason: "A wrong amount costs a shop money, and nothing would show it." },
    answers: { design: answer("Add tests", "This makes one task.", [], `Test ${name}`), built: answer("Not needed", "A later check does not name them again.") },
  });

/** DRF-FR-TESQ. */
const small = (statement: string, best = "built", over: Item = {}) =>
  difference("small", statement, {
    sides: [
      said("hld", null, null, null, null),
      said("specification", "specifications/CAP-card-capture.md", 88, "CAP-FR-19", "The list shows the last 50 payments."),
      said("code", "src/payments/list.rs", 14, null, "const PAGE: usize = 40;"),
    ],
    answers: {
      design: answer("Correct the code", "The code follows the specification. This makes work for the plan.", [], "Correct the code"),
      built: answer("Correct the specification", "The text follows the code. Nothing changes for a user.", [], "Correct the specification"),
    },
    recommended: { answer: best, reason: "The number has no effect on a shop." },
    ...over,
  });

export const corrections = () => [
  small("The list of payments shows 40 rows, and the specification says 50."),
  small("The specification names the field reason_code, and the API has reason."),
  small("A test expects the old text of the message for a declined card.", "design", {
    sides: [
      said("hld", null, null, null, null),
      said("specification", "specifications/CAP-card-capture.md", 102, "CAP-FR-23", "A declined card shows `The bank declined this card.`"),
      said("test", "tests/declined_card.rs", 31, null, "assert_eq!(message, \"Card declined\");"),
    ],
    answers: { design: answer("Correct the test", "The test expects the text of the specification.", [], "Correct the test"), built: answer("Correct the specification", "The specification gets the old text of the message.", [], "Correct the specification") },
  }),
  small("The specification says that a retry waits 2 seconds, and the code waits 3."),
  small("The log of a refund has the level info, and the specification says debug.", "design"),
];

export const gaps = () => [
  promise("A shop gets a message when a payout fails.", "Three shops asked support for it.", "design", "closed"),
  promise("A refund shows in the ledger on the same day.", "The accounts of a shop are wrong until the next day.", "design", "no_task"),
  promise("A shop can export its disputes.", "No shop asked for it, and the ledger has the same rows.", "built", "no_task"),
  tests("Refunds", 3),
];

/** The area `design`: features and specifications, and no code. */
export const design = () => [
  difference("old_text", "A payout is final when the bank confirms it.", {
    decision: { name: "Bank confirmations", commit: "a1b2c3d", at: ago(9000) },
    sides: [said("hld", HLD, 12, "PAY-1", "A payout is final when it is sent."), said("specification", "specifications/CAP-card-capture.md", 21, "CAP-FR-04", "A payout is final when the bank confirms it.")],
    answers: { design: answer("Keep the HLD", "The specification goes back.", [], "Go back"), built: answer("Update the HLD", "The text follows your decision.", [edit("A payout is final when it is sent.", "A payout is final when the bank confirms it.")]) },
    recommended: { answer: "built", reason: "You decided it later." },
  }),
  difference("missing_work", "A shop can pause its payouts.", {
    gap: "closed",
    sides: [said("feature", null, null, "f1", "Scenario: a shop pauses its payouts\n  Given a shop with a balance\n  When it pauses the payouts\n  Then no payout starts"), said("specification", null, null, null, null)],
    recommended: { answer: "design", reason: "The feature has a scenario for it, and no specification names it." },
    answers: { design: answer("Build it", "This makes one task.", [], "Build it"), built: answer("Drop it", "The scenario leaves the feature.", [], "Remove the scenario") },
  }),
  difference("your_call", "The feature says that a buyer sees the fee before the payment. The specification shows it after the payment.", {
    question: "When does a buyer see the fee?",
    sides: [
      said("hld", null, null, null, null),
      said("feature", null, null, "t2", "The buyer sees the fee before the payment."),
      said("specification", "specifications/CAP-card-capture.md", 64, "CAP-FR-14", "The receipt shows the fee."),
    ],
    answers: { design: answer("Before the payment", "The specification changes, and the form gets one more line. This makes one task.", [], "Show the fee first"), built: answer("After it, on the receipt", "The text of the task follows the specification.", [], "Change the text of the task") },
    recommended: { answer: "design", reason: "A buyer who sees the fee late cancels more often." },
  }),
];
export const ten = () => [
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
export const hundred = () =>
  Array.from({ length: 100 }, (_, i) => {
    const text = `${TOPICS[i % 10]} ${RULES[i % 6]}, as part ${i + 1} of the rules says.`;
    if (i < 63) {
      const edits = Array.from({ length: i === 0 ? 12 : (i % 4) + 1 }, (_, n) => edit(`${TOPICS[i % 10]} is final when it is sent, rule ${n + 1}.`, `${TOPICS[i % 10]} ${RULES[i % 6]}, rule ${n + 1}.`));
      return old(text, ["Bank confirmations", "Payout holds", "Negative balances", "Ledger days"][i % 4], edits, i % 9 === 4 ? "Adapt the report" : null);
    }
    if (i < 78) return promise(text, "Two open requests of shops ask for it.", i % 3 === 0 ? "built" : "design", i < 65 ? "closed" : "no_task");
    if (i < 80) return tests(TOPICS[i % 10].replace(/^An? |^The /, ""), i % 4 + 2);
    if (i < 88) return difference("your_call", text, { question: `Must ${TOPICS[i % 10].toLowerCase()} follow rule ${i + 1}?`, answers: { design: answer("Yes", "This makes one task.", [], text), built: answer("No", "The HLD follows the code.", [edit("Rule.", "No rule.")]) } });
    return small(text, i % 4 === 0 ? "design" : "built");
  });
