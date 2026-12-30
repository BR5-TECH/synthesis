/**
 * The page of the Dashboard (`DSH-dashboard.md`): the conversation, its cut,
 * the parts at rest, and how the line, the marks, and the side work with it.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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
// The document of the side is the Editor, which has its own tests.
const logged = vi.hoisted(() => [] as unknown[][]);
vi.mock("../../logging", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../logging")>();
  const keep = (name: "logDebug" | "logInfo" | "logWarn") => (...args: Parameters<typeof actual.logInfo>) => (logged.push(args), actual[name](...args));
  return { ...actual, logDebug: keep("logDebug"), logInfo: keep("logInfo"), logWarn: keep("logWarn") };
});
vi.mock("./side/DocumentView", () => ({ DocumentView: ({ path }: { path: string }) => <div data-testid="document-view">{path}</div> }));

import { requestDashboardAsk, requestDashboardAttention, requestDashboardComment } from "../../state/dashboardRequests";
import { getDiscussionSession } from "../../state/discussionSession";
import { foldLiveBatch } from "../../state/liveText";
import { EditSessionStore } from "../../state/editSessions";
import { editorViewOf } from "../../state/editorViews";
import { resetLayoutPreferencesCache } from "../../state/layoutPreferences";
import { publishProjectAgents } from "../../state/agentRegistry";
import { projectAgent } from "../../test/editorAgentsFixtures";
import { conflictOf, listOf } from "../../test/conflicts";
import { ago, dashboardBackend, NOW, refuse, said, THREAD_ID, type DashboardBackend } from "../../test/dashboardFixtures";
import { factoryState, inboxItem } from "../../test/factoryFixtures";
import { createRow, proposal, taskRow } from "../../test/mapPlanFixtures";
import { placesOf, TASK } from "../../test/editDestinationFixtures";
import { proposal as promptProposal } from "../../test/promptProposalFixtures";
import type { DecisionEntry, Topic } from "../../types/conversation";
import { Dashboard } from "./index";

let backend: DashboardBackend;
let now = NOW;
const onRevealDiscussion = vi.fn();
const onOpenFile = vi.fn();
const onOpenNotes = vi.fn();

beforeEach(() => {
  resetLayoutPreferencesCache();
  backend = dashboardBackend(invokeMock, listeners);
  now = NOW;
  logged.length = 0;
  onRevealDiscussion.mockClear();
  onOpenNotes.mockClear();
  onOpenFile.mockClear();
});
afterEach(cleanup);

const renderPage = () =>
  render(
    <Dashboard
      sessions={new EditSessionStore()}
      projectKey="/p"
      clock={() => now}
      onOpenFile={onOpenFile}
      onOpenRun={vi.fn()}
      onOpenRuns={vi.fn()}
      onShowDeliveryItem={vi.fn()}
      onOpenNotes={onOpenNotes}
      onRevealDiscussion={onRevealDiscussion}
    />,
  );
const press = (name: string | RegExp, root: HTMLElement = document.body) => userEvent.click(within(root).getByRole("button", { name }));
const topic = (id: string, extra: Partial<Topic> = {}): Topic => ({
  id,
  title: "Refunds in parts",
  state: "open",
  discussionId: THREAD_ID,
  place: null,
  startedAt: ago(60 * 20),
  lastAt: ago(60 * 19),
  firstCommentId: "c1",
  lastCommentId: "c2",
  waitsFor: null,
  outcome: null,
  raised: [],
  ...extra,
});

/** A talk of yesterday evening, 18 hours before now. */
function yesterday() {
  backend.comments = [said("me", "Refunds in parts?", 60 * 19), said("gerald", "It changes the API.", 60 * 18, { topicId: "tp1" } as never)];
}

