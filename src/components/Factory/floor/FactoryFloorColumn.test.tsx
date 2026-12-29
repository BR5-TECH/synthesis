/**
 * The docked Factory discussion column (`FFL-factory-floor.md`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const listeners: Record<string, ((event: { payload: unknown }) => void)[]> = {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    (listeners[name] ??= []).push(handler);
    return () => {
      listeners[name] = (listeners[name] ?? []).filter((h) => h !== handler);
    };
  }),
}));
const logInfo = vi.fn();
vi.mock("../../../logging", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../logging")>();
  return { ...actual, logInfo: (...args: Parameters<typeof actual.logInfo>) => (logInfo(...args), actual.logInfo(...args)) };
});

import { resetLogBufferForTest } from "../../../logging";
import { resetAgentRegistry } from "../../../state/agentRegistry";
import { resetDiscussionColumns, factoryColumn } from "../../../state/discussionColumn";
import { batchDecisionRequest, resetBatchDecisionForTest } from "../../../state/batchDecision";
import { getDiscussionSession } from "../../../state/discussionSession";
import { configureFactoryShell, resetFactoryTabsForTest, type FactoryShellRoutes } from "../../../state/factoryTabs";
import { resetToasts, visibleToasts } from "../../../state/toasts";
import { projectAgent } from "../../../test/editorAgentsFixtures";
import { factoryState, item, PLAN_DOC } from "../../../test/factoryFixtures";
import type { Discussion, FactoryDiscussionTarget, FactoryState } from "../../../types";
import { FactoryFloorColumn, type FactoryFloorColumnProps } from "./FactoryFloorColumn";

const TARGET: FactoryDiscussionTarget = { kind: "factory", surface: "floor", subject: null };
const AGENT = { kind: "agent" as const, agentId: "a1", handle: "foreman", title: "Factory" };
const AT = "2026-12-20T09:00:00Z";
/** The discussion and the comment that carry the queue proposal. */
const DECIDED_AT = { discussionId: "floor-1", commentId: "c2" };

let state: FactoryState;
let thread: Discussion;
let decideError: unknown;
let routes: { [K in keyof FactoryShellRoutes]: ReturnType<typeof vi.fn> };

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);

function emit(name: string, payload: unknown = {}) {
  act(() => (listeners[name] ?? []).forEach((h) => h({ payload })));
}

