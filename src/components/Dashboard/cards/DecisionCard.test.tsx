/**
 * The cards of the Factory (`DCC-decision-cards.md`): each act goes to its
 * operation with the place of the decision, and each card folds after it.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const listeners = vi.hoisted(() => ({}) as Record<string, ((event: { payload: unknown }) => void)[]>);
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    (listeners[name] ??= []).push(handler);
    return () => void (listeners[name] = (listeners[name] ?? []).filter((h) => h !== handler));
  }),
}));

import { batchDecisionRequest } from "../../../state/batchDecision";
import { EditSessionStore } from "../../../state/editSessions";
import { configureFactoryShell, type FactoryShellRoutes } from "../../../state/factoryTabs";
import { noteFollowUpRead } from "../../../state/graduation/followUpRead";
import { clearQuestionSets } from "../../../state/questionSets";
import { dashboardBackend, refuse, THREAD_ID, type DashboardBackend } from "../../../test/dashboardFixtures";
import { publishProjectAgents } from "../../../state/agentRegistry";
import { projectAgent } from "../../../test/editorAgentsFixtures";
import { takeDashboardRequest } from "../../../state/dashboardRequests";
import { EACH_KIND, conflictOf, listOf } from "../../../test/conflicts";
import { factoryState, hldIndex, inboxItem, item, plan, spend } from "../../../test/factoryFixtures";
import type { GoPreview, InboxItem, MergeState } from "../../../types";
import type { DecisionEntry } from "../../../types/conversation";
import { DecisionCard, type CardHost } from "./DecisionCard";
import { goNeedsWindow, limitIsNear, limitScopes } from "./FactoryCards";

let backend: DashboardBackend;
let host: CardHost;
const COMMENT = "c-9";
const DECIDED_AT = { discussionId: THREAD_ID, commentId: COMMENT };

beforeEach(() => {
  backend = dashboardBackend(invokeMock, listeners);
  host = {
    discussionId: THREAD_ID,
    inbox: [],
    entries: [],
    state: factoryState(),
    plan: plan(),
    brief: null,
    index: hldIndex(),
    sessions: new EditSessionStore(),
    agents: [],
    onShow: vi.fn(),
    onLimit: vi.fn(),
    onDiscuss: vi.fn(),
    onSay: vi.fn(),
    onChanged: vi.fn(),
  };
});
afterEach(() => {
  cleanup();
  configureFactoryShell(null);
});

/** Render the card of one item as the comment of the agent holds it. */
function show(shown: InboxItem, extra: Partial<CardHost> = {}, onClose?: () => void) {
  host = { ...host, inbox: [shown], ...extra };
  return render(<DecisionCard inboxId={shown.id} title={shown.title} commentId={onClose ? null : COMMENT} host={host} onClose={onClose} />);
}
const press = (name: string | RegExp) => userEvent.click(screen.getByRole("button", { name }));
const at = (inboxId: string) => ({ decidedAt: { ...DECIDED_AT, inboxId } });

describe("the card of the conflicts", () => {
  it("DCC-FR-NLUZ: it lists each conflict with the answer of the agent, takes the answers in one act, and opens the panel", async () => {
    publishProjectAgents([{ ...projectAgent("Gerald", "g"), scope: "builtin" }]);
    const suggested = conflictOf({ id: "a", suggestion: { use: "in_use", reason: "r" } });
    const list = listOf([suggested, { ...EACH_KIND.agent, id: "b" }]);
    backend.answers.list_synthesis_conflicts = list;
    backend.answers.decide_synthesis_conflicts = { list: { ...list, conflicts: [EACH_KIND.agent] }, renewed: [], refused: [] };
    show(inboxItem("c", "conflict", { title: "Anna Weber", conflict: { open: 2, suggested: 1 } }));
    const card = await screen.findByTestId("card-conflicts");
    await waitFor(() =>
      expect(within(card).getAllByRole("listitem").map((row) => row.textContent)).toEqual([
        "Which value has “Concurrent implementation runs”?2",
        "Which title does Helga have?needs your answer",
      ]),
    );
    await userEvent.click(await within(card).findByRole("button", { name: "Use the answer" }));
    expect(backend.calls("decide_synthesis_conflicts")).toMatchObject([{ decisions: [{ id: "a", use: "in_use", seen: 2 }] }]);
    await press("Open the conflicts");
    expect(takeDashboardRequest()).toEqual({ kind: "conflicts" });
  });
});