describe("the conversation", () => {
  it("DSH-FR-QPZM, DSH-FR-GRDL, DSH-FR-JIHZ, DSH-FR-NSQF: messages of today, with the composer that names the agent", async () => {
    backend.comments = [said("me", "What is next?", 5), said("gerald", "Card form is next.", 4)];
    renderPage();
    expect(await screen.findByText("Card form is next.")).toBeInTheDocument();
    expect(backend.calls("open_factory_discussion")[0]).toMatchObject({ target: { kind: "factory", surface: "floor" } });
    expect(screen.getByPlaceholderText("Message Gerald")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /resolve/i })).toBeNull();
    expect(screen.queryByTestId("rest")).toBeNull();
  });

  it("DSH-FR-SFTB, DSH-FR-BNTE, DSH-FR-KPEZ: a decision of another surface is one quiet line, and its name opens in the side", async () => {
    backend.comments = [said("me", "What is next?", 30), said("gerald", "Card form is next.", 4)];
    backend.entries = [
      { id: "e1", at: ago(10), kind: "merge", outcome: "done", subject: { kind: "item", ref: "t2", name: "Card form" }, words: "You merged Card form" },
    ];
    renderPage();
    const line = await screen.findByTestId("decision-line");
    expect(line).toHaveTextContent(/^You merged Card form\d\d:\d\d$/);
    expect(line.querySelector("[aria-expanded]")).toBeNull();
    await press("Card form", line);
    expect(await screen.findByTestId("dashboard-side")).toHaveAttribute("data-kind", "change_request");
  });

  it("DSH-FR-SFTB, DSH-FR-QWVA, DSH-FR-HKZM: the decisions between two messages are one closed line, which opens them by topic", async () => {
    backend.comments = [said("me", "What is next?", 60), said("gerald", "Card form is next.", 4)];
    const merged = (id: string, minutes: number, name: string, inboxId: string | null) =>
      ({ id, at: ago(minutes), kind: "merge", outcome: "done", subject: { kind: "item", ref: id, name }, words: `You merged ${name}`, group: { key: name, title: name }, discussionId: inboxId && THREAD_ID, inboxId }) as DecisionEntry;
    // A decision on a card that the author opened here is one of them.
    backend.entries = [merged("t1", 30, "Card vault", null), merged("t2", 10, "Card form", "merge:r2")];
    renderPage();
    const row = await screen.findByTestId("decision-row");
    const line = within(row).getByRole("button", { name: /^2 decisions on 2 topics\s*\d\d:\d\d – \d\d:\d\d$/ });
    expect(row).not.toHaveTextContent("Card vault");
    expect(screen.queryByTestId("decided-card")).toBeNull();
    await userEvent.click(line);
    expect(line).toHaveAttribute("aria-expanded", "true");
    expect(within(row).getByRole("region", { name: "Card vault" })).toHaveTextContent(/Merged$/);
    await press("Card form", row);
    expect(await screen.findByTestId("dashboard-side")).toHaveAttribute("data-kind", "change_request");
  });

  it("CTA-FR-PLDV, DSH-FR-JIHZ: the count of the tools stands beside the time, and the default agent shows no role", async () => {
    const calls = [{ tool: "read_file", state: "done", keyInput: "docs/HLD.md" }, { tool: "search", state: "done", keyInput: null }];
    const agent = (handle: string) => ({ kind: "agent" as const, agentId: handle, handle, title: "Software Architect" });
    backend.comments = [
      { ...said("gerald", "Card form is next.", 5), author: agent("Gerald"), toolCalls: calls as never },
      { ...said("gerald", "It waits for you.", 5), author: agent("Gerald"), toolCalls: calls.slice(0, 1) as never },
      { ...said("gerald", "I agree.", 4), author: agent("Helga"), toolCalls: calls.slice(0, 1) as never },
    ];
    renderPage();
    const count = await screen.findByRole("button", { name: "3 tools" });
    const [own, other] = screen.getAllByTestId("dds-message");
    expect(own).toContainElement(count);
    expect(own).not.toHaveTextContent("Software Architect");
    expect(other).toHaveTextContent("Software Architect");
    expect(within(other).getByRole("button", { name: "1 tool" })).toBeInTheDocument();
    expect(screen.queryByTestId("saved-activity-row")).toBeNull();
    await userEvent.click(count);
    expect(within(own).getByTestId("tool-call-list")).toHaveTextContent("docs/HLD.md");
  });

  it("DSH-FR-GTYY, DSH-FR-CBGK, DCC-FR-BFIX: an event that started a turn is a quiet line, and a thin line stands between two days", async () => {
    const event = { kind: "agent" as const, agentId: "synthesis", handle: "synthesis", title: "" };
    const text = "An event of the Factory started this turn. The author did not write, and does not wait for an answer.\n\n- The run of Velocity check made no step for 15 minutes.";
    backend.comments = [said("me", "What is next?", 60 * 24), { ...said("me", text, 5), author: event }, said("gerald", "I restarted it.", 4), { ...said("me", "The author decided on a card of this conversation.\n\n- The author merged Card form", 3), author: event }];
    renderPage();
    // The line that asks the agent to answer a decision is for the agent alone.
    expect(await screen.findByText("I restarted it.")).toBeInTheDocument();
    expect(screen.queryByText(/decided on a card/)).toBeNull();
    const line = (await screen.findByText("The run of Velocity check made no step for 15 minutes.")).closest("p, div")!;
    expect(line).toHaveTextContent(/^Event/);
    expect(screen.queryByText(/does not wait for an answer/)).toBeNull();
    expect(screen.getByText("Today")).toBeInTheDocument();
  });

  it("DCC-FR-QUUO, DCC-FR-JRZT, DCC-FR-PBFN: a queue proposal is a card under its comment, and its decision takes the place of the card", async () => {
    backend.comments = [said("me", "What is next?", 6), said("gerald", "Card form must wait.", 5)];
    const comment = backend.comments[1].id;
    backend.state = factoryState({
      queueProposals: [{ id: "qp1", change: [{ kind: "add_edge", from: "t1", to: "t2" }], agentId: "g", commentRef: comment, planRevision: "rev-1", at: ago(5) }] as never,
    });
    backend.answers.decide_queue_proposal = () => {
      backend.state = factoryState();
      backend.entries = [
        { id: "e1", at: ago(0), kind: "queue", outcome: "done", subject: { kind: "project", ref: null, name: "the queue" }, words: "You changed the order of the queue", discussionId: THREAD_ID, commentId: comment },
      ];
      return backend.state;
    };
    renderPage();
    await press("Reject…", await screen.findByTestId("queue-proposal-qp1"));
    await press("Reject", screen.getByTestId("queue-proposal-qp1"));
    await waitFor(() => expect(backend.calls("decide_queue_proposal")).toMatchObject([{ proposalId: "qp1", decidedAt: { discussionId: THREAD_ID, commentId: comment } }]));
    backend.emit("conversation-timeline-changed");
    expect(await screen.findByTestId("decided-card")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByTestId("queue-proposal-qp1")).toBeNull());
  });

  it("DCC-FR-WLMH, DCC-FR-BRCY, DCC-FR-DHZH: a comment shows the cards that it names, and after a decision the focus goes to the composer", async () => {
    const attachments = [{ kind: "decisionCards", items: [{ inboxId: "i6", title: "Beta" }] }] as never;
    backend.comments = [said("me", "What is next?", 6), said("gerald", "The limit stops new runs.", 5, { attachments })];
    backend.inbox = [inboxItem("i6", "cost_gate", { title: "Beta" })];
    backend.answers.resume_factory = () => {
      backend.inbox = [];
      return factoryState();
    };
    renderPage();
    const card = await screen.findByTestId("card-limit");
    expect(document.body).toHaveFocus();
    await press("Resume new runs", card);
    await waitFor(() => expect(screen.getByPlaceholderText("Message Gerald")).toHaveFocus());
    expect(backend.calls("resume_factory")).toEqual([{ decidedAt: { discussionId: THREAD_ID, commentId: backend.comments[1].id, inboxId: "i6" } }]);
    expect(logged).toContainEqual([["frontend"], "decided on a card", { kind: "resume", outcome: "done" }]);
  });

  it("DSH-FR-18: a conversation that cannot be opened says so, and Try again opens it", async () => {
    backend.answers.open_factory_discussion = refuse("io_failed");
    renderPage();
    expect(await screen.findByRole("alert")).toHaveTextContent("The conversation could not be opened.");
    delete backend.answers.open_factory_discussion;
    await press("Try again");
    expect(await screen.findByPlaceholderText(/What do you want to work on|Message Gerald/)).toBeInTheDocument();
  });

  it("DSH-FR-QJEY: a scroll to the top reads the earlier messages, which stand before the others", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    backend.earlier = 1;
    const early = said("me", "Which fraud rules?", 60);
    backend.answers.read_discussion_page = { discussion: { ...backend.thread(), comments: [] }, comments: [early], earlier: 0, later: 1 };
    renderPage();
    await screen.findByText("Card form is next.");
    const messages = () => screen.getByText("Card form is next.").closest(".comment-card__messages")!;
    // The page can still draw its parts, and then the list is another element.
    await waitFor(() => {
      fireEvent.scroll(messages());
      expect(backend.calls("read_discussion_page")).not.toEqual([]);
    });
    expect(await screen.findByText("Which fraud rules?")).toBeInTheDocument();
    expect(backend.calls("read_discussion_page")[0]).toMatchObject({ before: backend.comments[0].id });
    expect([...messages().querySelectorAll("[data-comment-id]")].map((el) => el.getAttribute("data-comment-id"))).toEqual([early.id, backend.comments[0].id]);
  });

  const questions = {
    setId: "qs1",
    discussionId: THREAD_ID,
    askedBy: { kind: "agent", agentId: "g", handle: "Gerald" },
    askedAt: ago(4),
    questions: [{ position: 1, text: "How often?", options: [{ position: 1, value: "Two times" }] }],
  };

  it("DSH-FR-WQTB, DSH-FR-NSQF: while a question waits, the author writes about something else, and the question stays", async () => {
    backend.comments = [said("gerald", "Card form needs one answer.", 4)];
    backend.answers.read_discussion_question_set = questions;
    renderPage();
    await screen.findByTestId("discussion-questions");
    expect(screen.queryByTestId("discussion-questions-composer-note")).toBeNull();
    const field = screen.getByPlaceholderText("Message Gerald");
    // The controls of a discussion composer: Attach before the text, and on the
    // same line the discard control, the microphone, and Send after it.
    await userEvent.type(field, "How do the tests run?");
    const row = field.closest(".comment-composer__row") as HTMLElement;
    const names = within(row).getAllByRole("button").map((b) => b.getAttribute("aria-label"));
    expect(names).toEqual(["Attach", "Cancel", "Voice mode", "Comment only", "Send"]);
    await press("Send");
    await waitFor(() => expect(backend.calls("add_comment")).toMatchObject([{ body: "How do the tests run?" }]));
    expect(screen.getByTestId("discussion-questions")).toHaveTextContent("How often?");
  });

  it("DCC-FR-PVGX: a question of an old topic names its day, and the author can drop it", async () => {
    backend.comments = [said("gerald", "Card form needs one answer.", 4)];
    backend.topics = [topic("tp1", { startedAt: ago(60 * 24 * 4) })];
    backend.answers.read_discussion_question_set = questions;
    backend.answers.drop_conversation_topic = topic("tp1", { state: "dropped" });
    renderPage();
    const block = await screen.findByTestId("discussion-questions");
    await waitFor(() => expect(block).toHaveTextContent("From Tuesday"));
    backend.answers.read_discussion_question_set = null;
    await press("Not needed any more", block);
    expect(backend.calls("drop_conversation_topic")).toEqual([{ topicId: "tp1" }]);
  });

  it("DSH-FR-17: a part that fails or never answers does not stop the conversation", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    backend.answers.get_factory_brief = refuse("io_failed");
    backend.answers.load_delivery_milestones = () => new Promise(() => {});
    renderPage();
    expect(await screen.findByText("Card form is next.")).toBeInTheDocument();
  });
});