beforeEach(() => {
  resetLogBufferForTest();
  resetAgentRegistry();
  resetDiscussionColumns();
  resetFactoryTabsForTest();
  resetBatchDecisionForTest();
  resetToasts();
  logInfo.mockClear();
  decideError = null;
  state = factoryState({
    items: [item("t2", "task", { hld: ["FA-1"] }), item("t5", "task", { hld: ["FA-1"] })],
    order: ["t2", "t5"],
    paused: { reason: "agent", at: AT },
    roles: { planning: null, floor: "a1", reconcile: null, architecture: null },
    queueProposals: [
      { id: "qp1", change: [{ kind: "add_edge", from: "t2", to: "t5" }], agentId: "a1", commentRef: "c2", planRevision: "rev-1", at: AT },
    ],
  });
  thread = {
    id: "floor-1",
    target: TARGET,
    fragmentTarget: null,
    comments: [
      { id: "c1", author: { kind: "human", login: "me" }, body: "Order the form work.", quotes: [], attachments: [], createdAt: AT },
      {
        id: "c2",
        author: AGENT,
        body: "T5 should wait on T2. I paused new runs while you decide.",
        quotes: [],
        attachments: [],
        createdAt: AT,
        toolCalls: [{ tool: "pause_factory_runs", keyInput: null, state: "done" }],
      },
    ],
    resolved: false,
    createdAt: AT,
    updatedAt: AT,
  } as Discussion;
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: unknown) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "get_factory_state":
        return Promise.resolve(structuredClone(state));
      case "get_delivery_source":
        return Promise.resolve({ kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" });
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: JSON.stringify(PLAN_DOC), checksum: "c" });
      case "open_factory_discussion":
      case "read_discussion":
        return Promise.resolve(structuredClone(thread));
      case "list_discussions":
        return Promise.resolve([structuredClone(thread)]);
      case "list_project_agents":
        return Promise.resolve([projectAgent("foreman", "a1")]);
      case "resolve_comment_author_identity":
        return Promise.resolve({ kind: "human", login: "me" });
      case "list_agent_turns":
        return Promise.resolve([]);
      case "preview_queue_change":
        return Promise.resolve({ order: ["t2", "t5"], overlaps: [{ items: ["t2", "t5"], paths: ["src/form.ts"] }], addedOverlaps: [{ items: ["t2", "t5"], paths: ["src/form.ts"] }], removedOverlaps: [], approvalsReset: [] });
      case "decide_queue_proposal":
        return decideError ? Promise.reject(decideError) : Promise.resolve(structuredClone(state));
      case "list_map_plan_proposals":
        return Promise.resolve([
          {
            id: "pp1",
            discussionId: "floor-1",
            commentId: "c3",
            createdAt: AT,
            source: "file",
            rows: [
              { key: "D-4", kind: "create_issue", fields: { title: "Decline text", type: "Defect", labels: [] }, state: "waiting", blockedBy: null, error: null, result: null },
              { key: "T-9", kind: "create_issue", fields: { title: "Retry text", type: "Task", labels: [] }, state: "waiting", blockedBy: null, error: null, result: null },
            ],
          },
        ]);
      case "resume_factory":
        return Promise.resolve({ ...structuredClone(state), paused: null });
      case "add_comment": {
        const a = args as { body: string };
        const id = `c-new-${thread.comments.length}`;
        thread = { ...thread, comments: [...thread.comments, { id, author: { kind: "human", login: "me" }, body: a.body, quotes: [], attachments: [], createdAt: AT }] } as Discussion;
        return Promise.resolve(structuredClone(thread));
      }
      case "dispatch_agent_turn":
        return Promise.resolve({
          id: "turn-1",
          agentId: "a1",
          nickname: "foreman",
          origin: (args as { origin: unknown }).origin,
          triggerCommentId: (args as { triggerCommentId: string }).triggerCommentId,
          state: "running",
        });
      default:
        return Promise.reject(new Error(`unexpected ${cmd}`));
    }
  });
  routes = { openTab: vi.fn(), relabel: vi.fn(), close: vi.fn(), openFile: vi.fn(), openRun: vi.fn(), openRuns: vi.fn(), showPlanItem: vi.fn() };
  configureFactoryShell(routes as unknown as FactoryShellRoutes);
});
afterEach(cleanup);

function floorColumn(over: Partial<FactoryFloorColumnProps> = {}) {
  return (
    <FactoryFloorColumn
      target={TARGET}
      column={factoryColumn("floor")}
      selection={{}}
      about={null}
      hidden={false}
      focusSignal={0}
      noun="plan"
      ownerLabel="Factory Floor"
      subject="the plan"
      testId="floor"
      {...over}
    />
  );
}

const renderFloor = () => render(floorColumn());

const card = () => screen.findByTestId("queue-proposal-qp1");