describe("the merge card", () => {
  const GREEN: MergeState = { state: "green", head: "h1", reasons: [], rule: "ask" };
  const merge = (state: MergeState, extra: Partial<InboxItem> = {}) => {
    const held = factoryState({ items: [item("t1", "task", { status: "awaiting_merge", merge: state, latestRun: { runId: "r1", pass: 2 } as never })] });
    show(inboxItem("i1", "merge", { itemId: "t1", runId: "r1", reviewVerdict: "ready", proofAttached: true, merge: state, ...extra }), { state: held });
  };
  beforeEach(() => {
    backend.answers.get_run_change_facts = { files: 6, added: 214, removed: 38, passes: 2, checks: { state: "passed", failed: [] } };
    backend.answers.get_run_pull_request = { targetBranch: "main", pullRequest: null, prNote: null };
    backend.answers.merge_factory_item = item("t1", "task", { status: "merged" });
  });

  it("DCC-FR-DRQG, DCC-FR-DNEH, DCC-FR-JRZT, DCC-FR-NGIZ: it states the facts, and Merge passes the seen head and the place of the decision", async () => {
    merge(GREEN);
    const card = screen.getByTestId("card-merge");
    expect(await within(card).findByRole("button", { name: "6 files +214 −38" })).toBeInTheDocument();
    expect([...card.querySelectorAll("dl > div")].map((row) => row.textContent)).toEqual([
      "ReviewReady, pass 2", "ChecksPassed", "ProofRead the proof", "Change6 files +214 −38", "Merge ruleAsk me",
    ]);
    expect(card).toHaveTextContent("Merge Tokenize into main?");
    expect(card).toHaveTextContent("Only you can merge");
    await press("Merge");
    expect(backend.calls("merge_factory_item")).toEqual([{ itemId: "t1", expectedHead: "h1", acceptReasons: [], ...at("i1") }]);
    await waitFor(() => expect(host.onChanged).toHaveBeenCalledOnce());
  });

  it("DCC-FR-EICT, DCC-FR-UYDF: a refused merge keeps the card with the reason and the way to the merge", async () => {
    backend.answers.merge_factory_item = refuse("merge_refused", "merge_refused: a review is required");
    merge(GREEN);
    await press("Merge");
    expect(await screen.findByRole("alert")).toHaveTextContent("GitHub refused the merge: a review is required");
    expect(host.onChanged).not.toHaveBeenCalled();
    await press("Open the merge");
    expect(host.onShow).toHaveBeenCalledWith({ kind: "merge", itemId: "t1" });
  });

  it("DCC-FR-DNEH: a merge that is not green names its reasons and has no Merge", () => {
    merge({ state: "not_green", head: "h1", reasons: [{ code: "check_failed", detail: "lint" }], rule: "ask" });
    expect(screen.queryByRole("button", { name: "Merge" })).toBeNull();
    expect(screen.getByRole("list", { name: "Why it is not ready" }).children).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Open the merge" })).toBeEnabled();
  });

  it("DCC-FR-DNEH, DCC-FR-JRZT: Send back passes the text of the author", async () => {
    backend.answers.send_back_factory_item = { runId: "r2" };
    merge(GREEN);
    await press("Send back…");
    await userEvent.type(screen.getByRole("textbox"), "The decline text is wrong.");
    await press(/^Send back/);
    expect(backend.calls("send_back_factory_item")).toEqual([{ itemId: "t1", instruction: "The decline text is wrong.", ...at("i1") }]);
  });

  it("DCC-FR-RYKK: a second click before the answer sends nothing", async () => {
    let answer = (_: unknown) => {};
    backend.answers.merge_factory_item = () => new Promise((resolve) => (answer = resolve));
    merge(GREEN);
    await press("Merge");
    const working = screen.getByRole("button", { name: "Merging…" });
    expect(working).toBeDisabled();
    await userEvent.click(working);
    expect(backend.calls("merge_factory_item")).toHaveLength(1);
    answer(item("t1", "task", { status: "merged" }));
    await waitFor(() => expect(host.onChanged).toHaveBeenCalledOnce());
  });
});