describe("the pause", () => {
  it("DSH-FR-HELS, DSH-FR-NUTW, DSH-FR-RDFH, DSH-FR-IVLU: after 4 hours the messages wait behind one line, which shows them again", async () => {
    yesterday();
    backend.topics = [topic("tp1")];
    renderPage();
    const line = await screen.findByTestId("cut-line");
    expect(line).toHaveTextContent("Yesterday, Refunds in parts");
    expect(screen.getByTestId("rest")).toHaveTextContent("Saturday 26 December");
    expect(screen.getByPlaceholderText("What do you want to work on?")).toBeInTheDocument();
    expect(screen.queryByText("It changes the API.")).toBeNull();
    await userEvent.click(line);
    expect(await screen.findByText("It changes the API.")).toBeInTheDocument();
    expect(screen.queryByTestId("rest")).toBeNull();
    // The same pause does not cut it again.
    act(() => void window.dispatchEvent(new Event("focus")));
    expect(screen.getByText("It changes the API.")).toBeInTheDocument();
  });

  it("DSH-FR-HELS: the page looks at the pause when the window gets the focus", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    renderPage();
    await screen.findByText("Card form is next.");
    now = new Date(NOW.getTime() + 5 * 3_600_000);
    act(() => void window.dispatchEvent(new Event("focus")));
    expect(await screen.findByTestId("cut-line")).toBeInTheDocument();
  });

  it("DSH-FR-EIUY, DSH-FR-LQRT: Clear view hides the messages at any time, and a new message stands below the cut", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    renderPage();
    await screen.findByText("Card form is next.");
    await userEvent.click(screen.getByTestId("clear-view"));
    expect(await screen.findByTestId("rest")).toBeInTheDocument();
    // DSH-FR-JCWB: the control is gone, so the focus is in the composer.
    await waitFor(() => expect(screen.getByRole("textbox", { name: "What do you want to work on?" })).toHaveFocus());
    expect(screen.queryByText("Card form is next.")).toBeNull();
    expect(screen.queryByTestId("clear-view")).toBeNull();
    backend.comments = [...backend.comments, said("gerald", "The run ended.", -1)];
    backend.emit("discussion-changed", backend.thread());
    expect(await screen.findByText("The run ended.")).toBeInTheDocument();
    expect(screen.queryByText("Card form is next.")).toBeNull();
    // DSH-FR-NUTW: the line of the cut names the day, so no second line does.
    expect(screen.getByTestId("cut-line")).toHaveTextContent("Today");
    expect(screen.queryByTestId("dds-day-divider")).toBeNull();
  });

  it("DSH-FR-NUTW, DSH-FR-CBGK: the line of a new day stands under the line of the cut", async () => {
    yesterday();
    renderPage();
    await screen.findByTestId("cut-line");
    backend.comments = [...backend.comments, said("me", "What is next?", -1)];
    backend.emit("discussion-changed", backend.thread());
    const day = await screen.findByTestId("dds-day-divider");
    expect(day).toHaveTextContent("Today");
    expect(screen.getByTestId("cut-line").compareDocumentPosition(day)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  });
});

describe("the parts at rest", () => {
  it("DSH-FR-BGUK, DSH-FR-KPEZ, DCC-FR-UOJW: a row that waits for the author opens its card in the conversation", async () => {
    yesterday();
    backend.inbox = [inboxItem("i6", "cost_gate", { title: "Beta" })];
    backend.reminders = [{ noteId: "n1", text: "Ask legal", entity: null, at: ago(60) }];
    renderPage();
    const changes = await screen.findByTestId("changes");
    expect(changes).toHaveTextContent("Since yesterday");
    await press("Ask legal", changes);
    expect(onOpenNotes).toHaveBeenCalledOnce();
    await press("The limit is reached", changes);
    expect(within(await screen.findByTestId("current-card")).getByTestId("card-limit")).toBeInTheDocument();
    expect(screen.queryByTestId("rest")).toBeNull();
    await press("Close this card");
    expect(screen.queryByTestId("current-card")).toBeNull();
  });

  it("DCC-FR-UOJW, DCC-FR-PBFN: the current card gives way to its decided line, and to the card of a comment", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    backend.inbox = [inboxItem("cost_gate", "cost_gate", { title: "Beta" })];
    backend.answers.resume_factory = () => {
      backend.inbox = [];
      backend.entries = [
        { id: "e1", at: ago(0), kind: "resume", outcome: "done", subject: { kind: "project", ref: null, name: "the project" }, words: "You resumed new runs", discussionId: THREAD_ID, inboxId: "cost_gate" },
      ];
      return factoryState();
    };
    renderPage();
    await screen.findByText("Card form is next.");
    const open = async () => {
      act(() => requestDashboardAttention(true));
      await userEvent.click(await within(await screen.findByRole("complementary", { name: "Waits for you" })).findByRole("button", { name: /Decide/ }));
      return screen.findByTestId("current-card");
    };
    // A comment that names the same item shows the card in place of the current one.
    await open();
    const attachments = [{ kind: "decisionCards", items: [{ inboxId: "cost_gate", title: "Beta" }] }] as never;
    backend.comments = [...backend.comments, said("gerald", "The limit stops new runs.", 0, { attachments })];
    backend.emit("discussion-changed", backend.thread());
    await waitFor(() => expect(screen.queryByTestId("current-card")).toBeNull());
    expect(screen.getAllByTestId("card-limit")).toHaveLength(1);
    // With no such comment, the decided line stands in its place, one time.
    cleanup();
    backend.comments = backend.comments.slice(0, 1);
    renderPage();
    await screen.findByText("Card form is next.");
    await press("Resume new runs", await open());
    backend.emit("conversation-timeline-changed");
    await waitFor(() => expect(screen.queryByTestId("current-card")).toBeNull());
    expect(screen.getByTestId("decision-line")).toHaveTextContent("You resumed new runs");
  });

  it("DSH-FR-JVXV, DSH-FR-JNMK, DSH-FR-YTLV, DSH-FR-JWNA: an open topic continues, opens its thread, or is dropped", async () => {
    yesterday();
    const { comments } = backend;
    backend.topics = [
      topic("tp1", { lastCommentId: comments[1].id }),
      topic("tp2", { title: "Window", discussionId: "d9", place: "payments-hld.md", startedAt: ago(60 * 24 * 4), lastAt: ago(60 * 30) }),
    ];
    backend.answers.drop_conversation_topic = ({ topicId }: { topicId: string }) => {
      backend.topics = backend.topics.filter((t) => t.id !== topicId);
      return topic(topicId, { state: "dropped" });
    };
    renderPage();
    const open = await screen.findByTestId("still-open");
    expect([...open.querySelectorAll("li")].map((li) => li.querySelector(".dash-open__text")?.textContent)).toEqual([
      "Refunds in parts since yesterday",
      "Window since Tuesday, in payments-hld.md",
    ]);
    await press("Continue: Window", open);
    expect(onRevealDiscussion).toHaveBeenCalledWith("d9");
    await press("More for Window", open);
    await userEvent.click(screen.getByRole("menuitem", { name: "Not needed any more" }));
    await waitFor(() => expect(within(open).queryByText("Window", { exact: false })).toBeNull());
    await press("Continue: Refunds in parts", open);
    expect(await screen.findByText("It changes the API.")).toBeInTheDocument();
  });

  it("DSH-FR-KZMY: the visit ends one time, when the author posts", async () => {
    yesterday();
    renderPage();
    await screen.findByTestId("rest");
    await waitFor(() => expect(backend.calls("get_factory_brief").length).toBeGreaterThan(0));
    await userEvent.type(await screen.findByRole("textbox", { name: /./ }), "Go on");
    await press(/^(Send|Post|Reply)/);
    await waitFor(() => expect(backend.calls("add_comment")).toMatchObject([{ discussionId: THREAD_ID, body: "Go on" }]));
    await waitFor(() => expect(backend.calls("mark_factory_brief_seen")).toEqual([{ at: NOW.toISOString() }]));
    cleanup();
    expect(backend.calls("mark_factory_brief_seen")).toHaveLength(1);
    // With no message and no decision, the visit ends when the author leaves the page.
    renderPage();
    await screen.findByTestId("changes").catch(() => screen.findByTestId("dashboard"));
    await waitFor(() => expect(backend.calls("get_factory_brief").length).toBeGreaterThan(1));
    await screen.findByText("Go on");
    cleanup();
    expect(backend.calls("mark_factory_brief_seen")).toHaveLength(2);
  });

  it("DSH-FR-CCGI, PRL-FR-DSEZ: a new project, whose conversation holds the opening line alone, starts with a text of the agent", async () => {
    backend.comments = [said("gerald", "This is the discussion of the project.", 5, { author: { kind: "agent", agentId: "synthesis", handle: "synthesis" } })];
    Object.assign(backend.answers, {
      load_hld_index: { files: [], duplicates: [] },
      get_delivery_source: { kind: "none", reason: "no_source" },
      load_delivery_milestones: { source: { kind: "none", reason: "no_source" }, planName: null, milestones: [], readAt: null, stale: false },
    });
    renderPage();
    await press("Read the documents", await screen.findByTestId("rest").then(async (el) => (await within(el).findByRole("button", { name: "Read the documents" })).parentElement!));
    await waitFor(() => expect(backend.calls("add_comment")[0]?.body).toMatch(/^Read the documents/));
  });
});

