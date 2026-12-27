/**
 * The Factory intake stand-in (FIN, RQT) for the browser harness: one request
 * from `claude`, in the thread `intake-1`.
 *
 * `?intake` puts the request in the decision inbox with two questions that wait.
 * After the answers, Gerald proposes one fix as a package. `?intake=go` starts
 * there, and the Go makes the work. `?intake=work` shows the approved work.
 * `&intakeLong` gives the request a long title, long links, and long names.
 * `window.__intakeSourceAnswers()` answers the questions as `claude`. With no
 * flag nothing changes.
 */
import { NOT_HANDLED } from "./mock-github-polling";

type Item = Record<string, any>;

const REQUEST_ID = "rq-1";
const THREAD_ID = "intake-1";
const AT = new Date(Date.now() - 12 * 60_000).toISOString();
const GERALD = { kind: "agent", agentId: "gerald", handle: "Gerald" };
const CLAUDE = { kind: "agent", agentId: "external:c1", handle: "claude", title: "External agent" };
const ME = { kind: "human", login: "you", displayName: "You" };

const mode = new URLSearchParams(location.search).get("intake");
let state = mode === null ? "off" : mode === "go" ? "waits_for_go" : mode === "work" ? "planned" : "needs_answers";
const now = () => new Date().toISOString();
const long = new URLSearchParams(location.search).has("intakeLong");
const TITLE = long
  ? "Send one chargeback alert for each channel to each merchant, also when the retry job of the payment provider runs again after a failed_delivery_of_the_first_message_in_the_night_window"
  : "Send one chargeback alert";
const DEFECT = long
  ? "A chargeback sends two alerts to the merchant when the retry job runs again after the_first_message_was_delivered_but_not_recorded_by_the_provider"
  : "A chargeback sends two alerts";
const LINKS = long
  ? [`https://tickets.example.com/projects/payments/boards/12/tickets/${"chargeback-alert-".repeat(12)}412?view=full&filter=${"x".repeat(80)}`, `docs/${"deep/".repeat(30)}alerts.md`]
  : ["https://example.com/tickets/412", "docs/alerts.md"];

const TEXT = [
  "A merchant gets **two emails** for one chargeback. It started after the retry job was added.",
  "",
  "How to see that it works: one chargeback gives one email, also when the job runs again.",
  "",
  "### What the code shows",
  "",
  "- `alerts/send.ts` keeps no record of what it sent.",
  "- I did not check the push channel.",
  ...(long
    ? ["", "```", `const key = ${"merchantId + chargebackId + channel + ".repeat(8)}day;`, "```", "", "| file | what it does |", "| --- | --- |", `| ${"alerts/providers/".repeat(8)}send.ts | sends |`, "", ...Array.from({ length: 12 }, (_, i) => `Paragraph ${i + 1}. The retry job reads each alert that has no answer of the provider and sends it again.\n`)]
    : []),
].join("\n");

const thread: Item = {
  id: THREAD_ID,
  target: { kind: "factory", surface: "intake", subject: REQUEST_ID },
  fragmentTarget: null,
  comments: [
    { id: "in-1", author: CLAUDE, body: `**${TITLE}**\n\n${TEXT}\n\nLinks:\n\n${LINKS.map((l) => `- ${l}`).join("\n")}`, quotes: [], attachments: [], createdAt: AT },
  ],
  resolved: false,
  createdAt: AT,
  updatedAt: AT,
};

const say = (author: Item, body: string, attachments: Item[] = []) => {
  thread.comments = [...thread.comments, { id: `in-${thread.comments.length + 1}`, author, body, quotes: [], attachments, createdAt: now() }];
  thread.updatedAt = now();
};

const SET = {
  setId: "in-set-1",
  discussionId: THREAD_ID,
  askedBy: GERALD,
  askedAt: AT,
  questions: [
    {
      position: 1,
      text: "Is the rule for email alone, or for each channel?",
      options: [
        { position: 1, value: "Each channel", description: "Recommended. One rule for email and push. It is a little more work." },
        { position: 2, value: "Email alone", description: "The smallest fix. A push can still come two times." },
      ],
    },
    {
      position: 2,
      text: "What happens to an alert that failed?",
      options: [
        { position: 1, value: "Try again for one day", description: "Recommended. The merchant gets it late and one time." },
        { position: 2, value: "Give up", description: "Simple. The merchant can miss a deadline." },
      ],
    },
  ],
};

