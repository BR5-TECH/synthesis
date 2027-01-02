/*
 * The Dashboard conversation stand-in, for UI auditing only: the discussion of
 * the surface `floor` in parts (CTL-FR-TXES), its topics (TPL), the timeline
 * and the decisions (CTL), the due reminders (PST-FR-12), and the facts of a
 * run (FOR-FR-OHEK).
 *
 * The seeded conversation ends more than 4 hours ago, so the Dashboard shows
 * its rest view. Flags:
 * - `?talkNow` ends it some minutes ago with two decision cards in it.
 * - `?talkQueue` answers a sent message with the work queue.
 * - `?talkEdits` (with `?hunkBlocks`) ends it with the edits of a document with a drawing.
 * - `?talkEmpty` has no message. Use it with `?factoryNone&deliveryNone` for a
 *   new project.
 * - `?talkLong` has 420 messages over a year.
 * - `?talkAgain` (with those) names the same edits in a second message.
 * - `?talkDocs` (with `?talkEdits&hunkBlocks`) adds a second document to those edits.
 * - `?talkPlan` ends it with a plan proposal (see `mock-plan-proposal.ts`).
 * - `?talkAsk` ends it with a question set of an open topic.
 * - `?talkNight` adds what the agent wrote in the night, with an event that needed nothing.
 *   Its dream shows with `localStorage["harness.memory"] = "1"`.
 * - `?talkLive` writes the answer of the next message piece by piece. A number is the
 *   time between two pieces in ms, `?talkLive=300`.
 * - `?drift` ends it with a drift check (see `mock-drift.ts`).
 * - `?talkRecord` ends it with many decisions between two messages (see `mock-record.ts`).
 * - `?talkFails` refuses to open the conversation one time.
 */
import { planComments, talksPlan } from "./mock-plan-proposal";
import { driftComments, onDriftPlan, talksDrift } from "./mock-drift";
import { diagramComments } from "./mock-diagrams";
import { reportComments } from "./mock-report";
import { recordComments, recordDecisions, recordTopics, talksRecord } from "./mock-record";
import { NOT_HANDLED } from "./mock-github-polling";
import { intakeDecisions } from "./mock-intake";

const flag = (name: string) => new URLSearchParams(location.search).has(name);
const MIN = 60_000;
const DAY = 86_400_000;
const start = Date.now();
const before = (ms: number) => new Date(start - ms).toISOString();

const GERALD = { kind: "agent", agentId: "builtin-default", handle: "Gerald", model: "opus-5", title: "" };
const SYNTHESIS = { ...GERALD, agentId: "synthesis", handle: "synthesis" };
const ME = { kind: "human", login: "" };

function fire(name: string, payload: unknown = {}) {
  queueMicrotask(() => (window as any).__fireBusEvent?.(name, payload));
}

let nextId = 1;
const say = (author: any, body: string, at: string, more: Record<string, any> = {}) => ({
  id: `fl-${nextId++}`,
  author,
  body,
  quotes: [],
  attachments: [],
  createdAt: at,
  ...more,
});

const topics: any[] = [
  {
    id: "tp-refunds",
    title: "Refunds in parts",
    state: "open",
    discussionId: "factory-floor-1",
    place: null,
    waitsFor: "4 edits wait",
    outcome: null,
    raised: [],
  },
  {
    id: "tp-retry",
    title: "How often do we retry the vault?",
    state: "open",
    discussionId: "factory-floor-1",
    place: null,
    waitsFor: "Card form needs it",
    outcome: null,
    raised: [{ at: before(DAY), reason: "Card form started" }],
  },
  ...recordTopics,
  { id: "tp-shops", title: "Fraud rules of other shops", state: "no_decision", discussionId: "factory-floor-1", place: null, waitsFor: null, outcome: null, raised: [] },
];

const last = talksDrift ? 45 * MIN : talksPlan || flag("talkNow") || flag("talkEdits") || flag("talkAsk") || talksRecord ? 6 * MIN : 17 * 60 * MIN;

