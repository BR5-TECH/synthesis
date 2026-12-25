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
import { requestQueueProposalFocus, resetQueueProposalFocusForTest } from "../../../state/queueProposalFocus";
import { resetToasts, visibleToasts } from "../../../state/toasts";
import { projectAgent } from "../../../test/editorAgentsFixtures";
import { factoryState, item, PLAN_DOC } from "../../../test/factoryFixtures";
import type { Discussion, FactoryDiscussionTarget, FactoryState } from "../../../types";
import { FactoryFloorColumn, type FactoryFloorColumnProps } from "./FactoryFloorColumn";

const TARGET: FactoryDiscussionTarget = { kind: "factory", surface: "floor", subject: null };
const AGENT = { kind: "agent" as const, agentId: "a1", handle: "foreman", title: "Factory" };
const AT = "2026-12-20T09:00:00Z";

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
  resetQueueProposalFocusForTest();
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
      case "get_factory_discussion_context":
        return Promise.resolve({
          slot: "floor",
          agent: { id: "a1", nickname: "foreman" },
          entries: [
            { kind: "plan", label: "plan R1", ref: null },
            { kind: "run", label: "run r1", ref: "r1" },
            { kind: "item", label: "T2", ref: "t2" },
            { kind: "isolation", label: "no source code", ref: null },
          ],
        });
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

function renderFloor(hidden = false) {
  return render(
    <FactoryFloorColumn
      target={TARGET}
      column={factoryColumn("floor")}
      selection={{}}
      fallbackSees={[{ kind: "isolation", label: "no source code", ref: null }]}
      hidden={hidden}
      focusSignal={0}
      noun="plan"
      ownerLabel="Factory Floor"
      subject="the plan"
      testId="floor"
    />,
  );
}

const card = () => screen.findByTestId("queue-proposal-qp1");