const row = (key: string, kind: string, fields: Item) => ({ key, kind, fields, state: "waiting", blockedBy: null, error: null, result: null });
const proposal: Item = {
  id: "pp-intake-1",
  discussionId: THREAD_ID,
  owner: { target: thread.target },
  source: "file",
  commentId: "",
  createdAt: AT,
  rows: [
    row("bug", "create_issue", { title: DEFECT, type: "Defect", milestone: { number: "m1", title: "Beta" }, labels: [], body: "One chargeback gives two emails.", hld: ["PAY-6"] }),
    row("fix", "new_draft", { name: "Send each alert one time", body: "Each chargeback sends one alert for each channel.\n\nA failed alert is tried again for one day.", parentRow: "bug" }),
  ],
};

const decisions: Item[] = [];
/** CTL-FR-JIAA: the answers of the author are one decision, about no item. */
export const intakeDecisions = (): Item[] => decisions;
/** The row of the thread in the Comments panel. */
export const intakeDiscussions = (): Item[] => (state === "off" ? [] : [{ discussion: structuredClone(thread), ownerUnavailable: false }]);

const setGone = () => (window as any).__fireBusEvent?.("discussion-question-set-changed", { discussionId: THREAD_ID, threadId: THREAD_ID, set: null });

/** The answers of the author, or of the source where it was the first one. */
function takeAnswers(by: Item, answers: Item[]) {
  SET.questions.forEach((q, i) => {
    say(GERALD, `${q.text}\n\n${q.options.map((o) => `${o.position}. ${o.value}`).join("\n")}`);
    say(by, answers[i].ownAnswer ? `**Own answer:** ${answers[i].ownAnswer}` : `**Selected option:** ${answers[i].optionValue}`);
  });
  state = "in_work";
  if (by === ME) {
    const words = `You answered: ${answers.map((a) => a.ownAnswer ?? a.optionValue).join("; ")}`;
    decisions.push({ id: "in-dec-1", at: now(), kind: "answer", outcome: "done", subject: { kind: "project", ref: null, name: "" }, words, discussionId: THREAD_ID, commentId: "in-2" });
    queueMicrotask(() => (window as any).__fireBusEvent?.("conversation-timeline-changed", {}));
  }
  fire();
  queueMicrotask(setGone);
  setTimeout(() => {
    propose();
    fire();
  }, 1500);
}
(window as any).__intakeSourceAnswers = () => takeAnswers(CLAUDE, SET.questions.map((q) => ({ optionValue: q.options[1].value })));

function propose() {
  state = "waits_for_go";
  say(GERALD, "I propose one fix for each channel. I assume that the history of old alerts stays as it is. You give the Go.", [{ kind: "mapPlanProposal", proposalId: proposal.id }]);
  proposal.commentId = thread.comments[thread.comments.length - 1].id;
}
if (state === "waits_for_go" || state === "planned") propose();
if (mode === "work") state = "planned";

function fire() {
  queueMicrotask(() => {
    const bus = (window as any).__fireBusEvent;
    bus?.("discussion-changed", structuredClone(thread));
    bus?.("intake-changed", { requestId: REQUEST_ID });
    bus?.("factory-inbox-changed", { count: 0 });
  });
}

const view = () => ({
  id: REQUEST_ID,
  title: TITLE,
  text: TEXT,
  links: LINKS,
  source: { kind: "external_agent", connectionId: "c1", name: "claude" },
  createdAt: AT,
  discussionId: THREAD_ID,
  state,
  failure: null,
  questions: [],
  proposed: [],
  work:
    state === "planned"
      ? [
          { kind: "defect", id: "t1", title: DEFECT, status: "awaiting_merge", pullRequest: { url: "https://github.com/acme/payments/pull/88", state: "open" } },
          { kind: "change", id: "d-9", title: "Write one log line for each alert", status: "no_task", pullRequest: null },
        ]
      : [],
  messages: [],
});