function seed(): any[] {
  if (flag("talkEmpty")) return [say(SYNTHESIS, "This is the discussion of the project.", before(MIN))];
  const long: any[] = [];
  if (flag("talkLong")) {
    for (let i = 0; i < 400; i += 1) {
      const at = before((380 - i * 0.93) * DAY);
      long.push(
        i % 2 === 0
          ? say(ME, `Question ${i / 2 + 1}: what is next for the payments?`, at)
          : say(GERALD, `<spoken>Card capture.</spoken>\n\nCard capture comes first, because the form waits for it. This is answer ${(i + 1) / 2}.`, at),
      );
    }
  }
  return [
    ...long,
    say(ME, "How often should the card form retry the vault before it gives up?", before(5 * DAY)),
    say(
      GERALD,
      "<spoken>Two times is usual. We can leave it open.</spoken>\n\nTwo retries are usual, and then a message to the buyer. Nothing needs this now, so we can leave it open until the card form starts.",
      before(5 * DAY - 2 * MIN),
      { topicId: "tp-retry" },
    ),
    say(ME, "Which fraud rules do other shops use for new cards?", before(3 * DAY)),
    say(
      GERALD,
      "<spoken>Most limit the tries.</spoken>\n\nMost of them limit the number of tries for each card and for each address, and they ask for 3-D Secure above an amount.",
      before(3 * DAY - MIN),
      { topicId: "tp-shops" },
    ),
    say(SYNTHESIS, "An event of the Factory started this turn. The author did not write, and does not wait for an answer.\n\n- The run of Velocity check made no step for 15 minutes.", before(2 * DAY)),
    say(GERALD, "<spoken>I restarted it.</spoken>\n\nI restarted Velocity check. Its test server did not end.", before(2 * DAY - MIN)),
    say(ME, "Refunds must also work in parts, and up to 60 days after the payment. What does that change?", before(last + 9 * MIN + (talksRecord ? 300 * MIN : 0))),
    say(
      GERALD,
      "<spoken>It changes the API and the payout schedule.</spoken>\n\nIt changes two things: the refund API must accept an amount, and payouts must keep back a part for 60 days.",
      before(last + 8 * MIN + (talksRecord ? 300 * MIN : 0)),
      { topicId: "tp-refunds" },
    ),
    ...(flag("talkNow")
      ? [
          say(ME, "I have half an hour. What comes first?", before(last + 2 * MIN)),
          say(
            GERALD,
            "<spoken>The velocity question, then the merge.</spoken>\n\nThe velocity question, because the run stops soon. Then the merge, because Card form waits for it.",
            before(last),
            {
              topicId: "tp-first",
              attachments: [
                {
                  kind: "decisionCards",
                  items: [
                    { inboxId: "q:run-t7", title: "Which velocity window applies to a new card?" },
                    { inboxId: "m:t1", title: "Tokenize card numbers" },
                  ],
                },
              ],
            },
          ),
        ]
      : []),
    // What the agent did while the author was away, with an event that needed nothing.
    ...(flag("talkNight")
      ? [
          say(GERALD, "<spoken>I started it again.</spoken>\n\nThe run of **Card vault** stopped two times for one cause: the test database was not reachable. I started the same phase again, and it passed at 02:31.", before(6 * 60 * MIN), {
            facts: { usedMemory: ["m1", "m4", "gone"], usage: { input: 36_900, cachedInput: 35_800, output: 412 } },
          }),
          say(SYNTHESIS, "An event of the Factory started this turn. The author did not write, and does not wait for an answer.\n\n- Receipts merged.\n\nNothing to do: the next task starts by itself.", before(5 * 60 * MIN)),
          say(GERALD, "<spoken>It waits for you.</spoken>\n\n**Refund API** waits for you. It has two ways to round an amount, and the specification names none. I recommend to round down, because the shop never pays too much then.", before(4.5 * 60 * MIN), {
            facts: { usedMemory: ["m1"], usage: { input: 41_200, cachedInput: 40_100, output: 380 } },
          }),
        ]
      : []),
    ...(flag("talkEdits")
      ? [
          say(ME, "Please update the documents.", before(last + 2 * MIN)),
          say(GERALD, "<spoken>I changed the text and the drawing.</spoken>\n\nI changed the text, and the drawing with it, because a retry is a step now.", before(last), {
            topicId: "tp-refunds",
            attachments: [
              { kind: "promptProposal", proposalId: "hb-mermaid", artifactId: "specifications/ui/DIA-diagrams.md", path: "specifications/ui/DIA-diagrams.md" },
              ...(flag("talkDocs")
                ? [{ kind: "promptProposal", proposalId: "hb-calm", artifactId: "specifications/ui/CLM-calm-fence.md", path: "specifications/ui/CLM-calm-fence.md" }]
                : []),
            ],
          }),
        ]
      : []),
    ...(flag("talkAgain")
      ? [
          say(ME, "Can you show me the edit again?", before(last - MIN)),
          say(GERALD, "<spoken>Here it is.</spoken>\n\nHere it is. It waits for you.", before(last - 2 * MIN), {
            attachments: [{ kind: "decisionCards", items: [{ inboxId: "hld_hunk:hb-mermaid", title: "Edits in DIA-diagrams.md" }] }],
          }),
        ]
      : []),
    ...(flag("talkAsk")
      ? [
          say(GERALD, "<spoken>Card form starts now, and it needs one answer.</spoken>\n\nCard form starts now, and it needs the answer that we left open.", before(last), {
            topicId: "tp-retry",
          }),
        ]
      : []),
    ...recordComments(say, ME, GERALD),
    ...planComments(say, ME, GERALD),
    ...driftComments(say, ME, GERALD),
    ...(flag("diagrams") ? diagramComments("factory-floor-1", GERALD, before(last)) : []),
    ...(flag("report") ? reportComments("factory-floor-1", GERALD, before(last)) : []),
  ];
}

