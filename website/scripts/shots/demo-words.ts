/**
 * The words of the harness, and what the site shows for them (DOC-FR-XAQB). A
 * pair works in both directions: an answer shows the second text, and an argument
 * gets the first text again, so a name that is also an address still works.
 */
export const WORDS: [string, string][] = [
  ["raver119", "mia"],
  ["Demo Author", "Mia"],
  ["Kira Volkova", "Mia"],
  ["kira@example.com", "mia@example.com"],
  ["Mara Quinn", "Leo"],
  ["mara@example.com", "leo@example.com"],
  ["/Users/demo", "/Users/mia"],
  ["acme/platform", "acme/payments"],
  ["acme/acme-app", "acme/payments"],
  ["acme/api", "acme/payments"],

  // The specifications.
  ["specifications/ui", "specifications/checkout"],
  ["specifications/core", "specifications/platform"],
  ["LIB-library", "CAP-card-capture"],
  ["EDT-editor", "REF-refunds"],
  ["FID-fidelity", "PAY-payouts"],
  ["DIA-diagrams", "RET-vault-retries"],
  ["GHK-gherkin", "FRD-fraud-rules"],
  ["DRP-tasks-panel", "RCP-receipts"],
  ["CHG-changes", "DSP-disputes"],
  ["MKP-markup", "CUR-currencies"],
  ["PST-project-storage", "LED-ledger"],
  ["LIB-FR-", "CAP-FR-"],

  // The tasks.
  ["Mirror selection", "Refunds in parts"],
  ["Release build matrix", "Refund emails"],
  ["Icon button sizing", "Save a card"],
  ["Invoice line rounding rules for multi-currency accounts", "Rounding of currencies"],
  ["Worktree cleanup command", "Tokenize the card"],
  ["Empty bullets", "Payout schedule by country"],
  ["Comments export", "Card form errors"],
  ["NAW-new-artifact", "Save a card"],
  ["Release pipeline overhaul", "Card capture"],
  ["Search ranking rules", "Dispute deadlines"],
  ["Stale branch pruning", "Receipt by email"],

  ["3DS challenge for cards that the issuer flags as high risk", "3-D Secure challenge"],

  // The work streams and the branches.
  ["feature/new-artifact-window", "feature/partial-refunds"],
  ["registry-migration", "card-capture"],
  ["session-refresh", "refund-api"],
  ["editor-work", "refunds"],
  ["docs-refresh", "payouts"],
  ["bounds-work", "fraud-rules"],
  ["spec-split", "receipts"],
  ["auth-rework", "refund-api"],

  // The runs of the timeline (mock-run-timeline.ts).
  ["Refresh a session with a question", "Refund window"],
  ["Refresh a session, completed", "Receipt of a refund"],
  ["Refresh a session without a new sign-in, and keep its scope.", "Accept an amount in the refund API, and keep the currency of the payment."],
  ["Refresh a session", "Refund API"],
  ["src/session/refresh.rs", "src/refunds/create.ts"],
  ["src/session/validate.rs", "src/refunds/validate.ts"],
  ["src/session/store.rs", "src/refunds/store.ts"],
  ["src/http/errors.rs", "src/http/errors.ts"],
  ["tests/session_refresh.rs", "tests/refunds.test.ts"],
  ["SES-sessions", "REF-refund-api"],
  ["An expired token still opens a session when the clock of the server is behind.", "A refund can be larger than the payment when the currency has no cents."],
  ["Compare against the issue time, not the local clock.", "Compare the amounts in the smallest unit of the currency."],
  ["The refresh path drops the scope of the first token.", "The refund does not keep the currency of the payment."],
  ["Carry the scope into the new token.", "Take the currency from the payment."],
  ["The error text names the wrong header.", "The error text names the wrong field."],
  ["Name `Authorization`.", "Name `amount`."],
  ["Two refreshes at the same time give two valid tokens.", "Two refunds at the same time can be more than the payment."],
  ["Take the session lock before the exchange.", "Reserve the amount before the call to the bank."],
  ["The refresh works, but an expired token can still open a session.", "The refund works, but it can still be larger than the payment."],
  ["Settle the three findings. Start with R1.1, because it is a security defect.", "Settle the three findings. Start with R1.1, because it can lose money."],
  ["The scope and the text are right now. The clock check is still wrong for a token with no issue time.", "The currency and the text are right now. The amount check is still wrong for a currency with no cents."],
  ["A token without an issue time still passes.", "A refund in yen still passes."],
  ["Read the session code", "Read the refund code"],
  ["Add the refresh exchange", "Add the amount to the API"],
  ["Test the exchange", "Test a refund in parts"],
  ["Compare against the issue time", "Compare in the smallest unit"],
  ["Carry the scope into the new token", "Keep the currency of the payment"],
  ["Name the right header", "Name the right field"],
  ["Refuse a token with no issue time", "Refuse a refund that is too large in yen"],
  ["Take the lock before the exchange", "Lock the payment before the refund"],
  ["Drop the sleep from the test", "Remove the wait from the test"],
  ["Document the lock", "Describe the lock"],
  ["Give each session one refresh queue, because the lock is held across a network call", "Reserve the amount before the call to the bank"],
  ["Move the lock to the store", "Lock the payment in the store"],
  ["Prove two refreshes at the same time", "Prove two refunds at the same time"],
  ["Reading the refresh path", "Reading the refund path"],
  ["Writing the refresh queue", "Writing the reservation"],
  ["The lock is held across a network call, so one queue for each session replaces it.", "A lock would wait for the bank, so a reservation of the amount replaces it."],
  ["The queue drains in order. Next is the timeout of a waiting refresh.", "The reservation works. Next: free the amount when the bank rejects the refund."],
  ["The specification does not say what happens to a token that was issued before the upgrade.", "The specification names 60 days, but it does not say from which date they count."],
  ["The **Create a PR** window writes the description.", "A shop can give back a part of a payment."],
  ["The `main` branch asks before a write.", "Each refund reserves its amount before the call to the bank."],
  ["Where does the velocity window live?", "Which limit applies to a new card?"],
  ["The review asked for atomic writes of the velocity window. The change request says durable, but not where.", "The task names one limit for each card. It does not say if a new card has the same limit."],
  ["One JSON file for each project", "Three tries in one hour"],
  ["Replaced atomically through FsAccess.", "A stolen card is stopped early. A shopper who types a wrong number must wait."],
  ["The SQLite store next to the run queue", "The same limit as each other card"],
  ["One transaction keeps both in step.", "One rule for all cards. A stolen card gets ten tries."],
  ["What must a session with an old token do?", "From which date do the 60 days for a refund count?"],
  ["Ask for a new sign-in", "The day of the payment"],
  ["Each old session ends at the upgrade.", "The shop and the shopper know this date. An order that ships late has less time for a refund."],
  ["Keep it until it expires", "The day of the delivery"],
  ["Old sessions run out in 24 hours.", "Each order has the same time for a refund. The payment service must learn the date of the delivery."],
  // The drift check (mock-drift.ts).
  ["Is the HLD still true about how work is merged? And look at trust and agents too. Leave voice out.", "Is the HLD still true about refunds? And look at payouts too. Leave the fraud rules out."],
  ["Compare how work is merged, trust, and agents with the HLD. Leave voice out.", "Compare refunds and payouts with the HLD. Leave the fraud rules out."],
  ["Work reaches the target branch by pull request.", "A shop can refund a part of a payment."],
  ["Pull request at the end of a run", "Refunds in parts"],
  ["After a ready review, the author selects a merge commit or uncommitted changes in the base worktree.", "A shop can refund a payment one time, and only the full amount."],
  ["After a ready review, the pull request of the stream takes the work to the target branch.", "A shop can refund a payment in parts, up to the full amount."],
  ["A stream is removed after its pull request merges.", "A buyer has 60 days to ask for a refund."],
  ["A finished change is archived before the push.", "Each refund sends an email to the buyer."],
  ["Archive in the pull request", "Email for each refund"],
  ["Runs on executors", "Payouts by country"],
  ["Runs can work on other computers.", "Each country has its own payout day."],
  ["The delivery line stands inside the Dashboard.", "The receipt shows the taxes in one line."],
  ["Dashboard with Gerald", "Taxes on the receipt"],
  ["May Synthesis start a repair run without you?", "May a refund go out without a reason?"],
  ["The HLD says that only you start runs. After a failed archive, Synthesis starts one on its own.", "The HLD says that each refund has a reason. The API accepts a refund with none."],
  ["No, only I start runs", "No, a shop must give a reason"],
  ["A failed archive waits until you see it. This makes one task, which removes the automatic start.", "The API refuses a refund with no reason. This makes one task, which changes the API and the form."],
  ["Yes, for a repair", "Yes, the reason can stay empty"],
  ["A failed archive repairs itself while you are away. It uses tokens, and you still review the result. The HLD gets this exception.", "A shop refunds faster, and some refunds have no explanation. The HLD says that the reason is optional."],
  ["The run changes only its own stream, and nothing merges without you.", "Most shops leave the field empty today, and support does not use it."],
  ["Only the author starts the run.", "Each refund has a reason that the buyer can read."],
  ["For a repair cause, the notice also starts a repair run.", "The field `reason` of a refund is optional."],
  ["if cause.is_repair() {\n    start_repair_run(&stream)?;\n}", "reason?: string;"],
  ["src/openspec/archive.rs", "src/refunds/create.ts"],
];

const replaceAll = (text: string, from: 0 | 1) =>
  WORDS.reduce((held, pair) => held.replaceAll(pair[from], pair[1 - from]), text);

function each(value: unknown, change: (text: string) => string): unknown {
  if (typeof value === "string") return change(value);
  if (Array.isArray(value)) return value.map((item) => each(item, change));
  if (value && typeof value === "object" && Object.getPrototypeOf(value) === Object.prototype) {
    return Object.fromEntries(Object.entries(value).map(([key, item]) => [change(key), each(item, change)]));
  }
  return value;
}

/** What the site shows for an answer of the harness. */
export const shown = (value: unknown) => each(value, (text) => replaceAll(text, 0));
/** What the harness knows for an argument of the application. */
export const known = (value: unknown) => each(value, (text) => replaceAll(text, 1));