/** DIB-FR-HYGC, DIB-FR-LREH: the rows of the inbox that come from the request. */
export function intakeInbox(): Item[] {
  const base = { group: "approvals", itemId: null, itemIds: [], featureIds: [], runId: null, askedBy: null, waitingCount: 0, since: AT, from: "claude" };
  if (state === "needs_answers") {
    return [{ ...base, id: `request_question:${REQUEST_ID}`, kind: "request_question", title: view().title, proposalRef: null, request: { id: REQUEST_ID, discussionId: THREAD_ID, questions: 2 } }];
  }
  if (state !== "waits_for_go") return [];
  const scope = { kind: "package", discussionId: THREAD_ID, proposalId: proposal.id, rowKey: "bug" };
  return [
    {
      ...base,
      id: `go:package:${proposal.id}:bug`,
      kind: "go",
      title: DEFECT,
      featureIds: ["PAY-6"],
      proposalRef: { kind: "plan", id: proposal.id },
      go: { scope, approves: [], starts: [], withoutTask: 0, makes: "defect" },
    },
  ];
}

export function intakeInvoke(cmd: string, a: Item): unknown {
  if (state === "off") return NOT_HANDLED;
  const ours = a.discussionId === THREAD_ID;
  switch (cmd) {
    case "get_intake_request":
      if (a.requestId !== REQUEST_ID) return Promise.reject({ code: "unknown_request", message: "No request has this id." });
      return view();
    case "list_discussions":
      return a.target?.surface === "intake" ? [structuredClone(thread)] : NOT_HANDLED;
    case "open_factory_discussion":
      return a.target?.surface === "intake" ? structuredClone(thread) : NOT_HANDLED;
    case "read_discussion":
      return ours ? structuredClone(thread) : NOT_HANDLED;
    case "add_comment":
      if (!ours) return NOT_HANDLED;
      say(ME, String(a.body ?? ""));
      fire();
      return structuredClone(thread);
    case "read_discussion_question_set":
      if (!ours) return NOT_HANDLED;
      return state === "needs_answers" ? structuredClone(SET) : null;
    case "submit_discussion_question_answers": {
      if (!ours) return NOT_HANDLED;
      takeAnswers(ME, a.answers);
      const finalAnswerCommentId = thread.comments[thread.comments.length - 1].id;
      return { discussion: structuredClone(thread), finalAnswerCommentId };
    }
    case "list_map_plan_proposals":
      return ours ? [structuredClone(proposal)] : NOT_HANDLED;
    case "preview_factory_go":
      if (a.scope?.kind !== "package" || a.scope.discussionId !== THREAD_ID) return NOT_HANDLED;
      return {
        scope: a.scope,
        planRevision: "rev-1",
        makes: "defect",
        seen: [{ id: "bug", fingerprint: "1" }],
        approves: ["bug"],
        creates: [],
        startsNow: ["bug"],
        waits: [],
        leftOut: [],
        overlaps: [],
        mergeRule: "ask",
        levelBefore: "step",
      };
    case "go_factory":
      if (a.scope?.kind !== "package" || a.scope.discussionId !== THREAD_ID) return NOT_HANDLED;
      state = "planned";
      decisions.push({ id: "in-dec-2", at: now(), kind: "go", outcome: "done", subject: { kind: "item", ref: "t1", name: DEFECT }, words: `You gave the Go for ${DEFECT}`, inboxId: a.decidedAt?.inboxId ?? null, discussionId: a.decidedAt?.discussionId ?? null, commentId: null });
      queueMicrotask(() => (window as any).__fireBusEvent?.("conversation-timeline-changed", {}));
      proposal.rows.forEach((r: Item) => (r.state = "accepted"));
      fire();
      queueMicrotask(() => (window as any).__fireBusEvent?.("map-plan-proposals-changed", { discussionId: THREAD_ID, proposal: structuredClone(proposal) }));
      return { complete: true, step: null, error: null, statusError: null, state: null };
    default:
      return NOT_HANDLED;
  }
}