describe("the card of a request from outside", () => {
  const SET = {
    setId: "s1",
    discussionId: "rq-1",
    askedBy: { kind: "agent", agentId: "gerald", handle: "Gerald" },
    askedAt: "2026-12-27T09:00:00Z",
    questions: [{ position: 1, text: "Only for email?", options: [{ position: 1, value: "Yes" }, { position: 2, value: "No" }] }],
  };
  const asks = inboxItem("request_question:r1", "request_question", {
    title: "Send one alert",
    from: "claude",
    request: { id: "r1", discussionId: "rq-1", questions: 1 },
  });
  beforeEach(() => {
    clearQuestionSets();
    backend.answers.read_discussion_question_set = SET;
  });

  it("DCC-FR-XHZO: it names the sender, takes the answers for the thread of the request, and opens its tab", async () => {
    const openTab = vi.fn();
    configureFactoryShell({ openTab } as unknown as FactoryShellRoutes);
    backend.answers.submit_discussion_question_answers = refuse("write_failed", "write_failed");
    show(asks);
    const card = screen.getByTestId("card-request");
    expect(card).toHaveTextContent("Questions about Send one alert");
    expect(card).toHaveTextContent("Fromclaude");
    await userEvent.click(await within(card).findByRole("radio", { name: /No/ }));
    await press(/^Submit/);
    await waitFor(() =>
      expect(backend.calls("submit_discussion_question_answers")).toEqual([
        { discussionId: "rq-1", setId: "s1", answers: [expect.objectContaining({ questionPosition: 1, optionPosition: 2 })] },
      ]),
    );
    await press("Open the request");
    expect(openTab).toHaveBeenCalledWith({ kind: "request", requestId: "r1" }, "Send one alert");
  });

  it("DCC-FR-XHZO: an accepted answer reads the decisions again", async () => {
    backend.answers.submit_discussion_question_answers = {
      discussion: { ...backend.thread(), id: "rq-1", target: { kind: "factory", surface: "intake", subject: "r1" } },
      finalAnswerCommentId: "s1:1",
    };
    show(asks);
    await userEvent.click(await screen.findByRole("radio", { name: /Yes/ }));
    await press(/^Submit/);
    await waitFor(() => expect(host.onChanged).toHaveBeenCalled());
  });

  it("DCC-FR-WDHZ: when the sender answers first, the card folds", () => {
    const { rerender } = show(asks);
    host = { ...host, inbox: [] };
    rerender(<DecisionCard inboxId={asks.id} title={asks.title} commentId={COMMENT} host={host} />);
    expect(screen.getByTestId("card-closed")).toHaveTextContent("Send one alert. The questions are answered or closed.");
  });
});