describe("requests of other surfaces", () => {
  it("DSH-FR-IIZX: a request for a comment removes the cut, reads the part around it, and offers the way back", async () => {
    yesterday();
    const far = said("me", "Which fraud rules?", 60 * 24 * 60);
    const height = vi.spyOn(Element.prototype, "scrollHeight", "get").mockReturnValue(2000);
    // jsdom has no layout: the message stands far above the foot of the list.
    Element.prototype.scrollIntoView = function () {
      const list = this.closest(".comment-card__messages");
      if (list) list.scrollTop = 100;
    };
    backend.answers.read_discussion_page = { discussion: { ...backend.thread(), comments: [] }, comments: [far], earlier: 0, later: 40 };
    renderPage();
    await screen.findByTestId("rest");
    act(() => requestDashboardComment(far.id));
    expect(await screen.findByText("Which fraud rules?")).toBeInTheDocument();
    expect(backend.calls("read_discussion_page")[0]).toMatchObject({ discussionId: THREAD_ID, around: far.id });
    await waitFor(() => expect(document.querySelector(`[data-comment-id="${far.id}"]`)).toHaveAttribute("data-found", "true"));
    // The list knows its new place at once, so content that grows does not take it back to its foot.
    expect(getDiscussionSession(THREAD_ID).atTail).toBe(false);
    height.mockRestore();
    delete (Element.prototype as Partial<Element>).scrollIntoView;
    await press("Back to today");
    expect(await screen.findByText("It changes the API.")).toBeInTheDocument();
  });

  it("TLN-FR-MLBS, TLN-FR-YOEH, DSH-FR-RNTX: the marks are read again on a change, and a mark with no comment opens its subject in the side", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    renderPage();
    await screen.findByText("Card form is next.");
    expect(screen.queryByTestId("timeline")).toBeNull();
    backend.entries = [{ id: "e1", at: ago(1), kind: "go", outcome: "done", subject: { kind: "milestone", ref: "m1", name: "Beta" }, words: "You gave the Go for Beta" }];
    backend.timeline = [
      { date: "2026-12-26", firstCommentId: backend.comments[0].id, marks: [{ kind: "decided", title: "You gave the Go for Beta", detail: "", at: ago(1), commentId: null, entryId: "e1", topicId: null }] },
    ];
    backend.emit("conversation-timeline-changed");
    await userEvent.click(await screen.findByRole("button", { name: /Decided. You gave the Go for Beta/ }));
    expect(await screen.findByTestId("dashboard-side")).toHaveAttribute("data-kind", "milestone");
  });

  it("DSH-FR-IIZX: a second request waits for the part that is read, and is not lost", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    const [one, two] = [said("me", "Which fraud rules?", 60 * 24 * 60), said("me", "Which countries?", 60 * 24 * 90)];
    const waiting: (() => void)[] = [];
    backend.answers.read_discussion_page = ({ around }: { around: string }) =>
      new Promise((resolve) =>
        waiting.push(() => resolve({ discussion: { ...backend.thread(), comments: [] }, comments: [around === one.id ? one : two], earlier: 9, later: 9 })),
      );
    renderPage();
    await screen.findByText("Card form is next.");
    act(() => requestDashboardComment(one.id));
    act(() => requestDashboardComment(two.id));
    await waitFor(() => expect(waiting).toHaveLength(1));
    waiting[0]();
    await waitFor(() => expect(waiting).toHaveLength(2));
    waiting[1]();
    expect(await screen.findByText("Which countries?")).toBeInTheDocument();
  });

  it("TLN-FR-YOEH: an old decision with no comment opens its subject, also before the part that is held", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    const at = ago(60 * 24 * 9);
    backend.entries = [{ id: "e1", at, kind: "go", outcome: "done", subject: { kind: "milestone", ref: "m1", name: "Beta" }, words: "You gave the Go for Beta" }];
    backend.timeline = [
      { date: "2026-12-17", firstCommentId: null, marks: [{ kind: "decided", title: "You gave the Go for Beta", detail: "", at, commentId: null, entryId: "e1", topicId: null }] },
    ];
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: /Decided. You gave the Go for Beta/ }));
    expect(await screen.findByTestId("dashboard-side")).toHaveAttribute("data-kind", "milestone");
  });

  it("TLN-FR-YOEH, CTL-FR-WHEW: the mark of a topic that was decided in a thread opens that thread", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    backend.timeline = [
      { date: "2026-12-26", firstCommentId: null, marks: [{ kind: "decided", title: "Late-refund error code", detail: "", at: ago(1), commentId: null, entryId: null, topicId: "tp9", discussionId: "d-api" }] },
    ];
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: /Decided. Late-refund error code/ }));
    expect(onRevealDiscussion).toHaveBeenCalledWith("d-api");
  });

  it("DSH-FR-EWBC: a question from the search is a message of the author, and a refused one waits in the composer", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    renderPage();
    await screen.findByText("Card form is next.");
    act(() => requestDashboardAsk("What blocks Beta?"));
    await waitFor(() => expect(backend.calls("add_comment")).toMatchObject([{ body: "What blocks Beta?" }]));
    expect(screen.getByPlaceholderText("Message Gerald")).toHaveFocus();
    backend.answers.add_comment = refuse("io_failed");
    act(() => requestDashboardAsk("And GA?"));
    await waitFor(() => expect(screen.getByPlaceholderText("Message Gerald")).toHaveValue("And GA?"));
  });

  it("GPR-FR-EQEN, INB-FR-JHVC, INB-FR-MMGR: the control of the agent opens what waits, and a row opens its card", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    backend.inbox = [inboxItem("i6", "cost_gate", { title: "Beta" })];
    renderPage();
    await screen.findByText("Card form is next.");
    act(() => requestDashboardAttention(true));
    const side = await screen.findByRole("complementary", { name: "Waits for you" });
    await userEvent.click(await within(side).findByRole("button", { name: /Decide/ }));
    expect(await screen.findByTestId("current-card")).toBeInTheDocument();
  });

  it("CFP-FR-OJZC, INB-FR-HOTX, CFP-FR-GDMT, CFP-FR-YMCK: the row of the conflicts opens the panel in the side, and Discuss makes a conflict the subject", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    publishProjectAgents([{ ...projectAgent("Gerald", "g"), scope: "builtin" }]);
    backend.answers.list_synthesis_conflicts = listOf([conflictOf({ suggestion: { use: "in_use", reason: "It is the limit of the plan." } })]);
    backend.inbox = [inboxItem("c", "conflict", { title: "Anna Weber", conflict: { open: 1, suggested: 1 } })];
    renderPage();
    act(() => requestDashboardAttention(true));
    const side = await screen.findByRole("complementary", { name: "Waits for you" });
    await userEvent.click(await within(side).findByRole("option", { name: /1 conflict with Anna Weber/ }));
    const panel = await screen.findByRole("complementary", { name: "1 conflict with Anna" });
    await waitFor(() => expect(within(panel).getByRole("heading", { level: 3 })).toHaveFocus());
    expect(screen.queryByTestId("current-card")).not.toBeInTheDocument();
    await userEvent.click(within(panel).getByRole("button", { name: "Discuss" }));
    expect(screen.getByPlaceholderText("Message Gerald")).toHaveFocus();
  });
});