let questionSet: any = flag("talkAsk")
  ? {
      setId: "qs-retry",
      discussionId: "factory-floor-1",
      askedBy: GERALD,
      askedAt: before(last),
      context:
        "**Your request changes what a buyer sees when the vault is slow**\n\nToday the card form fails at the first timeout, and the HLD says so. A retry changes that rule.\n\n- Specifications: Card capture, Vault client\n- Plan: 1 open task, Card form",
      questions: [
        {
          position: 1,
          text: "How often does the card form retry the vault?",
          options: [
            { position: 1, value: "Two times", description: "Recommended: usual for a card form. The buyer waits 4 seconds at most." },
            { position: 2, value: "Never", description: "The buyer sees the message at once and can try again." },
          ],
        },
        {
          position: 2,
          text: "What does the buyer see during a retry?",
          options: [
            { position: 1, value: "A line with the count", description: "Recommended: the buyer knows that the form works." },
            { position: 2, value: "Nothing", description: "Less text, but a slow form looks broken." },
          ],
        },
      ],
    }
  : null;

const createdAt = before(16 * DAY);
const thread: any = {
  id: "factory-floor-1",
  target: { kind: "factory", surface: "floor", subject: null },
  fragmentTarget: null,
  comments: null,
  resolved: false,
  createdAt,
  updatedAt: createdAt,
};
const comments = (): any[] => (thread.comments ??= seed());

onDriftPlan(() => {
  comments().push(
    say(GERALD, "<spoken>The plan is ready.</spoken>\n\nTwo promises are left to build, and they are ready for your Go.", new Date().toISOString(), { attachments: [{ kind: "mapPlanProposal", proposalId: "pp-plan" }] }),
  );
  fire("discussion-changed", floorThread());
});

const WINDOW = 100;
/** CMS-FR-YEQF: the newest 100 comments, and the count of the earlier ones. */
export function floorThread(): any {
  const all = comments();
  const from = Math.max(0, all.length - WINDOW);
  return { ...structuredClone(thread), comments: structuredClone(all.slice(from)), earlierComments: from };
}

const decisions: any[] = flag("talkEmpty")
  ? []
  : [
      { id: "de-1", at: before(16 * DAY), kind: "edits", outcome: "done", subject: { kind: "file", ref: "flows/payments-hld.md", name: "payments-hld.md" }, words: "You accepted the first HLD in payments-hld.md" },
      { id: "de-2", at: before(8 * DAY), kind: "focus", outcome: "done", subject: { kind: "project", ref: null, name: "the goal" }, words: "You set the goal" },
      { id: "de-3", at: before(8 * DAY - 30 * MIN), kind: "go", outcome: "done", subject: { kind: "milestone", ref: "m1", name: "Beta" }, words: "You gave the Go for Beta" },
      { id: "de-4", at: before(4 * DAY), kind: "merge", outcome: "done", subject: { kind: "item", ref: "t3", name: "Card vault" }, words: "You merged Card vault" },
      { id: "de-5", at: before(2 * DAY + 40 * MIN), kind: "merge", outcome: "done", subject: { kind: "item", ref: "x2", name: "Card fingerprint" }, words: "You merged Card fingerprint" },
      ...recordDecisions,
    ];