describe("the card of a run", () => {
  const RUN = { id: "r4", state: "awaiting_author", commits: [], followUps: [] };

  it("DCC-FR-SJDB, DCC-FR-JRZT: one question is the title, and the answer goes with the place of the decision", async () => {
    backend.answers.get_graduation_run = {
      ...RUN,
      escalation: {
        origin: "work",
        raisedAt: "2026-12-26T10:00:00Z",
        reason: "Not stated.",
        questions: [{ position: 1, question: "Which window?", options: [{ answer: "day", summary: "One day", description: "" }] }],
      },
    };
    backend.answers.answer_graduation_escalation = RUN;
    show(inboxItem("i2", "run_question", { itemId: "t4", runId: "r4" }));
    const card = await screen.findByTestId("card-question");
    expect(within(card).getByRole("heading")).toHaveTextContent("Which window?");
    await userEvent.click(within(card).getByRole("radio", { name: /One day/ }));
    await press("Answer");
    await waitFor(() => expect(backend.calls("answer_graduation_escalation")[0]).toMatchObject({ runId: "r4", ...at("i2") }));
    await waitFor(() => expect(host.onChanged).toHaveBeenCalled());
  });

  it("DCC-FR-FPVN: a change of the Factory reads the facts again, and the answer that the author writes stays", async () => {
    const escalation = { origin: "work", raisedAt: "2026-12-26T10:00:00Z", reason: "", questions: [{ position: 1, question: "Which window?", options: [{ answer: "day", summary: "One day", description: "" }] }] };
    backend.answers.get_graduation_run = { ...RUN, escalation };
    show(inboxItem("i2", "run_question", { itemId: "t4", runId: "r4" }));
    await userEvent.click(await screen.findByRole("radio", { name: /One day/ }));
    backend.emit("factory-changed");
    await waitFor(() => expect(backend.calls("get_graduation_run").length).toBeGreaterThan(1));
    expect(screen.getByRole("radio", { name: /One day/ })).toBeChecked();
  });

  it("DCC-FR-QYYU: a failed run starts again, and Discard asks one time", async () => {
    backend.answers.get_graduation_run = { ...RUN, state: "failed", failure: { code: "review_budget", message: "x" } };
    backend.answers.restart_factory_item = { runId: "r5" };
    backend.answers.discard_graduation_run = RUN;
    show(inboxItem("i3", "failed_run", { itemId: "x1", runId: "r4" }));
    await screen.findByTestId("card-failed");
    // The run has no pull request, so there is nothing to send back.
    expect(screen.queryByRole("button", { name: "Send back…" })).toBeNull();
    await press("Open the run");
    expect(host.onShow).toHaveBeenCalledWith({ kind: "run", runId: "r4", view: "failure" });
    await press("Start again");
    expect(backend.calls("restart_factory_item")).toEqual([{ itemId: "x1", ...at("i3") }]);
    await press("More for Decline text");
    await userEvent.click(screen.getByRole("menuitem", { name: "Discard…" }));
    expect(backend.calls("discard_graduation_run")).toEqual([]);
    expect(screen.getByTestId("card-failed")).toHaveTextContent("Its commits stay on the task branch. The task then waits until you start it again.");
    await press("Discard");
    expect(backend.calls("discard_graduation_run")).toEqual([{ runId: "r4", ...at("i3") }]);
  });

  it("DCC-FR-ZIOD, DPR-FR-LKQE: one act puts a follow-up in the plan and starts it after its origin, and its run opens with it in view", async () => {
    backend.answers.get_graduation_run = { ...RUN, followUps: [{ id: "fu1", title: "Move the window", description: "To the store.", reason: "Out of scope.", state: "proposed" }] };
    backend.answers.decide_follow_up = RUN;
    show(inboxItem("i4", "follow_up", { itemId: "t4", runId: "r4", proposalRef: { id: "fu1" } as never }), {
      state: factoryState({ items: [item("t4", "task", { runs: ["r4"], status: "running" })] }),
    });
    expect(await screen.findByTestId("card-follow-up")).toHaveTextContent("Move the window");
    await press("Payout schedule");
    expect(host.onShow).toHaveBeenCalledWith({ kind: "run", runId: "r4", view: "run" });
    expect(screen.getByTestId("card-follow-up")).toHaveTextContent("Startsafter Payout schedule merges");
    // The card shows one line, so a text that the agent changed is read on the page first.
    const [entry] = (backend.answers.get_graduation_run as { followUps: object[] }).followUps;
    backend.answers.get_graduation_run = { ...RUN, followUps: [{ ...entry, description: "To the store.\n\nAnd to the cache.", revision: 1 }] };
    backend.emit("graduation-run-changed", { runId: "r4" });
    await userEvent.click(await screen.findByRole("button", { name: "Read the change" }));
    expect(host.onShow).toHaveBeenLastCalledWith({ kind: "follow_up", runId: "r4", followUpId: "fu1" });
    expect(screen.queryByRole("button", { name: "Go" })).toBeNull();
    act(() => noteFollowUpRead("r4 fu1", { revision: 1, title: "Move the window", text: "" }));

    await press("Go");
    expect(backend.calls("decide_follow_up")).toEqual([{ runId: "r4", followUpId: "fu1", decision: "go", revision: 1, ...at("i4") }]);
  });
});