describe("the column of the Factory Floor", () => {
  it("FFL-FR-PAJG, FFL-FR-UJEJ, MPV-FR-DXRP: where the surface has no review, a plan proposal is a card that the author can decide, with the line that it still needs approval", async () => {
    thread.comments.push({ id: "c3", author: AGENT, body: "Add D-4 to M2.", quotes: [], attachments: [{ kind: "mapPlanProposal", proposalId: "pp1" }], createdAt: AT } as never);
    renderFloor();
    const line = await screen.findByTestId("floor-proposed-line");
    expect(line).toHaveTextContent("Accept adds it as proposed. It still needs approval before a run.");
    // FFL-FR-UJEJ: the line shows once for the comment, also with two rows that add an item.
    expect(screen.getAllByTestId("floor-proposed-line")).toHaveLength(1);
    expect(line.closest("[data-comment-id]")).toHaveAttribute("data-comment-id", "c3");
    const own = screen.getByTestId("proposal-card");
    expect(within(own).getAllByText(/^New plan item/).length).toBeGreaterThan(0);
    expect(within(own).getByRole("button", { name: "Accept" })).toBeEnabled();
    expect(within(own).queryByRole("button", { name: "Review" })).toBeNull();
  });

  it("FFL-FR-WCIE, FFL-FR-SQHX, FFL-FR-NPYF: the column opens the discussion of the floor target and logs the open with no text", async () => {
    renderFloor();
    await waitFor(() => expect(calls("open_factory_discussion")).toEqual([{ target: TARGET }]));
    await waitFor(() =>
      expect(logInfo).toHaveBeenCalledWith(["frontend"], "factory discussion opened", { surface: "floor", outcome: "opened" }),
    );
    expect(await screen.findByText("Order the form work.")).toBeInTheDocument();
  });

  it("FFL-FR-KFHW: the header names the agent of the floor slot by its nickname, and no role", async () => {
    renderFloor();
    await waitFor(() => expect(screen.getByTestId("floor-agent")).toHaveTextContent(/^foreman$/));
    expect(screen.getByTestId("floor")).not.toHaveTextContent("Maintainer");
  });

  it("FFL-FR-FKUE, FFL-FR-GOPF: the selection stands as a chip in the composer and goes with the message; after its removal the next message carries none", async () => {
    const selected = { about: "CR-2", selection: { itemId: "t2" } };
    const view = render(floorColumn(selected));
    await screen.findByText("Order the form work.");
    expect(await screen.findByTestId("composer-subject")).toHaveTextContent("CR-2");
    view.rerender(floorColumn({ ...selected, post: { text: "Why this one?", nonce: 1 } }));
    await waitFor(() => expect(calls("add_comment")).toHaveLength(1));
    expect(calls("add_comment")[0]).toMatchObject({ body: "Why this one?", selection: { itemId: "t2" } });

    await userEvent.click(screen.getByRole("button", { name: /CR-2/ }));
    expect(screen.queryByTestId("composer-subject")).toBeNull();
    view.rerender(floorColumn({ ...selected, post: { text: "And in general?", nonce: 2 } }));
    await waitFor(() => expect(calls("add_comment")).toHaveLength(2));
    expect(calls("add_comment")[1]).toMatchObject({ body: "And in general?", selection: {} });
  });

  it("FFL-FR-KHTZ: an agent comment with a queue proposal carries one card: the chip, the title, the facts, and the three actions", async () => {
    renderFloor();
    const box = await card();
    expect(box).toHaveTextContent("PRP");
    expect(box).toHaveTextContent("Add edge");
    expect(box).toHaveTextContent("priority unchanged");
    for (const name of ["Accept", "Reject…", "Discuss"]) expect(within(box).getByRole("button", { name })).toBeInTheDocument();
    // The card stands below the comment that carries it.
    expect(box.closest("[data-comment-id]")).toHaveAttribute("data-comment-id", "c2");
  });

  it("FFL-FR-AQVJ, FFL-FR-NPYF, DCC-FR-JRZT: Accept previews the effect first; Confirm accepts the whole proposal with the place of the decision, and logs it", async () => {
    renderFloor();
    const box = await card();
    await userEvent.click(within(box).getByRole("button", { name: "Accept" }));
    expect(calls("preview_queue_change")).toEqual([{ change: state.queueProposals[0].change }]);
    expect(await within(box).findByTestId("queue-proposal-preview")).toHaveTextContent("New overlap");
    expect(calls("decide_queue_proposal")).toEqual([]);
    await userEvent.click(within(box).getByRole("button", { name: "Confirm" }));
    await waitFor(() => expect(calls("decide_queue_proposal")).toEqual([{ proposalId: "qp1", decision: "accept", planRevision: "rev-1", decidedAt: DECIDED_AT }]));
    expect(logInfo).toHaveBeenCalledWith(["frontend"], "queue proposal decided", { surface: "floor", decision: "accept", outcome: "decided" });
    expect(visibleToasts().map((t) => t.title)).toContain("Proposal accepted");
  });

  it("FFL-FR-ZZHR, DCC-FR-FMRI: Reject takes a reason and writes nothing to the plan; a stale plan shows on the card and keeps it", async () => {
    decideError = { code: "stale_plan", message: "The plan changed." };
    renderFloor();
    const box = await card();
    await userEvent.click(within(box).getByRole("button", { name: "Reject…" }));
    await userEvent.type(within(box).getByRole("textbox", { name: "Why?" }), "T2 is urgent.");
    await userEvent.click(within(box).getByRole("button", { name: "Reject" }));
    await waitFor(() => expect(calls("decide_queue_proposal")).toEqual([{ proposalId: "qp1", decision: "reject", planRevision: "rev-1", decidedAt: { ...DECIDED_AT, reason: "T2 is urgent." } }]));
    expect(await within(box).findByRole("alert")).toHaveTextContent("The plan changed");
    expect(calls("apply_queue_change")).toEqual([]);
    expect(screen.getByTestId("queue-proposal-qp1")).toBeInTheDocument();
  });

  it("FFL-FR-ZZHR: Discuss puts a quote of the card title in the reply composer", async () => {
    renderFloor();
    const box = await card();
    await waitFor(() => expect(calls("list_project_agents").length).toBeGreaterThan(0));
    await userEvent.click(within(box).getByRole("button", { name: "Discuss" }));
    await waitFor(() => expect(getDiscussionSession("floor-1").body).toMatch(/^> Add edge .+\n\n$/));
  });

  it("FFL-FR-MFIK, FFL-FR-WXOM, FFL-FR-SBBE: a start proposal shows each status, and Review start opens the batch decision with the ready items and starts nothing", async () => {
    state.items = [item("t2", "task", { status: "ready", hld: ["FA-1"] }), item("t5", "task", { status: "merged", hld: ["FA-2"] })];
    thread.comments.push({ id: "c3", author: AGENT, body: "Both can go.", quotes: [], attachments: [{ kind: "runStartProposal", itemIds: ["t2", "t5"] }], createdAt: AT } as never);
    renderFloor();
    const box = await screen.findByTestId("run-start-card");
    expect(box.closest("[data-comment-id]")).toHaveAttribute("data-comment-id", "c3");
    expect(box).toHaveTextContent("Start 2 tasks");
    await waitFor(() => expect(box).toHaveTextContent(/FA-1 \S+ · ready.*FA-2 \S+ · merged/));
    await userEvent.click(within(box).getByRole("button", { name: "Review start…" }));
    expect(batchDecisionRequest()?.itemIds).toEqual(["t2"]);
    expect(calls("start_factory_runs")).toEqual([]);
    await waitFor(() => expect(screen.getByRole("textbox")).toBeEnabled());
    await userEvent.click(within(box).getByRole("button", { name: "Discuss" }));
    await waitFor(() => expect(getDiscussionSession("floor-1").body).toBe("> Start 2 tasks\n\n"));
    await waitFor(() => expect(screen.getByRole("textbox")).toHaveFocus());
  });

  it("FFL-FR-LGYS: a start proposal follows the Factory state, and offers no start while no item is ready", async () => {
    state.items = [item("t2", "task", { status: "ready" })];
    thread.comments.push({ id: "c3", author: AGENT, body: "It can go.", quotes: [], attachments: [{ kind: "runStartProposal", itemIds: ["t2"] }], createdAt: AT } as never);
    thread.comments.push({ id: "c4", author: AGENT, body: "These too.", quotes: [], attachments: [{ kind: "runStartProposal", itemIds: ["t2", "t5"] }], createdAt: AT } as never);
    renderFloor();
    const [box] = await screen.findAllByTestId("run-start-card");
    const review = within(box).getByRole("button", { name: "Review start…" });
    await waitFor(() => expect(review).toBeEnabled());
    expect(box).toHaveAccessibleName(/^Start proposal: Start (?!1 )\S/);
    state.items = [];
    emit("factory-changed", { revision: "rev-2" });
    // With nothing to start there is no card and no act that does nothing.
    await waitFor(() => expect(screen.getAllByTestId("run-start-card")[0]).toHaveTextContent(/^Start .+: it is not ready now\s*Discuss$/));
    expect(screen.getAllByTestId("run-start-card")[1]).toHaveTextContent(/^Start 2 tasks: none of them is ready now\s*Discuss$/);
    expect(screen.queryByRole("button", { name: "Review start…" })).toBeNull();
  });

  it("FFL-FR-OWSW: an agent comment that reports a pause renders the paused row, and Resume new runs resumes", async () => {
    renderFloor();
    const row = await screen.findByTestId("floor-pause-row");
    expect(row).toHaveTextContent("paused");
    expect(row).toHaveTextContent("by foreman");
    expect(row).not.toHaveTextContent("They run again");
    await userEvent.click(await within(row).findByRole("button", { name: "Resume new runs" }));
    await waitFor(() => expect(calls("resume_factory")).toHaveLength(1));
    state.paused = null;
    emit("factory-changed", { revision: "rev-2" });
    await waitFor(() => expect(screen.getByTestId("floor-pause-row")).toHaveTextContent("New runs were paused by foreman. They run again."));
    expect(screen.queryByRole("button", { name: "Resume new runs" })).toBeNull();
  });

  it("FFL-FR-SBBE: the column offers no control that approves, starts, merges, or raises a limit", async () => {
    renderFloor();
    await card();
    for (const name of [/approve/i, /^start/i, /merge/i, /limit/i, /autonomy/i]) {
      expect(screen.queryByRole("button", { name })).toBeNull();
    }
  });

  it("FFL-FR-AUNT, FFL-FR-KCTY: the composer of the column is the discussion composer and asks about the plan", async () => {
    renderFloor();
    await screen.findByText("Order the form work.");
    expect(await screen.findByPlaceholderText("Ask about the plan")).toBeInTheDocument();
  });

  it("AGC-FR-NNBD, CTA-FR-LCFU, CMS-FR-JDDO, FFL-FR-GOPF: a comment that names no agent dispatches no active agent, carries the selection, and a tagged comment dispatches its agent", async () => {
    // The author addressed @foreman before, so @foreman is the active agent of the thread.
    thread.comments[0] = { ...thread.comments[0], body: "@foreman Order the form work." };
    const selection = { itemId: "t2", runId: "r1" };
    const floor = (post: FactoryFloorColumnProps["post"]) => floorColumn({ selection, post });
    const view = render(floor(null));
    await screen.findByText(/Order the form work\./);
    view.rerender(floor({ text: "What waits next?", nonce: 1 }));
    await waitFor(() => expect(calls("add_comment")).toHaveLength(1));
    expect(calls("add_comment")[0]).toMatchObject({ discussionId: "floor-1", body: "What waits next?", selection });
    // The backend starts the slot agent itself; the surface asks no active agent.
    await screen.findByText("What waits next?");
    expect(calls("dispatch_agent_turn")).toEqual([]);

    view.rerender(floor({ text: "@foreman Plan T5 next.", nonce: 2 }));
    await waitFor(() => expect(calls("dispatch_agent_turn")).toHaveLength(1));
    expect(calls("dispatch_agent_turn")[0]).toMatchObject({ nickname: "foreman" });
  });
});