const localDate = (iso: string) => {
  const d = new Date(iso);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
};

/** CTL-FR-GRPW: the group that the core gives. */
const groupOf = (d: any) => d.group ?? (d.subject.kind === "project" ? { key: `entry:${d.id}`, title: d.words } : { key: `work:${d.subject.name}`, title: d.subject.name });

/** CTL-FR-KKAR: the talks in the tabs of tasks, on a busy day. */
const threads = flag("talkEmpty")
  ? []
  : [
      { at: before(2 * DAY + 180 * MIN), key: "task:x2", title: "Card fingerprint", topics: ["Where the key is kept", "Length of the token"], decided: true },
      { at: before(2 * DAY + 120 * MIN), key: "task:x3", title: "Settlement export", topics: ["Columns of the file"], decided: false },
      { at: before(DAY + 120 * MIN), key: "task:x2", title: "Card fingerprint", topics: ["Length of the token"], decided: true },
    ];

/** CTL-FR-WHEW: one mark for each subject of a day on which it was discussed. */
function timeline() {
  const marks = new Map<string, any>();
  const countOf = (date: string, title: string, ids: string[]) =>
    decisions.filter((d) => d.outcome !== "undone" && localDate(d.at) === date && (ids.some((id) => groupOf(d).key === `topic:${id}`) || groupOf(d).title === title)).length;
  let following: string | undefined;
  const said = [...comments()].reverse().map((c) => {
    if (c.author === GERALD) following = c.topicId;
    return { ...c, topicId: c.author === ME ? following : c.topicId };
  });
  for (const c of said.reverse()) {
    const topic = topics.find((t) => t.id === c.topicId);
    if (!topic) continue;
    const date = localDate(c.createdAt);
    const key = `title:${topic.title.toLowerCase()}`;
    const mark = marks.get(`${date} ${key}`) ?? { key, title: topic.title, at: c.createdAt, commentId: c.id, commentIds: [], discussionId: null, topics: [{ id: topic.id, title: topic.title }], decisionCount: countOf(date, topic.title, [topic.id]) };
    mark.commentIds.push(c.id);
    const ends = !said.some((other) => other.topicId === topic.id && localDate(other.createdAt) > date);
    mark.kind = ends && topic.state === "open" ? "open" : mark.decisionCount > 0 || (ends && topic.state === "decided") ? "decided" : "talk";
    mark.detail = !ends ? "" : topic.state === "open" ? (topic.waitsFor ?? "") : (topic.outcome ?? "");
    marks.set(`${date} ${key}`, mark);
  }
  for (const { at, key, title, topics: titles, decided } of threads) {
    const date = localDate(at);
    marks.set(`${date} ${key}`, { key, kind: decided ? "decided" : "talk", title, detail: "", at, commentId: null, commentIds: [], discussionId: `thread-${key}`, topics: titles.map((t) => ({ id: t, title: t })), decisionCount: countOf(date, title, []) });
  }
  const days = new Map<string, any[]>();
  for (const c of comments()) if (!days.has(localDate(c.createdAt))) days.set(localDate(c.createdAt), []);
  for (const m of marks.values()) days.set(localDate(m.at), [...(days.get(localDate(m.at)) ?? []), m]);
  return [...days]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([date, list]) => ({ date, firstCommentId: comments().find((c) => localDate(c.createdAt) === date)?.id ?? null, marks: list.sort((a, b) => a.at.localeCompare(b.at)) }));
}

/** CTL-FR-YFYC: what a decision command records, for a card that names itself. */
export function recordDecision(entry: Record<string, any>): void {
  const id = `de-${decisions.length + 1}`;
  decisions.push({ id, at: new Date().toISOString(), outcome: "done", ...entry });
  fire("conversation-timeline-changed");
}

