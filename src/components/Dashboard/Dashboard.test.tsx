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
import { EditSessionStore } from "../../state/editSessions";
import { resetLayoutPreferencesCache } from "../../state/layoutPreferences";
import { ago, dashboardBackend, NOW, refuse, said, THREAD_ID, type DashboardBackend } from "../../test/dashboardFixtures";
import { factoryState, inboxItem } from "../../test/factoryFixtures";
import type { Topic } from "../../types/conversation";
import { Dashboard } from "./index";

let backend: DashboardBackend;
let now = NOW;
const onRevealDiscussion = vi.fn();
const onOpenNotes = vi.fn();

beforeEach(() => {
  resetLayoutPreferencesCache();
  backend = dashboardBackend(invokeMock, listeners);
  now = NOW;
  logged.length = 0;
  onRevealDiscussion.mockClear();
  onOpenNotes.mockClear();
});
afterEach(cleanup);

const renderPage = () =>
  render(
    <Dashboard
      sessions={new EditSessionStore()}
      projectKey="/p"
      clock={() => now}
      onOpenFile={vi.fn()}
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

  it("DSH-FR-SFTB, DSH-FR-KPEZ: a decision of another surface is one quiet line, and its name opens in the side", async () => {
    backend.comments = [said("me", "What is next?", 30), said("gerald", "Card form is next.", 4)];
    backend.entries = [
      { id: "e1", at: ago(10), kind: "merge", outcome: "done", subject: { kind: "item", ref: "t2", name: "Card form" }, words: "You merged Card form" },
    ];
    renderPage();
    const line = await screen.findByTestId("decision-line");
    expect(line).toHaveTextContent("You merged Card form");
    await press("Card form", line);
    expect(await screen.findByTestId("dashboard-side")).toHaveAttribute("data-kind", "change_request");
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
    expect(screen.getByText("today")).toBeInTheDocument();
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
    await press("Reject", await screen.findByTestId("queue-proposal-qp1"));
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
    expect(screen.queryByText("Card form is next.")).toBeNull();
    expect(screen.queryByTestId("clear-view")).toBeNull();
    backend.comments = [...backend.comments, said("gerald", "The run ended.", -1)];
    backend.emit("discussion-changed", backend.thread());
    expect(await screen.findByText("The run ended.")).toBeInTheDocument();
    expect(screen.queryByText("Card form is next.")).toBeNull();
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

  it("DSH-FR-JVXV, DSH-FR-JNMK, DSH-FR-YTLV, DSH-FR-JWNA: an open topic continues, opens its thread, or is dropped", async () => {
    yesterday();
    const { comments } = backend;
    backend.topics = [
      topic("tp1", { lastCommentId: comments[1].id }),
      topic("tp2", { title: "Window", discussionId: "d9", place: "payments-hld.md", lastAt: ago(60 * 30) }),
    ];
    backend.answers.drop_conversation_topic = ({ topicId }: { topicId: string }) => {
      backend.topics = backend.topics.filter((t) => t.id !== topicId);
      return topic(topicId, { state: "dropped" });
    };
    renderPage();
    const open = await screen.findByTestId("still-open");
    expect([...open.querySelectorAll("li")].map((li) => li.querySelector(".dash-open__text")?.textContent)).toEqual([
      "Refunds in parts since yesterday",
      "Window since yesterday, in payments-hld.md",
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
    await waitFor(() => expect(backend.calls("mark_factory_brief_seen")).toHaveLength(1));
  });

  it("DSH-FR-CCGI, PRL-FR-DSEZ: a new project, whose conversation holds the opening line alone, starts with a text of the agent", async () => {
    backend.comments = [said("gerald", "This is the discussion of the project.", 5, { author: { kind: "agent", agentId: "synthesis", handle: "synthesis" } })];
    Object.assign(backend.answers, {
      load_hld_index: { files: [], duplicates: [] },
      get_delivery_source: { kind: "none", reason: "no_source" },
      load_delivery_milestones: { source: { kind: "none", reason: "no_source" }, planName: null, milestones: [], readAt: null, stale: false },
    });
    renderPage();
    await press("Read the repository", await screen.findByTestId("rest").then(async (el) => (await within(el).findByRole("button", { name: "Read the repository" })).parentElement!));
    await waitFor(() => expect(backend.calls("add_comment")[0]?.body).toMatch(/^Read the repository/));
  });
});

describe("requests of other surfaces", () => {
  it("DSH-FR-IIZX: a request for a comment removes the cut, reads the part around it, and offers the way back", async () => {
    yesterday();
    const far = said("me", "Which fraud rules?", 60 * 24 * 60);
    backend.answers.read_discussion_page = { discussion: { ...backend.thread(), comments: [] }, comments: [far], earlier: 0, later: 40 };
    renderPage();
    await screen.findByTestId("rest");
    act(() => requestDashboardComment(far.id));
    expect(await screen.findByText("Which fraud rules?")).toBeInTheDocument();
    expect(backend.calls("read_discussion_page")[0]).toMatchObject({ discussionId: THREAD_ID, around: far.id });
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

  it("DSH-FR-EWBC: a question from the search is a message of the author, and a refused one waits in the composer", async () => {
    backend.comments = [said("gerald", "Card form is next.", 4)];
    renderPage();
    await screen.findByText("Card form is next.");
    act(() => requestDashboardAsk("What blocks Beta?"));
    await waitFor(() => expect(backend.calls("add_comment")).toMatchObject([{ body: "What blocks Beta?" }]));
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
});

describe("the side", () => {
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
    backend.comments = [...backend.comments, said("gerald", "One more.", 0, { attachments: edits })];
    backend.emit("discussion-changed", backend.thread());
    await screen.findByText("One more.");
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
