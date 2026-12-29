/*
 * A day with many decisions between two messages, for UI auditing only: the
 * decision row (DSH-FR-QWVA), one mark for each topic (TLN-FR-OMJA), and a
 * proposal of another discussion on a card (DPR-FR-ZGNI).
 *
 * `?talkRecord` ends the conversation with it.
 */
export const talksRecord = new URLSearchParams(location.search).has("talkRecord");

const THREAD = "factory-floor-1";
const start = Date.now();
const before = (minutes: number) => new Date(start - minutes * 60_000).toISOString();
const REFRESH = "Refresh the model lists at application start";
const KEEP = "Keep the highlighted option when an open selector gets new options";
const tools = (n: number) => Array.from({ length: n }, (_, i) => ({ tool: i % 2 ? "search_specifications" : "read_file", state: "done", keyInput: `specifications/part-${i + 1}.md` }));

type Say = (author: unknown, body: string, at: string, over?: any) => any;
export function recordComments(say: Say, me: unknown, agent: unknown): any[] {
  if (!talksRecord) return [];
  return [
    say(me, "New models are not in the selector. Why?", before(230)),
    say(agent, "<spoken>The list is old.</spoken>\n\nThe selector shows a stored list, and only **Verify** reads a new one. Press Verify on the tab of the provider, and they show.", before(229), { topicId: "tp-models", toolCalls: tools(4) }),
    say(me, "It must do that on its own.", before(227)),
    say(agent, `<spoken>The next step is yours.</spoken>\n\nThe next step is yours: open #288 and add “${REFRESH}” to the plan, which also approves it.`, before(225), { topicId: "tp-refresh", toolCalls: tools(1) }),
    say(me, "There is an approval that waits for me, “Make the documentation check run”. Is it still relevant?", before(7)),
    say(agent, "<spoken>No. Reject it.</spoken>\n\nNo, it is not relevant now. That work is merged, and it was delivered outside the Factory.\n\nThe specifications describe what the request asked for: the stored result and the mark (`specifications/core/TCV-task-coverage.md`).\n\n**I recommend that you reject it**, because an accept can make a task for work that exists.", before(6), {
      topicId: "tp-old",
      toolCalls: tools(9),
      attachments: [{ kind: "decisionCards", items: [{ inboxId: "go:plan:pp-go", title: "Make the documentation check run" }] }],
    }),
  ];
}

export const recordTopics: any[] = talksRecord
  ? [
      { id: "tp-models", title: "New models missing in the selector", state: "decided", outcome: "The list refreshes at the start", waitsFor: null },
      { id: "tp-refresh", title: REFRESH, state: "decided", outcome: null, waitsFor: null },
      { id: "tp-old", title: "An old approval", state: "open", outcome: null, waitsFor: "Your decision about the approval" },
    ].map((t) => ({ discussionId: THREAD, place: null, raised: [], ...t }))
  : [];

const refresh = { key: "topic:tp-refresh", title: REFRESH };
const keep = { key: `work:${KEEP.toLowerCase()}`, title: KEEP };
const on = (minutes: number, kind: string, words: string, group: any, over: any = {}) => ({
  id: `rec-${minutes}`, at: before(minutes), kind, outcome: "done", subject: { kind: "item", ref: "t1", name: group.title }, words, group, ...over,
});
const run = (group: any) => ({ subject: { kind: "run", ref: "run-t7", name: group.title } });
export const recordDecisions: any[] = talksRecord
  ? [
      on(224, "go", `You gave the go for ${REFRESH}: 2 items approved`, refresh),
      on(180, "follow_up", "You gave the go for the follow-up Refresh the voices", refresh, run(refresh)),
      on(155, "answer", "You answered: Accept the change. CI runs the documentation check on Node 26.", refresh, run(refresh)),
      on(148, "follow_up", "You gave the go for the follow-up Show the age of a list", refresh, run(refresh)),
      on(127, "merge", `You merged ${REFRESH}`, refresh, { discussionId: THREAD, inboxId: "merge:run-1" }),
      on(123, "answer", "You answered: I updated the branch with origin/main. Continue on the updated code.", keep, run(keep)),
      on(122, "answer", "You answered: Finish on the current base. The branch is updated later.", keep, run(keep)),
      ...[121, 120, 119, 118].map((at) => on(at, "discard", `You discarded the run of ${KEEP}`, keep, run(keep))),
      on(75, "answer", "You answered: Waive the failed check for this run. Its parts passed separately.", keep, run(keep)),
      on(14, "follow_up", "You dismissed the follow-up Test the selector with a screen reader", keep, { ...run(keep), outcome: "refused" }),
      on(12, "resume", "You resumed new runs", { key: "entry:rec-12", title: "You resumed new runs" }, { subject: { kind: "project", ref: null, name: "the project" } }),
    ]
  : [];