describe("the side", () => {
  it("DSD-FR-NDVV, DSH-FR-VJQK: a document that the agent made for the author opens, and its line opens it again", async () => {
    backend.comments = [said("me", "Write the design of the server.", 5)];
    renderPage();
    await screen.findByText("Write the design of the server.");
    const toolCalls = [
      { tool: "create_document", keyInput: "README.md", state: "failed" },
      { tool: "create_document", keyInput: "server/HLD.md", state: "done" },
    ] as never;
    backend.comments = [...backend.comments, said("gerald", "The first text is there.", -1, { toolCalls })];
    backend.emit("discussion-changed", backend.thread());
    expect(await screen.findByTestId("document-view")).toHaveTextContent("server/HLD.md");
    await userEvent.click(screen.getByTestId("side-close"));
    const line = screen.getByTestId("created-document");
    expect(line).toHaveTextContent("New document server/HLD.md");
    await press("server/HLD.md", line);
    expect(await screen.findByTestId("document-view")).toBeInTheDocument();
  });

  it("DSD-FR-NDVV, DPR-FR-QMTA, DPR-FR-BPCL, INB-FR-LFYP: a plan that the author asked for opens beside its card, and its row in the list opens it again", async () => {
    backend.comments = [said("me", "Plan the refresh.", 5)];
    const rows = [createRow("f", "Model lists", {}, { body: "Read the lists at start." }), taskRow("t", "Refresh", "Read each list.")];
    Object.assign(rows[1].fields, { parentRow: "f" });
    backend.answers.list_map_plan_proposals = [proposal(rows, { id: "pp-1", discussionId: THREAD_ID })];
    backend.answers.preview_factory_go = { seen: [], creates: [], approves: [], startsNow: ["t"], waits: [], leftOut: [], overlaps: [] };
    renderPage();
    await screen.findByText("Plan the refresh.");
    const plan = [{ kind: "mapPlanProposal", proposalId: "pp-1" }] as never;
    backend.comments = [...backend.comments, said("gerald", "Here it is.", 0, { attachments: plan })];
    backend.emit("discussion-changed", backend.thread());
    const page = await screen.findByTestId("proposal-page");
    expect(page).toHaveTextContent("Read each list.");
    expect(within(screen.getByTestId("dashboard-side")).getByRole("heading", { level: 2 })).toHaveTextContent("Model lists");
    // One primary act on the screen, and it is the one of the page.
    expect(await within(page).findByRole("button", { name: "Go" })).toBeEnabled();
    expect(within(screen.getByTestId("proposal-card")).queryByRole("button", { name: "Go" })).toBeNull();
    await userEvent.click(screen.getByTestId("side-close"));
    expect(await within(screen.getByTestId("proposal-card")).findByRole("button", { name: "Go" })).toBeEnabled();
    // A later comment of the same proposal takes the card, so there is one Go.
    const changed = [{ kind: "mapPlanProposal", proposalId: "pp-1", update: { changed: 1, added: 0, withdrawn: 0 } }] as never;
    backend.comments = [...backend.comments, said("gerald", "Changed.", -1, { attachments: changed })];
    backend.emit("discussion-changed", backend.thread());
    await press("Model lists", await screen.findByTestId("proposal-card-earlier"));
    expect(await screen.findByTestId("proposal-page")).toBeInTheDocument();
    await userEvent.click(screen.getByTestId("side-close"));
    expect(screen.getAllByTestId("proposal-card")).toHaveLength(1);
    backend.inbox = [inboxItem("i1", "go", { title: "Model lists", go: { scope: { kind: "package", discussionId: THREAD_ID, proposalId: "pp-1", rowKey: "f" }, approves: [], starts: [], withoutTask: 1 } as never })];
    backend.emit("factory-inbox-changed");
    act(() => requestDashboardAttention(true));
    await userEvent.click(await within(await screen.findByRole("complementary", { name: "Waits for you" })).findByRole("button", { name: "Review and go" }));
    expect(await screen.findByTestId("proposal-page")).toBeInTheDocument();
  });

  it("DCC-FR-WYWI: edits that a later comment names again have one card, there, and the name of the earlier line goes to it", async () => {
    const path = "docs/HLD.md";
    const edits = promptProposal({ id: "pp-1", artifactId: path, path });
    backend.answers.list_prompt_change_proposals = [edits];
    backend.answers.load_prompt_change_proposal_hunks = { hunks: [], resolutions: [], checksum: "c", legacy: false };
    backend.answers.get_edit_destinations = placesOf(TASK);
    const first = said("gerald", "I changed the HLD.", 5, { attachments: [{ kind: "promptProposal", proposalId: "pp-1", artifactId: path, path }] as never });
    const again = said("gerald", "Here it is again.", 1, { attachments: [{ kind: "decisionCards", items: [{ inboxId: "hld_hunk:pp-1", title: "docs/HLD.md" }] }] as never });
    const between = said("me", "Show me the edit again.", 3);
    backend.comments = [first, between, again];
    renderPage();
    const card = await screen.findByTestId("card-edits");
    const line = screen.getByTestId("card-earlier");
    const request = screen.getByText("Show me the edit again.");
    expect(line.compareDocumentPosition(request) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(request.compareDocumentPosition(card) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(line).toHaveTextContent("Proposed edits in HLD.md");
    const target = document.querySelector<HTMLElement>(`[data-comment-id="${again.id}"]`)!;
    target.scrollIntoView = vi.fn();
    await press("HLD.md", line);
    expect(target.scrollIntoView).toHaveBeenCalledOnce();
  });

  it("INB-FR-LFYP, DPR-FR-WVMJ: a proposal that another discussion holds opens its page, and no roadmap", async () => {
    const row = { ...taskRow("t", "Node version", "Use one Node version."), fields: { name: "Node version", body: "Use one Node version.", item: { id: "f1", name: "Docs", kind: "feature" } } } as never;
    backend.answers.list_map_plan_proposals = [proposal([row], { id: "pp-2", discussionId: "other" })];
    backend.inbox = [inboxItem("i1", "go", { title: "Node version", proposalRef: { kind: "plan", id: "pp-2", discussionId: "other" } })];
    renderPage();
    act(() => requestDashboardAttention(true));
    await userEvent.click(await within(await screen.findByRole("complementary", { name: "Waits for you" })).findByRole("button", { name: "Review" }));
    expect(await screen.findByTestId("proposal-page")).toHaveTextContent("Use one Node version.");
    expect(backend.calls("list_map_plan_proposals")).toContainEqual({ discussionId: "other" });
    expect(backend.calls("open_factory_discussion").filter((c) => (c.target as { surface: string }).surface === "roadmap")).toEqual([]);
    // The message goes to the discussion of the proposal, and starts the turn of the agent.
    const said_ = said("me", "@Gerald About \"Node version\": Use 26.", 0);
    backend.answers.add_comment = { ...backend.thread(), id: "other", comments: [said_] };
    await press("Discuss Node version");
    await userEvent.type(screen.getByRole("textbox", { name: "Message about Node version" }), "Use 26.");
    await press("Send", screen.getByTestId("proposal-page"));
    await waitFor(() => expect(backend.calls("add_comment")).toMatchObject([{ discussionId: "other", body: '@Gerald About "Node version": Use 26.' }]));
    await waitFor(() => expect(backend.calls("dispatch_agent_turn")).toMatchObject([{ nickname: "Gerald", triggerCommentId: said_.id }]));
  });

  it("DCC-FR-QUUO, DPR-FR-ZGNI, DCC-FR-JOVB: the agent brings a proposal of another discussion, and the author decides it on its card", async () => {
    const row = { ...taskRow("t", "Task coverage check", "Check the tasks."), fields: { name: "Task coverage check", body: "Check the tasks.", item: { id: "f1", name: "Docs", kind: "feature" } } } as never;
    const held = { ...proposal([row], { id: "pp-2", discussionId: "other" }), owner: { target: { kind: "artifact", artifactId: "docs/HLD.md" } } };
    backend.answers.list_map_plan_proposals = [held];
    backend.inbox = [inboxItem("go:plan:pp-2", "go", { title: "Task coverage check", proposalRef: { kind: "plan", id: "pp-2", discussionId: "other" } })];
    const attachments = [{ kind: "decisionCards", items: [{ inboxId: "go:plan:pp-2", title: "Task coverage check" }] }] as never;
    backend.comments = [said("me", "Is it still relevant?", 5), said("gerald", "Reject it.", 4, { attachments })];
    renderPage();
    const card = await screen.findByTestId("proposal-card");
    expect(card).toHaveTextContent("FromThe discussion of HLD.md");
    expect(within(card).getByRole("button", { name: "Read it all" })).toBeEnabled();
    backend.answers.reject_map_plan_rows = () => {
      const rejected = { ...held, rows: [{ ...(row as object), state: "rejected" }] };
      backend.answers.list_map_plan_proposals = [rejected];
      return rejected;
    };
    backend.answers.add_comment = { ...backend.thread(), id: "other", comments: [said("me", "@Gerald It exists.", 0)] };
    await userEvent.click(await within(card).findByRole("button", { name: "Reject…" }));
    await userEvent.type(within(card).getByRole("textbox"), "It exists.");
    await press("Reject", card);
    await waitFor(() => expect(backend.calls("reject_map_plan_rows")).toMatchObject([{ discussionId: "other", proposalId: "pp-2", rowKeys: ["t"] }]));
    await waitFor(() => expect(backend.calls("add_comment")).toMatchObject([{ discussionId: "other", body: "@Gerald It exists." }]));
    const decided = await screen.findByTestId("proposal-card-decided");
    expect(decided).toHaveTextContent("Rejected Task coverage check");
    await press("Task coverage check", decided);
    expect(await screen.findByTestId("proposal-page")).toHaveTextContent("Check the tasks.");
  });

  it("DSD-FR-NDVV, DSH-FR-HRTU, DSD-FR-VBZO, DSH-FR-SWAI: edits that the author asked for open their document, and other edits do not", async () => {
    backend.comments = [said("me", "Update the HLD.", 5)];
    renderPage();
    await screen.findByText("Update the HLD.");
    const edits = [{ kind: "promptProposal", proposalId: "p1", artifactId: "docs/HLD.md", path: "docs/HLD.md" }] as never;
    backend.answers.list_prompt_change_proposals = [];
    backend.comments = [...backend.comments, said("gerald", "Done.", 0, { attachments: edits })];
    backend.emit("discussion-changed", backend.thread());
    expect(await screen.findByTestId("document-view")).toHaveTextContent("docs/HLD.md");
    // The conversation keeps its place, and the side stands after it (DSH-FR-HRTU).
    expect(screen.getByTestId("dashboard").lastElementChild).toBe(screen.getByTestId("dashboard-side"));
    await userEvent.click(screen.getByTestId("side-close"));
    const arrives = async (comment: ReturnType<typeof said>) => {
      backend.comments = [...backend.comments, comment];
      backend.emit("discussion-changed", backend.thread());
      await waitFor(() => expect(document.querySelector(`[data-comment-id="${comment.id}"]`)).toBeInTheDocument());
    };
    // Edits that nobody asked for open nothing.
    await arrives(said("gerald", "One more.", -1, { attachments: edits }));
    expect(screen.queryByTestId("dashboard-side")).toBeNull();
    // The author asks, opens the document, and closes it while the agent works: it stays closed.
    await arrives(said("me", "Now the API.", -2));
    await userEvent.click(within(screen.getByTestId("project-line")).getByRole("button", { name: /^Beta/ }));
    await userEvent.click(await screen.findByTestId("side-close"));
    await arrives(said("gerald", "The API too.", -3, { attachments: edits }));
    expect(screen.queryByTestId("dashboard-side")).toBeNull();
    // For the next request it opens again.
    await arrives(said("me", "And the names.", -4));
    await arrives(said("gerald", "The names.", -5, { attachments: edits }));
    await userEvent.click(await screen.findByTestId("side-close"));
    // A jump and the way back bring no new edits.
    const far = said("me", "Which fraud rules?", 60 * 24 * 60);
    backend.answers.read_discussion_page = { discussion: { ...backend.thread(), comments: [] }, comments: [far], earlier: 0, later: 40 };
    act(() => requestDashboardComment(far.id));
    await screen.findByText("Which fraud rules?");
    await press("Back to today");
    await screen.findByText("The names.");
    expect(screen.queryByTestId("dashboard-side")).toBeNull();
    // The records name the kind of the thing, and no file and no message.
    expect(logged.map(([, message, fields]) => [message, fields])).toContainEqual(["dashboard side closed", { kind: "document" }]);
    expect(JSON.stringify(logged.filter(([, message]) => String(message).includes("dashboard")))).not.toMatch(/HLD\.md|Update the HLD|One more/);
  });

  it("DSD-FR-FQJN, DSD-FR-FXZT, PRL-FR-IZUO, PRL-FR-CFOE: a stop opens in the side, Escape closes it, and the splitter moves with the keys", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    renderPage();
    await screen.findByText("Card form is next.");
    const line = screen.getByTestId("project-line");
    const beta = await within(line).findByRole("button", { name: /^Beta/ });
    await userEvent.click(beta);
    const side = await screen.findByTestId("dashboard-side");
    expect(within(side).getByRole("heading", { name: "Beta" })).toBeInTheDocument();
    expect(beta).toHaveAttribute("aria-current");
    const split = within(side).getByRole("separator", { name: "Width of the side" });
    const width = Number(split.getAttribute("aria-valuenow"));
    fireEvent.keyDown(split, { key: "ArrowLeft" });
    expect(Number(split.getAttribute("aria-valuenow"))).toBeGreaterThan(width);
    fireEvent.keyDown(split, { key: "Escape" });
    expect(screen.queryByTestId("dashboard-side")).toBeNull();
    expect(beta).toHaveFocus();
    // WebKit gives a clicked button no focus. The focus returns to it all the same.
    act(() => beta.blur());
    fireEvent.click(beta);
    const again = within(await screen.findByTestId("dashboard-side")).getByRole("separator", { name: "Width of the side" });
    act(() => again.focus());
    fireEvent.keyDown(again, { key: "Escape" });
    expect(beta).toHaveFocus();
  });

  it("DSD-FR-BRPV: a file that is gone closes the side, and it opens again after it came back", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    backend.entries = [{ id: "e1", at: ago(1), kind: "edits", outcome: "done", subject: { kind: "file", ref: "docs/HLD.md", name: "HLD.md" }, words: "You accepted 1 edit in HLD.md" }];
    renderPage();
    const line = await screen.findByTestId("decision-line");
    await press("HLD.md", line);
    await screen.findByTestId("document-view");
    const read = backend.answers.load_artifact_contents_by_id;
    backend.answers.load_artifact_contents_by_id = refuse("artifact_not_found");
    backend.emit("project-tree-changed", {});
    expect(await screen.findByText("HLD.md is no longer in the project.")).toBeInTheDocument();
    expect(screen.queryByTestId("dashboard-side")).toBeNull();
    if (read === undefined) delete backend.answers.load_artifact_contents_by_id;
    await press("HLD.md", line);
    expect(await screen.findByTestId("document-view")).toBeInTheDocument();
    expect(screen.queryByText("HLD.md is no longer in the project.")).toBeNull();
  });

  it("DSD-FR-NELW, DSH-FR-ODRO: a row of a milestone becomes the subject of the next message, which carries it one time", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    renderPage();
    await screen.findByText("Card form is next.");
    await userEvent.click(await within(screen.getByTestId("project-line")).findByRole("button", { name: /^Beta/ }));
    await press("Actions of Card form", await screen.findByTestId("dashboard-side"));
    await userEvent.click(screen.getByRole("menuitem", { name: "Ask Gerald" }));
    expect(screen.getByTestId("composer-subject")).toHaveTextContent("Card form");
    await userEvent.type(screen.getByPlaceholderText("Message Gerald"), "Why does it wait?");
    await press(/^(Send|Post|Reply)/);
    await waitFor(() => expect(backend.calls("add_comment")).toMatchObject([{ body: "Why does it wait?", selection: { itemId: "t2" } }]));
    await waitFor(() => expect(screen.queryByTestId("composer-subject")).toBeNull());
  });

  it("DSD-FR-RKKA: a document opens in its tab with the conversation of the project", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    backend.entries = [{ id: "e1", at: ago(1), kind: "edits", outcome: "done", subject: { kind: "file", ref: "docs/HLD.md", name: "HLD.md" }, words: "You accepted 1 edit in HLD.md" }];
    renderPage();
    await press("HLD.md", await screen.findByTestId("decision-line"));
    await press("Open in a tab", await screen.findByTestId("dashboard-side"));
    expect(onOpenFile).toHaveBeenCalledWith("docs/HLD.md");
    expect(editorViewOf("docs/HLD.md")).toBe("project");
  });

  it("DSD-FR-BRPV: a thing that leaves the plan closes the side with one line", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    renderPage();
    await screen.findByText("Card form is next.");
    await userEvent.click(await within(screen.getByTestId("project-line")).findByRole("button", { name: /^GA/ }));
    await screen.findByTestId("dashboard-side");
    backend.answers.load_delivery_milestones = {
      source: { kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" },
      planName: "Plan",
      milestones: [{ itemId: "m1", name: "Beta", due: null, release: "R1", current: true }],
      readAt: null,
      stale: false,
    };
    backend.emit("factory-changed");
    expect(await screen.findByText("GA is no longer in the plan.")).toBeInTheDocument();
    expect(screen.queryByTestId("dashboard-side")).toBeNull();
  });
});