describe("the column of the Factory Floor", () => {
  it("FFL-FR-PAJG, FFL-FR-UJEJ: an agent comment with a plan proposal that adds a defect renders its summary row and the line that it still needs approval", async () => {
    thread.comments.push({ id: "c3", author: AGENT, body: "Add D-4 to M2.", quotes: [], attachments: [{ kind: "mapPlanProposal", proposalId: "pp1" }], createdAt: AT } as never);
    renderFloor();
    const line = await screen.findByTestId("floor-proposed-line");
    expect(line).toHaveTextContent("Accept adds it as proposed. It still needs approval before a run.");
    // FFL-FR-UJEJ: the line shows once for the comment, also with two rows that add an item.
    expect(screen.getAllByTestId("floor-proposed-line")).toHaveLength(1);
    expect(line.closest("[data-comment-id]")).toHaveAttribute("data-comment-id", "c3");
  });

  it("FFL-FR-WCIE, FFL-FR-SQHX, FFL-FR-NPYF: the column opens the discussion of the floor target and logs the open with no text", async () => {
    renderFloor();
    await waitFor(() => expect(calls("open_factory_discussion")).toEqual([{ target: TARGET }]));
    await waitFor(() =>
      expect(logInfo).toHaveBeenCalledWith(["frontend"], "factory discussion opened", { surface: "floor", outcome: "opened" }),
    );
    expect(await screen.findByText("Order the form work.")).toBeInTheDocument();
  });

  it("FFL-FR-KFHW: the header names the agent of the floor slot and the role Maintainer", async () => {
    renderFloor();
    await waitFor(() => expect(screen.getByTestId("floor-agent")).toHaveTextContent("@foreman"));
    expect(screen.getByTestId("floor")).toHaveTextContent("· Maintainer");
  });

  it("FFL-FR-MSIG: the Sees line shows each entry in order and ends with no source code", async () => {
    renderFloor();
    const sees = screen.getByTestId("floor-sees");
    await waitFor(() => expect(sees).toHaveTextContent("Seesplan R1run r1T2· no source code"));
  });

  it("FFL-FR-FKUE: the Sees line is read again on factory changed, and a chip of a run opens the run", async () => {
    renderFloor();
    const sees = screen.getByTestId("floor-sees");
    await waitFor(() => expect(within(sees).getByRole("button", { name: "run r1" })).toBeInTheDocument());
    const before = calls("get_factory_discussion_context").length;
    emit("factory-changed", { revision: "rev-2" });
    await waitFor(() => expect(calls("get_factory_discussion_context").length).toBeGreaterThan(before));
    await userEvent.click(within(sees).getByRole("button", { name: "run r1" }));
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "run", runId: "r1" }, "Run");
    // A chip that names nothing to open is no button.
    expect(within(sees).queryByRole("button", { name: "plan R1" })).toBeNull();
  });

  it("FFL-FR-KHTZ: an agent comment with a queue proposal carries one card: the chip, the title, the facts, and the three actions", async () => {
    renderFloor();
    const box = await card();
    expect(box).toHaveTextContent("PRP");
    expect(box).toHaveTextContent("Add edge");
    expect(box).toHaveTextContent("priority unchanged");
    for (const name of ["Accept", "Reject", "Discuss"]) expect(within(box).getByRole("button", { name })).toBeInTheDocument();
    // The card stands below the comment that carries it.
    expect(box.closest("[data-comment-id]")).toHaveAttribute("data-comment-id", "c2");
  });

  it("FFL-FR-AQVJ, FFL-FR-NPYF: Accept previews the effect first; Confirm accepts the whole proposal and logs the decision", async () => {
    renderFloor();
    const box = await card();
    await userEvent.click(within(box).getByRole("button", { name: "Accept" }));
    expect(calls("preview_queue_change")).toEqual([{ change: state.queueProposals[0].change }]);
    expect(await within(box).findByTestId("queue-proposal-preview")).toHaveTextContent("New overlap");
    expect(calls("decide_queue_proposal")).toEqual([]);
    await userEvent.click(within(box).getByRole("button", { name: "Confirm" }));
    await waitFor(() => expect(calls("decide_queue_proposal")).toEqual([{ proposalId: "qp1", decision: "accept", planRevision: "rev-1" }]));
    expect(logInfo).toHaveBeenCalledWith(["frontend"], "queue proposal decided", { surface: "floor", decision: "accept", outcome: "decided" });
    expect(visibleToasts().map((t) => t.title)).toContain("Proposal accepted");
  });

  it("FFL-FR-ZZHR: Reject writes nothing to the plan; a stale plan shows on the card and keeps it", async () => {
    decideError = { code: "stale_plan", message: "The plan changed." };
    renderFloor();
    const box = await card();
    await userEvent.click(within(box).getByRole("button", { name: "Reject" }));
    await waitFor(() => expect(calls("decide_queue_proposal")).toEqual([{ proposalId: "qp1", decision: "reject", planRevision: "rev-1" }]));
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
    expect(box).toHaveTextContent("Start 2 change requests");
    await waitFor(() => expect(box).toHaveTextContent(/FA-1 \S+ · ready.*FA-2 \S+ · merged/));
    await userEvent.click(within(box).getByRole("button", { name: "Review start…" }));
    expect(batchDecisionRequest()?.itemIds).toEqual(["t2"]);
    expect(calls("start_factory_runs")).toEqual([]);
    await waitFor(() => expect(screen.getByRole("textbox")).toBeEnabled());
    await userEvent.click(within(box).getByRole("button", { name: "Discuss" }));
    await waitFor(() => expect(getDiscussionSession("floor-1").body).toBe("> Start 2 change requests\n\n"));
    await waitFor(() => expect(screen.getByRole("textbox")).toHaveFocus());
  });

  it("FFL-FR-LGYS: a start proposal follows the Factory state, and offers no start while no item is ready", async () => {
    state.items = [item("t2", "task", { status: "ready" })];
    thread.comments.push({ id: "c3", author: AGENT, body: "It can go.", quotes: [], attachments: [{ kind: "runStartProposal", itemIds: ["t2"] }], createdAt: AT } as never);
    renderFloor();
    const box = await screen.findByTestId("run-start-card");
    const review = within(box).getByRole("button", { name: "Review start…" });
    await waitFor(() => expect(review).toBeEnabled());
    expect(box).toHaveAccessibleName(/^Start proposal: Start (?!1 )\S/);
    state.items = [];
    emit("factory-changed", { revision: "rev-2" });
    expect(await within(box).findByText("No item of this proposal is ready.")).toBeInTheDocument();
    expect(box).toHaveTextContent("not in the plan");
    expect(review).toBeDisabled();
  });

  it("FFL-FR-OWSW: an agent comment that reports a pause renders the paused row, and Resume new runs resumes", async () => {
    renderFloor();
    const row = await screen.findByTestId("floor-pause-row");
    expect(row).toHaveTextContent("paused");
    expect(row).toHaveTextContent("by @foreman");
    const resume = within(row).getByRole("button", { name: "Resume new runs" });
    await waitFor(() => expect(resume).toBeEnabled());
    await userEvent.click(resume);
    await waitFor(() => expect(calls("resume_factory")).toHaveLength(1));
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
    const floor = (post: FactoryFloorColumnProps["post"]) => (
      <FactoryFloorColumn
        target={TARGET}
        column={factoryColumn("floor")}
        selection={selection}
        fallbackSees={[{ kind: "isolation", label: "no source code", ref: null }]}
        hidden={false}
        focusSignal={0}
        noun="plan"
        ownerLabel="Factory Floor"
        subject="the plan"
        testId="floor"
        post={post}
      />
    );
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

  it("INB-FR-LFYP: a request to focus a queue proposal focuses its card", async () => {
    renderFloor();
    const box = await card();
    act(() => requestQueueProposalFocus("qp1"));
    await waitFor(() => expect(box).toHaveFocus());
  });
});