/** SCC-FR-WAPP: the messages that hold each word of the query, the newest first. */
export function conversationHits(query: string): any[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  return comments()
    .filter((c) => c.author !== SYNTHESIS && words.every((w) => c.body.toLowerCase().includes(w)))
    .reverse()
    .slice(0, 5)
    .map((c) => ({
      id: c.id,
      name: "",
      path: "",
      ordinal: 0,
      group: "conversation",
      matchKind: "content",
      commentId: c.id,
      author: c.author === ME ? "You" : "Gerald",
      at: c.createdAt,
      topic: topics.find((t) => t.id === c.topicId)?.title,
      snippet: c.body.replace(/<spoken>.*?<\/spoken>\s*/s, "").slice(0, 160),
    }));
}

let refusedOnce = false;
let liveTurns = 0;

const LIVE_ANSWER = `Three places must change:

1. \`REF-FR-02\` says that the money goes back in one part. It needs a rule for the rest of the order.
2. The receipt must show what was paid back and what is left.
3. The Refund API needs an amount. Today it takes only the order, so a second refund for one order is refused.`;

/** LVT: one turn that first says what it reads, and then writes its answer piece by piece. */
function writeLive(all: any[]): void {
  const turnId = `live-${(liveTurns += 1)}`;
  const run = { threadId: `live:${turnId}`, runId: turnId };
  const turn = {
    id: turnId, agentId: GERALD.agentId, nickname: "Gerald", state: "running", startedAt: new Date().toISOString(), endedAt: null,
    origin: { discussionId: thread.id, target: thread.target, fragmentTarget: null }, triggerCommentId: null, failure: null,
    activeToolCalls: [], toolCalls: [] as any[], retryPermitted: false, advisorRounds: [],
  };
  let number = 0;
  const send = (...events: any[]) => fire("agent-live-text", { turnId, discussionId: thread.id, number: number++, events });
  const start = (messageId: string) => ({ type: "TEXT_MESSAGE_START", messageId, role: "assistant" });
  const text = (messageId: string, delta: string) => ({ type: "TEXT_MESSAGE_CONTENT", messageId, delta });
  fire("agent-turn-state-changed", structuredClone(turn));
  setTimeout(() => send({ type: "RUN_STARTED", ...run, protocolVersion: "1.0" }, start("m1"), text("m1", "Let me read the refund rules first.")), 300);
  setTimeout(() => {
    send({ type: "TEXT_MESSAGE_END", messageId: "m1" }, { type: "MESSAGES_SNAPSHOT", messages: [] });
    turn.toolCalls = [{ id: "c1", tool: "read_file", state: "done", keyInput: "specifications/REF-refunds.md", sequence: 1 }];
    fire("agent-turn-state-changed", structuredClone(turn));
    send(start("m2"));
    const parts = LIVE_ANSWER.match(/[\s\S]{1,9}/g) ?? [];
    const speed = Number(new URLSearchParams(location.search).get("talkLive")) || 60;
    parts.forEach((part, at) => setTimeout(() => send(text("m2", part)), speed * (at + 1)));
    setTimeout(() => {
      send({ type: "TEXT_MESSAGE_END", messageId: "m2" });
      all.push(say(GERALD, `<spoken>Three places.</spoken>\n\n${LIVE_ANSWER}`, new Date().toISOString(), { facts: { usedMemory: ["m4"], usage: { input: 38_000, cachedInput: 36_500, output: 300 } } }));
      fire("discussion-changed", floorThread());
      send({ type: "RUN_FINISHED", ...run, outcome: { type: "success" } });
      fire("agent-turn-state-changed", { ...structuredClone(turn), state: "delivered", endedAt: new Date().toISOString() });
    }, speed * (parts.length + 2));
  }, 1200);
}

