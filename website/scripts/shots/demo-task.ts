/** The task "Refunds in parts", its discussion, and the question about "Refund emails". */

const HOUR = 3_600_000;
export const ago = (hours: number) => new Date(Date.now() - hours * HOUR).toISOString();

export const MIA = { kind: "human", login: "mia", displayName: "Mia", email: "mia@example.com" };
export const GERALD = { kind: "agent", agentId: "gerald", handle: "Gerald", model: "claude-opus-5", title: "Project lead" };

const LIMIT = "The sum of all refunds is at most the payment.";
const TOO_LARGE = "An amount that is too large is refused. The message names the amount that is left.";

export const REFUNDS = `# Refunds in parts

A shop can give back a part of a payment, for example for one item.

## Behavior

- A refund has an amount. With no amount, it gives back all that is left.
- ${LIMIT}
- A refund is possible for 60 days after the payment.

## Errors

- ${TOO_LARGE}

## Out of scope

- A refund to another card.
`;

const place = (text: string) => {
  const start = REFUNDS.indexOf(text);
  return { lead: "", trail: "", hint_start: start, hint_end: start + text.length };
};

export const HUNKS = [
  {
    id: "h-31",
    kind: "replace",
    revision: 0,
    note: "Two refunds at the same time cannot be more than the payment.",
    before: LIMIT,
    after:
      "Each refund first reserves its amount, so the sum of all refunds is at most the payment.",
    anchor: place(LIMIT),
  },
  {
    id: "h-32",
    kind: "add",
    revision: 0,
    note: "A refund that fails must not hold the amount.",
    after: "\n- When the bank rejects a refund, its amount is free again.",
    anchor: { lead: TOO_LARGE, trail: "", hint_start: place(TOO_LARGE).hint_end, hint_end: place(TOO_LARGE).hint_end },
  },
];

const REASON =
  "Yes. Both refunds pass the check, and the shop gives back too much.\n\nI recommend that each refund reserves its amount first. The second refund then sees only what is left. I propose two edits for this.";

export const PROPOSAL = {
  id: "prop-3",
  draftId: "d-18",
  path: "Refunds in parts.md",
  agent: GERALD,
  rationale: REASON,
  threadId: "disc-refunds",
  commentId: "disc-refunds-c2",
  state: "pending",
  candidateEdited: false,
  legacy: false,
  hunkCount: 2,
  counts: { pending: 2, accepted: 0, rejected: 0, discussing: 0, withdrawn: 0 },
  ledger: HUNKS.map(({ id, kind }) => ({ id, kind, state: "pending", edited: false, revision: 0 })),
};

const comment = (id: string, author: unknown, body: string, hours: number, attachments: unknown[] = []) => ({
  id,
  author,
  body,
  quotes: [],
  attachments,
  createdAt: ago(hours),
});

const discussion = (id: string, taskId: string, comments: ReturnType<typeof comment>[]) => ({
  id,
  target: { kind: "draft", draftId: taskId },
  fragmentTarget: null,
  comments,
  resolved: false,
  createdAt: comments[0].createdAt,
  updatedAt: comments[comments.length - 1].createdAt,
});

export const REFUNDS_TALK = () =>
  discussion("disc-refunds", "d-18", [
    comment("disc-refunds-c01", MIA, "What must stay out of this task?", 1.2),
    comment(
      "disc-refunds-c02",
      GERALD,
      "A refund to another card. It needs its own checks against fraud, and no shop asked for it.",
      1.15,
    ),
    comment(
      "disc-refunds-c1",
      MIA,
      "Two people in one shop can refund the same payment at the same time. Is that a problem?",
      0.4,
    ),
    comment("disc-refunds-c2", GERALD, REASON, 0.35, [
      { kind: "proposal", proposalId: "prop-3", draftId: "d-18", path: "Refunds in parts.md" },
    ]),
  ]);

export const EMAILS = `# Refund emails

A shopper gets an email when the shop gives back money.

## Behavior

- The email names the order, the amount of the refund, and the amount that stays paid.
- The email is in the language of the order.
- A shop can turn the emails off.

## Out of scope

- Messages to a phone.
`;

export const EMAILS_TALK = () =>
  discussion("disc-emails", "d-20", [
    comment("disc-emails-c1", MIA, "Is something not clear before we implement this?", 0.2),
  ]);

export const EMAILS_QUESTIONS = () => ({
  setId: "qs-emails",
  threadId: "disc-emails",
  discussionId: "disc-emails",
  askedBy: GERALD,
  askedAt: ago(0.15),
  questions: [
    {
      position: 1,
      text: "When does the shopper get the email?",
      options: [
        {
          position: 1,
          value: "When the shop starts the refund",
          description: "The shopper knows at once. If the bank rejects the refund, a second email must say so.",
        },
        {
          position: 2,
          value: "When the bank accepts the refund",
          description: "One email for each refund, and it is always true. It can come some minutes later.",
        },
      ],
    },
    {
      position: 2,
      text: "Does the shop get a copy?",
      options: [
        { position: 1, value: "Yes", description: "The shop sees the same text as the shopper." },
        { position: 2, value: "No", description: "The shop sees the refund on the page of the order." },
      ],
    },
  ],
});