describe("the card of a Go", () => {
  const preview = (extra: Partial<GoPreview> = {}): GoPreview =>
    ({
      scope: { kind: "feature", itemId: "f2" },
      planRevision: "rev-1",
      seen: [{ id: "f2", fingerprint: "1" }, { id: "t3", fingerprint: "2" }],
      approves: ["t3"],
      creates: [],
      startsNow: [],
      waits: [],
      leftOut: [],
      overlaps: [],
      mergeRule: "ask",
      levelBefore: "step",
      ...extra,
    });
  const go = inboxItem("i5", "go", { title: "Refunds", itemId: "f2", go: { scope: { kind: "feature", itemId: "f2" }, approves: ["t3"], starts: [], withoutTask: 0 } as never });

  it("DCC-FR-GZUK, DCC-FR-TEVZ, DCC-FR-OGOR: Go passes what the preview showed, and the card names who asked for the work", async () => {
    backend.answers.preview_factory_go = preview();
    backend.answers.load_factory_spend = spend({ money: 41.2, limit: { money: 50, tokens: null } });
    backend.answers.go_factory = { complete: true };
    show({ ...go, from: "claude" });
    await screen.findByTestId("card-go");
    const card = screen.getByTestId("card-go");
    expect(card).toHaveTextContent("Fromclaude");
    expect(card).toHaveTextContent("Approves 1 task, starts 1 now.");
    expect(card).toHaveTextContent("Beta spent $41.20 of $50.00, which is near its limit.");
    await press("Refund API");
    expect(host.onShow).toHaveBeenCalledWith({ kind: "change_request", itemId: "t3" });
    await press("Go");
    expect(backend.calls("go_factory")[0]).toMatchObject({ scope: { kind: "feature", itemId: "f2" }, planRevision: "rev-1", order: [], hold: [], mergeRule: null, ...at("i5") });
    await waitFor(() => expect(host.onChanged).toHaveBeenCalled());
  });

  it("DCC-FR-SEEQ: Reject asks why on the card, and sends the reason with the place of the card", async () => {
    backend.answers.preview_factory_go = preview();
    backend.answers.reject_inbox_item = null;
    show({ ...go, reject: { archives: 1, shelves: 0, basis: "b1" } });
    await screen.findByTestId("card-go");
    await press("Reject…");
    expect(screen.getByTestId("reject-form")).toHaveTextContent("This archives 1 task.");
    expect(screen.queryByRole("button", { name: "Go" })).toBeNull();
    await press("Already done");
    await press("Reject");
    expect(backend.calls("reject_inbox_item")).toEqual([{ id: "i5", basis: "b1", decidedAt: { ...DECIDED_AT, inboxId: "i5", reason: "Already done." } }]);
    await waitFor(() => expect(host.onChanged).toHaveBeenCalled());
  });

  it("DCC-FR-OGOR, FOR-FR-DITV: the card of a defect that has no item yet names it, with no way to open it", async () => {
    const scope = { kind: "package" as const, discussionId: "rq-1", proposalId: "p1", rowKey: "f", edits: [] };
    backend.answers.preview_factory_go = preview({ scope, makes: "defect", seen: [{ id: "f", fingerprint: "1" }], approves: ["f"], startsNow: ["f"] });
    show({ ...go, title: "Alerts come twice", itemId: null, go: { scope, makes: "defect", approves: ["f"], starts: ["f"], withoutTask: 0 } as never });
    const card = await screen.findByTestId("card-go");
    expect(card).toHaveTextContent("new defect");
    expect(within(card).getByRole("listitem")).toHaveTextContent("Alerts come twice");
    expect(within(card).queryByRole("button", { name: "Alerts come twice" })).toBeNull();
  });

  it("DCC-FR-GZUK: with an overlap only Choose… stands, and it opens the window", async () => {
    backend.answers.preview_factory_go = preview({ overlaps: [{ items: ["t2", "t3"], paths: ["a.ts"] }] });
    show(go);
    await screen.findByTestId("card-go");
    expect(screen.queryByRole("button", { name: "Go" })).toBeNull();
    await press("Choose…");
    expect(batchDecisionRequest()).toMatchObject({ go: { scope: { kind: "feature", itemId: "f2" } } });
  });

  it("DCC-FR-GZUK: an item that was approved and changed after that needs the window", async () => {
    backend.answers.preview_factory_go = preview();
    const items = factoryState().items.map((i) => (i.itemId === "t3" ? { ...i, approval: "scope_changed" as const } : i));
    show(go, { state: factoryState({ items }) });
    await screen.findByTestId("card-go");
    expect(screen.queryByRole("button", { name: "Go" })).toBeNull();
  });

  it.each([
    ["6 rows", preview(), 6, false],
    ["7 rows", preview(), 7, true],
    ["an overlap", preview({ overlaps: [{ items: ["t2", "t3"], paths: ["a.ts"] }] }), 1, true],
  ])("DCC-FR-GZUK: %s", (_name, shown, rows, needs) => {
    expect(goNeedsWindow(shown, rows)).toBe(needs);
  });

  it.each([
    ["no limit", spend(), false],
    ["79% of the money", spend({ money: 79, limit: { money: 100, tokens: null } }), false],
    ["80% of the money", spend({ money: 80, limit: { money: 100, tokens: null } }), true],
    ["80% of the tokens", spend({ limit: { money: null, tokens: 1_500_000 } }), true],
  ])("DCC-FR-TEVZ: a limit with %s", (_name, held, near) => {
    expect(limitIsNear(held)).toBe(near);
  });

  it("DCC-FR-EICT: a Go that stopped in the middle is no decision that is done", async () => {
    backend.answers.preview_factory_go = preview();
    backend.answers.go_factory = { complete: false, error: { code: "io_failed", message: "The disk is full." } };
    show(go);
    await screen.findByTestId("card-go");
    await press("Go");
    expect(await screen.findByRole("alert")).toHaveTextContent("The disk is full.");
    expect(host.onChanged).not.toHaveBeenCalled();
  });
});