export function conversationInvoke(cmd: string, a: Record<string, any>): unknown {
  const floor = a.target?.kind === "factory" && a.target.surface === "floor";
  switch (cmd) {
    case "open_factory_discussion":
      if (!floor) return NOT_HANDLED;
      if (flag("talkFails") && !refusedOnce) {
        refusedOnce = true;
        return Promise.reject({ code: "io_failed", message: "The log could not be read." });
      }
      return floorThread();
    case "list_discussions":
      return floor ? [floorThread()] : NOT_HANDLED;
    case "read_discussion":
      return a.discussionId === thread.id ? floorThread() : NOT_HANDLED;
    case "read_discussion_page": {
      if (a.discussionId !== thread.id) return NOT_HANDLED;
      const all = comments();
      const at = all.findIndex((c) => c.id === (a.before ?? a.around));
      if ((a.before || a.around) && at < 0) return Promise.reject({ code: "unknown_comment", message: "The message is not there." });
      const half = Math.floor(a.limit / 2);
      const from = a.before ? Math.max(0, at - a.limit) : a.around ? Math.max(0, at - half) : Math.max(0, all.length - a.limit);
      const to = a.before ? at : Math.min(all.length, from + a.limit);
      return { discussion: { ...structuredClone(thread), comments: [] }, comments: structuredClone(all.slice(from, to)), earlier: from, later: all.length - to };
    }
    case "add_comment": {
      if (a.discussionId !== thread.id) return NOT_HANDLED;
      const all = comments();
      all.push(say(ME, String(a.body ?? ""), new Date().toISOString(), { quotes: a.quotes ?? [], attachments: a.attachments ?? [] }));
      fire("discussion-changed", floorThread());
      if (flag("talkLive")) {
        writeLive(all);
        return floorThread();
      }
      setTimeout(() => {
        all.push(
          say(GERALD, "<spoken>I looked at the plan.</spoken>\n\nI looked at the plan for this. Card form is next, and nothing else changes.", new Date().toISOString(), {
            topicId: "tp-refunds",
            // `?talkQueue`: the answer shows the work queue (DSD-FR-NDVV, CMS-FR-ZTEP).
            attachments: flag("talkQueue") ? [{ kind: "workQueue" }] : [],
          }),
        );
        fire("discussion-changed", floorThread());
        fire("conversation-topics-changed");
      }, 1200);
      return floorThread();
    }
    case "list_open_topics":
      return flag("talkEmpty")
        ? []
        : topics
            .filter((t) => t.state === "open")
            .flatMap((t) => {
              const own = comments().filter((c) => c.topicId === t.id);
              if (own.length === 0) return [];
              const [first, end] = [own[0], own[own.length - 1]];
              return [{ ...t, startedAt: first.createdAt, lastAt: end.createdAt, firstCommentId: first.id, lastCommentId: end.id }];
            });
    case "read_discussion_question_set":
      return a.discussionId === thread.id || a.threadId === thread.id ? structuredClone(questionSet) : NOT_HANDLED;
    case "submit_discussion_question_answers": {
      if (a.discussionId !== thread.id && a.threadId !== thread.id) return NOT_HANDLED;
      const answer = say(ME, String(a.answers?.[0]?.text ?? a.answers?.[0]?.value ?? "Two times"), new Date().toISOString());
      comments().push(say(GERALD, questionSet.questions[0].text, answer.createdAt), answer);
      questionSet = null;
      fire("discussion-changed", floorThread());
      fire("discussion-question-set-changed", { discussionId: thread.id, threadId: thread.id, set: null });
      return { discussion: floorThread(), finalAnswerCommentId: answer.id };
    }
    case "drop_conversation_topic": {
      const topic = topics.find((t) => t.id === a.topicId);
      if (!topic) return Promise.reject({ code: "unknown_topic", message: "The topic is gone." });
      topic.state = "dropped";
      if (questionSet && topic.id === "tp-retry") {
        questionSet = null;
        fire("discussion-question-set-changed", { discussionId: thread.id, threadId: thread.id, set: null });
      }
      fire("conversation-topics-changed");
      return structuredClone(topic);
    }
    case "load_conversation_timeline":
      return timeline();
    case "list_decisions":
      return structuredClone([...decisions, ...intakeDecisions()].filter((d) => d.at >= String(a.from) && (!a.to || d.at <= a.to)).map((d) => ({ ...d, group: groupOf(d) })));
    case "list_due_reminders":
      return flag("talkEmpty") ? [] : [{ noteId: "n-1", text: "Ask legal about the refund window", entity: null, at: before(2 * 60 * MIN) }];
    case "get_run_change_facts":
      return { files: 6, added: 214, removed: 38, passes: 2, checks: { state: "passed", failed: [] } };
    default:
      return NOT_HANDLED;
  }
}