describe("what the agent did while the author was away", () => {
  const seenAt = (at: string) => ({ factoryView: { conversationRead: at } });
  const gerald = { load_default_agent: () => ({ agent: { nickname: "Gerald", identity: "o1" } }) };
  beforeEach(() => void vi.spyOn(document, "hasFocus").mockReturnValue(true));
  afterEach(() => void vi.restoreAllMocks());

  it("DSH-FR-NLRW, DSH-FR-JIEE, DSH-FR-LKHX: new messages stand below a line, the cut stands before them, and the page keeps that it showed them", async () => {
    backend.comments = [
      said("me", "Good night.", 60 * 14),
      said("gerald", "Good night.", 60 * 14),
      said("gerald", "The run stopped, so I started it again.", 60 * 7),
      said("gerald", "Refund API waits for you.", 60 * 5),
    ];
    backend.layout = seenAt(backend.comments[1].createdAt);
    renderPage();
    const line = await screen.findByTestId("new-messages");
    expect(line).toHaveTextContent("2 new messages");
    expect(screen.getByTestId("cut-line")).toBeInTheDocument();
    expect(screen.queryByText("Good night.")).toBeNull();
    expect(line.compareDocumentPosition(screen.getByText(/started it again/))).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    await waitFor(() =>
      expect(JSON.stringify(backend.calls("save_layout_preferences").pop())).toContain(`"conversationRead":"${backend.comments[3].createdAt}"`),
    );
    // DSH-FR-NLRW: the answer of the author ends it.
    backend.comments = [...backend.comments, said("me", "Thanks.", 0)];
    backend.emit("discussion-changed", backend.thread());
    await waitFor(() => expect(screen.queryByTestId("new-messages")).toBeNull());
  });

  it("DSH-FR-LKHX, DSH-FR-NLRW: a message that comes while the window has no focus is new when the author comes back", async () => {
    const saved = () => JSON.stringify(backend.calls("save_layout_preferences"));
    backend.comments = [said("me", "Good night.", 9), said("gerald", "Sleep well.", 8)];
    backend.layout = seenAt(backend.comments[1].createdAt);
    renderPage();
    await screen.findByText("Sleep well.");
    vi.mocked(document.hasFocus).mockReturnValue(false);
    backend.comments = [...backend.comments, said("gerald", "The run stopped.", 1)];
    backend.emit("discussion-changed", backend.thread());
    await screen.findByText("The run stopped.");
    expect(screen.queryByTestId("new-messages")).toBeNull();
    expect(saved()).not.toContain(backend.comments[2].createdAt);
    vi.mocked(document.hasFocus).mockReturnValue(true);
    act(() => void window.dispatchEvent(new Event("focus")));
    expect(await screen.findByTestId("new-messages")).toHaveTextContent("1 new message");
    await waitFor(() => expect(saved()).toContain(backend.comments[2].createdAt));
  });

  it("CTA-FR-YSNS: the row of a running turn shows its text as it comes", async () => {
    backend.comments = [said("gerald", "Hello.", 9), said("me", "What is next?", 8)];
    const turn = { id: "t7", agentId: "g", nickname: "Gerald", state: "running", startedAt: ago(1), activeToolCalls: [], toolCalls: [], origin: { discussionId: THREAD_ID, target: { kind: "factory", surface: "floor", subject: null } } };
    backend.answers = { list_agent_turns: () => [turn] };
    renderPage();
    const row = await screen.findByTestId("dds-transient");
    expect(row).toHaveTextContent("thinking");
    act(() =>
      foldLiveBatch({ turnId: "t7", discussionId: THREAD_ID, number: 0, events: [{ type: "TEXT_MESSAGE_START", messageId: "m" }, { type: "TEXT_MESSAGE_CONTENT", messageId: "m", delta: "Card form." }] }),
    );
    expect(within(row).getByTestId("live-answer")).toHaveTextContent("Card form.");
    expect(within(row).getByTestId("dds-transient-status")).toHaveTextContent("writing");
  });

  it("DSH-FR-LKHX: a message that comes while the page has the focus is not new", async () => {
    backend.comments = [said("me", "Hello.", 9), said("gerald", "Hello.", 8)];
    renderPage();
    await screen.findAllByText("Hello.");
    backend.comments = [...backend.comments, said("gerald", "One more thing.", 0)];
    backend.emit("discussion-changed", backend.thread());
    await screen.findByText("One more thing.");
    act(() => void window.dispatchEvent(new Event("focus")));
    expect(screen.queryByTestId("new-messages")).toBeNull();
  });

  it("DSH-FR-BSZP: a message that lost its answer can be asked again, one time", async () => {
    backend.comments = [said("gerald", "Hello.", 9), said("me", "What is next?", 8)];
    let answer: (turn: unknown) => void = () => {};
    backend.answers = { dispatch_agent_turn: () => new Promise((resolve) => (answer = resolve)) };
    renderPage();
    const line = await screen.findByTestId("unanswered");
    expect(line).toHaveTextContent("Gerald did not answer this.");
    await userEvent.click(within(line).getByRole("button", { name: "Ask again" }));
    expect(screen.queryByTestId("unanswered")).toBeNull();
    expect(backend.calls("dispatch_agent_turn")).toEqual([
      expect.objectContaining({ nickname: "Gerald", triggerCommentId: backend.comments[1].id }),
    ]);
    await act(async () => answer({ id: "t9", agentId: "g", nickname: "Gerald", state: "running", origin: { discussionId: THREAD_ID, target: { kind: "factory", surface: "floor", subject: null } } }));
    expect(await screen.findByTestId("dds-transient")).toBeInTheDocument();
  });

  it("DSH-FR-BSZP: a message that was just posted is not lost", async () => {
    backend.comments = [said("me", "Hi.", 9), said("gerald", "Hello.", 8)];
    renderPage();
    await screen.findByText("Hello.");
    await waitFor(() => expect(getDiscussionSession(THREAD_ID).turnsLoaded).toBe(true));
    backend.comments = [...backend.comments, said("me", "What is next?", 0)];
    backend.emit("discussion-changed", backend.thread());
    await screen.findByText("What is next?");
    expect(screen.queryByTestId("unanswered")).toBeNull();
  });

  it("MMU-FR-EFSO, DSH-FR-IMDF, DSH-FR-SFTB: a dream is one row at its time, with its changes, their reasons, and Undo", async () => {
    const change = (id: string, over: object) => ({
      id, owner: "o1", scope: "project", at: ago(5), change: "added", entryId: `e-${id}`, title: `Title ${id}`, cause: "dream",
      turnId: null, dreamId: "n1", reason: `Reason ${id}.`, kind: "fact", merged: false, undoable: true, undone: false, ...over,
    });
    const changes = [
      change("a", {}),
      change("m", { merged: true }),
      change("p", { kind: "practice" }),
      change("s", { change: "superseded" }),
    ];
    const dream = { id: "n1", startedAt: ago(6), endedAt: ago(5), outcome: "done", calls: 3, inputTokens: 10, changes };
    backend.comments = [said("me", "Before.", 9), said("gerald", "After.", 1)];
    // A dream between two decisions does not divide their row.
    backend.entries = [8, 3].map((at) => ({ id: `d${at}`, at: ago(at), kind: "merge", outcome: "done", subject: { kind: "item", ref: "t1", name: "Tokenize" }, words: "You merged Tokenize" }));
    backend.answers = {
      ...gerald,
      list_agent_dreams: () => [dream],
      undo_agent_memory_change: () => {
        dream.changes = changes.map((c) => (c.id === "a" ? { ...c, undone: true, undoable: false } : c));
        return null;
      },
    };
    renderPage();
    const row = await screen.findByTestId("dream");
    expect(await screen.findByTestId("decision-row")).toHaveTextContent("2 decisions: Tokenize");
    expect(row).toHaveTextContent("Gerald went over the memory: 1 added, 1 merged, 1 new practice");
    expect(row.compareDocumentPosition(screen.getByText("After."))).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    await userEvent.click(within(row).getByRole("button", { expanded: false }));
    expect(within(row).getAllByRole("listitem").map((li) => li.textContent)).toEqual([
      "AddedTitle aReason a.Undo",
      "MergedTitle mReason m.Undo",
      "New practiceTitle pReason p.Undo",
    ]);
    await userEvent.click(within(row).getByRole("button", { name: "Undo: Added Title a" }));
    await waitFor(() => expect(row).toHaveTextContent("Gerald went over the memory: 1 merged, 1 new practice"));
    expect(backend.calls("undo_agent_memory_change")).toEqual([{ owner: "o1", eventId: "a" }]);
    expect(within(row).getAllByRole("listitem")[0]).toHaveTextContent("Undone");
  });
});