describe("the card of the limit", () => {
  it("DCC-FR-LLJC: it states each scope with its spend and limit, and offers both acts", async () => {
    backend.answers.load_factory_spend = ({ scope }: { scope: { kind: string } }) =>
      spend({ money: scope.kind === "milestone" ? 120 : 300, limit: { money: scope.kind === "milestone" ? 100 : 250, tokens: null } });
    backend.answers.resume_factory = factoryState();
    show(inboxItem("i6", "cost_gate", { title: "Beta, R1" }));
    const card = screen.getByTestId("card-limit");
    await waitFor(() => expect(card).toHaveTextContent(/Beta\$120.00 of \$100.00R1\$300.00 of \$250.00/));
    await press("Raise the limit…");
    expect(host.onLimit).toHaveBeenCalledWith({ ...DECIDED_AT, inboxId: "i6" });
    await press("Resume new runs");
    expect(backend.calls("resume_factory")).toEqual([at("i6")]);
  });

  it("DCC-FR-LLJC: a name that is no milestone is a release", () => {
    expect(limitScopes("Beta, R1", plan()).map((s) => s.scope)).toEqual([{ kind: "milestone", itemId: "m1" }, { kind: "release", name: "R1" }]);
  });
});

describe("a card that waits for nobody", () => {
  const entry: DecisionEntry = {
    id: "e1",
    at: "2026-12-26T12:06:00Z",
    kind: "merge",
    outcome: "done",
    subject: { kind: "item", ref: "t1", name: "Tokenize" },
    words: "You merged Tokenize",
    inboxId: "i1",
  };

  it("DCC-FR-PBFN: a decided card is one line, and activating it shows the words with no act", async () => {
    render(<DecisionCard inboxId="i1" title="Tokenize" commentId={COMMENT} host={{ ...host, entries: [entry] }} />);
    const card = screen.getByTestId("decided-card");
    expect(card).toHaveTextContent("Merged");
    expect(card).toHaveTextContent("Tokenize");
    const line = within(card).getByRole("button");
    await userEvent.click(line);
    expect(line).toHaveAttribute("aria-expanded", "true");
    expect(within(card).getAllByRole("button")).toHaveLength(1);
  });

  it("DCC-FR-PBFN: a rejected card shows the reason of the author with the words", async () => {
    const rejected: DecisionEntry = { ...entry, kind: "go", outcome: "refused", words: "You rejected work of Tokenize", reason: "Already done." };
    render(<DecisionCard inboxId="i1" title="Tokenize" commentId={COMMENT} host={{ ...host, entries: [rejected] }} />);
    const card = screen.getByTestId("decided-card");
    expect(card).toHaveTextContent("Rejected");
    expect(card).not.toHaveTextContent("Already done.");
    await userEvent.click(within(card).getByRole("button"));
    expect(within(card).getByText("Already done.")).toBeInTheDocument();
  });

  it("DCC-FR-XMTY: an item that left with no decision is closed, and one that is not read yet says so", () => {
    const { rerender } = render(<DecisionCard inboxId="i1" title="Tokenize" commentId={COMMENT} host={{ ...host, inbox: null }} />);
    expect(screen.getByTestId("decided-card")).toHaveTextContent("Reading");
    rerender(<DecisionCard inboxId="i1" title="Tokenize" commentId={COMMENT} host={host} />);
    expect(screen.getByTestId("card-closed")).toHaveTextContent("Closed");
  });

  it("DCC-FR-XMTY: a decision of another surface folds the card, but not an older one or one about other work", () => {
    const elsewhere = { ...entry, inboxId: null };
    const state = factoryState({ items: [item("t1", "task", { runs: ["r1"] })] });
    const word = (inboxId: string, since: string, entries: DecisionEntry[]) => {
      cleanup();
      render(<DecisionCard inboxId={inboxId} title="Tokenize" commentId={COMMENT} since={since} host={{ ...host, state, entries }} />);
      return screen.queryByTestId("decided-card") ? "decided" : "closed";
    };
    const before = "2026-12-26T12:00:00Z";
    const run = (kind: DecisionEntry["kind"]) => ({ ...elsewhere, kind, subject: { kind: "run" as const, ref: "r1", name: "Tokenize" } });
    // The id of an inbox item is its kind with its source. The source of a merge is the run.
    expect(word("merge:r1", before, [elsewhere])).toBe("decided");
    expect(word("run_question:r1", before, [run("answer")])).toBe("decided");
    expect(word("run_question:r2", before, [run("answer")])).toBe("closed");
    expect(word("merge:r1", before, [run("answer")])).toBe("closed");
    expect(word("merge:r1", "2026-12-26T13:00:00Z", [elsewhere])).toBe("closed");
    expect(word("merge:r1", before, [{ ...elsewhere, outcome: "undone" }])).toBe("closed");
  });

  it("DCC-FR-UOJW: only the card that the author opened can be closed", async () => {
    const onClose = vi.fn();
    show(inboxItem("i6", "cost_gate", { title: "Beta" }), {}, onClose);
    await press("Close this card");
    expect(onClose).toHaveBeenCalledOnce();
    cleanup();
    show(inboxItem("i6", "cost_gate", { title: "Beta" }));
    expect(screen.queryByRole("button", { name: "Close this card" })).toBeNull();
  });
});
