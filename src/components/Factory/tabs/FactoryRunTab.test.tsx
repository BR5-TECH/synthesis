/**
 * The run tab (`FRT-factory-run-tab.md`).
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
import { factoryColumn, patchDiscussionRail, resetDiscussionColumns } from "../../../state/discussionColumn";
import { forgetEveryDraft, recallAnswer } from "../../../state/escalationDrafts";
import { requestTabView, resetTabViewsForTest } from "../../../state/factoryTabRequests";
import {
  configureFactoryShell,
  factoryTabId,
  openRunTab,
  resetFactoryTabsForTest,
  type FactoryShellRoutes,
} from "../../../state/factoryTabs";
import { resetToasts, visibleToasts } from "../../../state/toasts";
import { factoryState, hldIndex, item, PLAN_DOC, spend } from "../../../test/factoryFixtures";
import { makeCallRow, makeLogRow, makeLogs, makeObservability, makeRowPage, makeRun } from "../../../test/graduationFixtures";
import type { Discussion, FactoryState, FactoryTabTarget, GraduationRun, MaintainerAction, Spend } from "../../../types";
import { FactoryTabView } from "./FactoryTabView";

const DOC = {
  ...PLAN_DOC,
  items: [
    ...PLAN_DOC.items,
    { id: "t6", kind: "task" as const, name: "Inbox grouping", parentId: "f1" },
    { id: "t7", kind: "task" as const, name: "Batch decision", parentId: "f1" },
  ],
};

const ESCALATION = {
  origin: "work" as const,
  raisedAt: "2026-12-20T10:00:00Z",
  reason: "The change request says durable, but not where.",
  questions: [
    {
      position: 1,
      question: "Where does the state live?",
      options: [
        { answer: "file", summary: "One JSON file", description: "Replaced atomically." },
        { answer: "store", summary: "The SQLite store", description: "Next to the run queue." },
      ],
    },
  ],
};

const PASSES = [
  {
    pass: 1,
    status: "failed" as const,
    task: "t",
    verdict: "revise" as const,
    findings: [{ severity: "major" as never, description: "Order of equal items is not stable", affectedFiles: [], correction: "" }],
    startedAt: "2026-12-20T09:00:00Z",
  },
];

let state: FactoryState;
let runs: GraduationRun[];
let restartError: string | null;
let maintainerActions: MaintainerAction[];
let milestoneSpend: Spend;
let discussions: Discussion[];
let routes: { [K in keyof FactoryShellRoutes]: ReturnType<typeof vi.fn> };

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);
const emit = (name: string, payload: unknown = {}) => (listeners[name] ?? []).forEach((h) => h({ payload }));

beforeEach(() => {
  resetLogBufferForTest();
  resetFactoryTabsForTest();
  resetTabViewsForTest();
  resetDiscussionColumns();
  resetAgentRegistry();
  resetToasts();
  restartError = null;
  maintainerActions = [];
  forgetEveryDraft();
  logInfo.mockClear();
  for (const k in listeners) delete listeners[k];
  state = factoryState({
    items: [
      item("f1", "feature", { hld: ["FA-16"], changeRequest: null }),
      item("t1", "task", { hld: ["FA-16"], status: "awaiting_author", runs: ["r1"], taskBranch: "task/fa16-t1" }),
      item("t2", "task", { hld: ["FA-16"], status: "running", runs: ["r2"], taskBranch: "task/fa16-t2" }),
      item("t6", "task", { hld: ["FA-16"], status: "failed", runs: ["r3"], taskBranch: "task/fa16-t3" }),
      item("t7", "task", { hld: ["FA-16"], status: "held", heldFor: ["t1"] }),
    ],
    order: ["t1", "t2", "t6", "t7"],
  });
  runs = [
    makeRun("r1", "awaiting_author", { escalation: ESCALATION as never, checkpoint: { pass: 2 } }),
    makeRun("r2", "working"),
    makeRun("r3", "failed", {
      failure: { code: "review_budget", message: "x" } as never,
      observability: { observabilityVersion: 1, currentStage: "review", stageCondition: "stopped", stageHistory: [], passes: PASSES },
    }),
  ];
  milestoneSpend = spend({ scope: { kind: "milestone", itemId: "m1" }, limit: { money: 120, tokens: null } });
  discussions = [];
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "get_factory_state":
        return Promise.resolve(structuredClone(state));
      case "get_delivery_source":
        return Promise.resolve({ kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" });
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: JSON.stringify(DOC), checksum: "c" });
      case "list_graduation_queue":
        return Promise.resolve({ projectKey: "/p", runs: structuredClone(runs) });
      case "get_graduation_capacity":
        return Promise.resolve({ limit: 2, inUse: 1, waitingForSlot: [] });
      case "get_project_agentic_stage_integrations":
        return Promise.resolve({
          work: { vendor: "claude_code", resolution: "inherited", overrideVendor: null },
          review: { vendor: "codex", resolution: "inherited", overrideVendor: null },
          choosable: ["claude_code", "codex"],
        });
      case "load_isolation_settings":
        return Promise.resolve({ settings: { mode: "microsandbox" } });
      case "load_factory_spend":
        return Promise.resolve(milestoneSpend);
      case "set_factory_limit":
        milestoneSpend = { ...milestoneSpend, limit: args.limit as Spend["limit"], reached: false };
        return Promise.resolve(milestoneSpend);
      case "resume_factory":
        state = { ...state, paused: null };
        return Promise.resolve(structuredClone(state));
      case "restart_factory_item":
        return restartError ? Promise.reject({ code: restartError, message: restartError }) : Promise.resolve({ runId: "r9" });
      case "start_factory_runs":
        return Promise.resolve({ started: args.itemIds, held: [], refused: [] });
      case "list_maintainer_actions":
        return Promise.resolve(maintainerActions.filter((a) => a.runId === args.runId));
      case "pause_graduation_run":
      case "discard_graduation_run":
        return Promise.resolve(runs[1]);
      case "load_hld_index":
        return Promise.resolve({ ...hldIndex(), files: [{ path: "docs/HLD.md", component: null, missing: false, features: [{ id: "FA-16", title: "State", capability: null, line: 4, textHash: "h" }] }] });
      case "get_factory_discussion_context":
        return Promise.resolve({ slot: "floor", agent: null, entries: [{ kind: "isolation", label: "no source code", ref: null }] });
      case "list_discussions":
        return Promise.resolve(structuredClone(discussions));
      case "list_project_agents":
      case "list_agent_turns":
      case "list_graduation_steering":
        return Promise.resolve([]);
      default:
        return Promise.reject(new Error(`unexpected ${cmd}`));
    }
  });
  routes = { openTab: vi.fn(), relabel: vi.fn(), close: vi.fn(), openFile: vi.fn(), openRun: vi.fn(), openRuns: vi.fn(), showPlanItem: vi.fn() };
  configureFactoryShell(routes as unknown as FactoryShellRoutes);
});
afterEach(cleanup);

const target = (runId: string): FactoryTabTarget => ({ kind: "run", runId });
const renderTab = (runId = "r1") => render(<FactoryTabView target={target(runId)} />);

/** Lets every queued promise and the effects of their renders run. */
async function settle(): Promise<void> {
  for (let i = 0; i < 3; i += 1) {
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
  }
}

describe("the rail", () => {
  it("FRT-FR-RMCU, FRT-FR-BJFY: the tab opens on its run, and its label names the task, and failed where it failed", async () => {
    renderTab("r1");
    await screen.findByTestId("factory-run-tab");
    await waitFor(() => expect(routes.relabel).toHaveBeenCalledWith(target("r1"), "Run FA-16 T1"));
    cleanup();
    renderTab("r3");
    await waitFor(() => expect(routes.relabel).toHaveBeenCalledWith(target("r3"), "Run FA-16 T3 · failed"));
  });

  it("FRT-FR-VPNQ, FRT-FR-RXBH: the rail names the milestone and the slots, and each run with its badge and line", async () => {
    renderTab();
    const rail = await screen.findByTestId("frt-rail");
    await waitFor(() => expect(rail).toHaveTextContent("Runs · Beta"));
    await waitFor(() => expect(rail).toHaveTextContent("1 of 2 slots"));
    expect(screen.getByTestId("frt-rail-r1")).toHaveTextContent("asks you");
    expect(screen.getByTestId("frt-rail-r1")).toHaveTextContent("FA-16 T1");
    expect(screen.getByTestId("frt-rail-r1")).toHaveTextContent("pass 2 · work");
    expect(screen.getByTestId("frt-rail-r2")).toHaveTextContent("working");
    expect(screen.getByTestId("frt-rail-r3")).toHaveTextContent("failed");
  });

  it("FRT-FR-TTJR: the Waiting group says why each item waits", async () => {
    renderTab();
    expect(await screen.findByTestId("frt-waiting")).toHaveTextContent("starts after T1 merges");
  });

  it("FRT-FR-MZIA: a rail row shows its run, and the runs are read again on a run event", async () => {
    renderTab();
    await userEvent.click(await screen.findByTestId("frt-rail-r2"));
    expect(screen.getByTestId("frt-head")).toHaveTextContent("Card form");
    const reads = calls("list_graduation_queue").length;
    act(() => emit("graduation-run-changed", { runId: "r2", state: "working" }));
    await waitFor(() => expect(calls("list_graduation_queue").length).toBeGreaterThan(reads));
  });
});

describe("the main column", () => {
  it("FRT-FR-GMSZ, FRT-FR-AYNV, FRT-FR-WNWQ: the header names the task and its branch; Pause pauses; Discard confirms first", async () => {
    renderTab("r2");
    const head = await screen.findByTestId("frt-head");
    expect(head).toHaveTextContent("Card form");
    expect(head).toHaveTextContent("FA-16 T2 · task/fa16-t2");
    await userEvent.click(within(head).getByRole("button", { name: "Pause" }));
    expect(calls("pause_graduation_run")).toEqual([{ runId: "r2" }]);
    await userEvent.click(within(head).getByRole("button", { name: "Discard" }));
    expect(calls("discard_graduation_run")).toHaveLength(0);
    await userEvent.click(within(screen.getByTestId("frt-confirm")).getByRole("button", { name: "Discard run" }));
    expect(calls("discard_graduation_run")).toEqual([{ runId: "r2" }]);
    await waitFor(() => expect(logInfo).toHaveBeenCalledWith(["frontend"], "factory run discarded", { runId: "r2", outcome: "discarded" }));
  });

  it("FRT-FR-LVGG, FRT-FR-TEHT: Restart of a failed task confirms what stays and what goes, then restarts the task", async () => {
    state.items = state.items.map((i) => (i.itemId === "t2" ? { ...i, status: "failed", latestRun: { runId: "r2", state: "failed", pass: 1, phase: "work", proof: null, pullRequest: null } } : i));
    runs[1] = makeRun("r2", "failed");
    renderTab("r2");
    await userEvent.click(within(await screen.findByTestId("frt-head")).getByRole("button", { name: "Restart" }));
    expect(screen.getByTestId("frt-confirm")).toHaveTextContent("The branch and its work stay, and the change request stays the same. The current run is discarded.");
    await userEvent.click(within(screen.getByTestId("frt-confirm")).getByRole("button", { name: "Restart" }));
    expect(calls("restart_factory_item")).toEqual([{ itemId: "t2" }]);
    await waitFor(() => expect(logInfo).toHaveBeenCalledWith(["frontend"], "factory run restarted", { runId: "r2", outcome: "started" }));
  });

  it.each([
    ["paused", "New runs are paused.", null, null],
    ["base_diverged", "Your branch and its remote branch both have new commits.", null, "Start the task again from the work queue."],
    ["vendor_image_unconfigured", "This project has no agent image configured", "r1", "Send the task back again from its merge tab."],
  ])("FRT-FR-WPNA, FOR-FR-NZEI: a restart refused with %s says why, and says when the run is gone and what comes next", async (code, words, sentBackFromRunId, next) => {
    restartError = code;
    state.items = state.items.map((i) => (i.itemId === "t2" ? { ...i, status: "failed", latestRun: { runId: "r2", state: "failed", pass: 1, phase: "work", proof: null, pullRequest: null } } : i));
    runs[1] = makeRun("r2", "failed", { sentBackFromRunId });
    renderTab("r2");
    await userEvent.click(within(await screen.findByTestId("frt-head")).getByRole("button", { name: "Restart" }));
    await userEvent.click(within(screen.getByTestId("frt-confirm")).getByRole("button", { name: "Restart" }));
    await waitFor(() => expect(JSON.stringify(visibleToasts())).toContain(words));
    expect(JSON.stringify(visibleToasts()).includes("The earlier run is discarded.")).toBe(next !== null);
    if (next) expect(JSON.stringify(visibleToasts())).toContain(next);
  });

  it("FRT-FR-IJQX: a task whose work waits for its merge takes no restart, and the control says why", async () => {
    state.items = state.items.map((i) => (i.itemId === "t2" ? { ...i, status: "awaiting_merge" } : i));
    runs[1] = makeRun("r2", "completed");
    renderTab("r2");
    const restart = within(await screen.findByTestId("frt-head")).getByRole("button", { name: "Restart" });
    expect(restart).toBeDisabled();
    expect(restart).toHaveAttribute("title", "The work of the task is done.");
  });

  it("FRT-FR-KFTA, RTL-FR-FDNN: the strip of the run region ends with Merge, which opens nothing before the task waits for its merge", async () => {
    renderTab();
    const strip = await screen.findByTestId("run-pass-strip");
    const boxes = within(strip).getAllByRole("listitem");
    expect(boxes[0]).toHaveTextContent("Pass 1");
    expect(boxes[boxes.length - 1]).toHaveTextContent("Merge");
    expect(boxes[boxes.length - 1]).toHaveTextContent("no pull request yet");
    expect(within(boxes[boxes.length - 1]).queryByRole("button")).toBeNull();
    // The Merge box stands in the place of the end box, and there is one strip.
    expect(within(strip).queryByTestId("run-strip-end")).toBeNull();
    expect(screen.getAllByTestId("run-pass-strip")).toHaveLength(1);
  });

  it("FRT-FR-KFTA: the Merge box opens the merge decision where the task waits for its merge", async () => {
    state.items = state.items.map((i) => (i.itemId === "t2" ? { ...i, status: "awaiting_merge" } : i));
    runs[1] = makeRun("r2", "completed");
    renderTab("r2");
    const box = await screen.findByTestId("run-strip-merge");
    await waitFor(() => expect(box.tagName).toBe("BUTTON"));
    await userEvent.click(box);
    await waitFor(() => expect(routes.openTab.mock.calls[0]?.[0]).toEqual({ kind: "merge", itemId: "t2" }));
  });

  it("FRT-FR-LNLO, FRT-FR-HBBT, FRT-FR-ZYLZ: a question renders the answering surface with Ask @agent and the checkpoint line", async () => {
    renderTab();
    expect(await screen.findByTestId("graduation-escalation")).toHaveTextContent("Where does the state live?");
    const aside = screen.getByTestId("frt-answer-aside");
    // RTL-FR-HJEI, RTL-FR-WUSB: both stand in the card of the timeline.
    const card = within(screen.getByTestId("run-timeline")).getByTestId("run-timeline-question");
    expect(card).toContainElement(screen.getByTestId("graduation-escalation"));
    expect(card.lastElementChild).toBe(aside);
    expect(aside).toHaveTextContent("The run continues from its checkpoint. Your answer is saved in the run record.");
    await userEvent.click(within(aside).getByRole("button", { name: /^Ask @/ }));
    expect(screen.getByTestId("frt-discussion")).toBeVisible();
    expect(calls("add_comment")).toHaveLength(0);
  });

  it("FRT-FR-LNLO, GRU-FR-TWVA: a working run with an open tool-form escalation renders the answering surface in the run timeline", async () => {
    // GXD-FR-SDJY: the wait ended, so the escalation is open and not live, and
    // nothing here depends on the clock.
    runs[1] = makeRun("r2", "working", { escalation: { ...ESCALATION, route: "tool" } as never });
    discussions = [
      {
        id: "d2",
        target: { kind: "factory", surface: "run", subject: "r2" },
        fragmentTarget: null,
        comments: [{ id: "c2", author: { kind: "agent", agentId: "a1", handle: "architect" }, body: "Option 1 is simpler.", quotes: [], attachments: [], createdAt: "2026-12-20T10:01:00Z" }],
        resolved: false,
        createdAt: "x",
        updatedAt: "x",
      } as unknown as Discussion,
    ];
    renderTab("r2");
    const escalation = await screen.findByTestId("graduation-escalation");
    expect(escalation).toHaveTextContent("Where does the state live?");
    const strip = screen.getByTestId("run-pass-strip");
    expect(strip.compareDocumentPosition(escalation) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // FRT-FR-HBBT / FRT-FR-ZYLZ: the aside follows it, as for a run at rest.
    expect(screen.getByTestId("frt-answer-aside")).toHaveTextContent(
      "The run continues from its checkpoint. Your answer is saved in the run record.",
    );
    // FRT-FR-BJLJ: the open question is offered to the docked discussion too.
    expect(await screen.findByRole("button", { name: "Put option 1 in my answer" })).toBeInTheDocument();
    // GRU-FR-TWVA: the run keeps the controls of its state.
    expect(within(screen.getByTestId("frt-head")).getByRole("button", { name: "Pause" })).toBeEnabled();
  });

  it("FRT-FR-BJLJ: an agent message that names an option puts it in the answer, with the message as the note", async () => {
    discussions = [
      {
        id: "d1",
        target: { kind: "factory", surface: "run", subject: "r1" },
        fragmentTarget: null,
        comments: [{ id: "c1", author: { kind: "agent", agentId: "a1", handle: "architect" }, body: "Option 2 fits FA-16.", quotes: [], attachments: [], createdAt: "2026-12-20T10:01:00Z" }],
        resolved: false,
        createdAt: "x",
        updatedAt: "x",
      } as unknown as Discussion,
    ];
    renderTab();
    await userEvent.click(await screen.findByRole("button", { name: "Put option 2 in my answer" }));
    expect(recallAnswer("r1", 1)).toMatchObject({ selected: 2, note: "Option 2 fits FA-16." });
    expect(calls("answer_graduation_escalation")).toHaveLength(0);
  });

  it("FRT-FR-IONJ: the tab lists what the default agent did on the run under its nickname, escaped, and reads it again on its event", async () => {
    renderTab("r2");
    await screen.findByTestId("frt-head");
    expect(screen.queryByTestId("frt-maintainer")).not.toBeInTheDocument();
    const action = { id: "a1", at: "2026-12-25T10:00:00Z", kind: "restart" as const, itemId: "t2", cause: "event" as const, signals: [], until: [], outcome: "done" as const };
    maintainerActions = [
      { ...action, runId: "r2", reason: "It hangs. <b>Do not</b> start it." },
      { ...action, id: "a2", runId: "r1", reason: "Another run." },
      { ...action, id: "a3", runId: "r2", reason: "Again.", cause: "external", outcome: "stopped_only" },
    ];
    // The tab can read before it listens, so the event waits for the listener.
    await waitFor(() => expect(calls("list_maintainer_actions").length).toBeGreaterThan(0));
    await waitFor(() => {
      act(() => emit("maintainer-actions-changed"));
      expect(screen.getByTestId("frt-maintainer")).toBeInTheDocument();
    });
    const list = await screen.findByTestId("frt-maintainer");
    expect(within(list).getByRole("heading", { name: "Gerald" })).toBeInTheDocument();
    expect(within(list).getAllByRole("listitem")).toHaveLength(2);
    expect(list).toHaveTextContent("restart");
    expect(list).toHaveTextContent("stopped, not started again, by an external agent");
    expect(list).toHaveTextContent("It hangs. <b>Do not</b> start it.");
  });

  it("FRT-FR-QSTC: the live output names the sandbox and the branch it writes", async () => {
    renderTab("r2");
    const live = await screen.findByTestId("frt-live");
    await waitFor(() => expect(live).toHaveTextContent("sandbox: microsandbox · writes task/fa16-t2"));
    expect(live).toHaveTextContent("Live output · pass 1");
  });

  it("FRT-FR-QSTC, GLW-FR-KHGP: the live output shows the rows of the log, and a call in it opens", async () => {
    runs[1] = makeRun("r2", "working", {
      observability: makeObservability({
        stageHistory: [{ from: "queued", to: "working", pass: 1, at: "2026-12-20T09:00:00Z", reason: "work_started" }],
      }),
      logs: makeLogs({ activity: [{ phaseId: "working", pass: 1 }] }),
    });
    const answer = invokeMock.getMockImplementation();
    invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
      if (cmd === "read_graduation_log_rows") {
        return Promise.resolve(
          makeRowPage({
            runId: "r2",
            status: "available",
            rows: [makeLogRow(1, "Testing."), makeCallRow(2, { outcome: "failed", exitCode: 1 })],
          }),
        );
      }
      if (cmd === "read_graduation_call_detail") {
        return Promise.resolve({ sequence: 2, state: "kept", output: { text: "FAIL", cut: false } });
      }
      return answer?.(cmd, args);
    });
    renderTab("r2");
    const live = await screen.findByTestId("frt-live");
    expect(await within(live).findByText("Testing.")).toBeInTheDocument();
    // The newest page of the current phase, with no protocol event.
    expect(calls("read_graduation_log_rows")[0]).toMatchObject({
      phaseId: "working",
      pass: { kind: "pass", pass: 1 },
      filter: "all",
      protocol: false,
    });
    await userEvent.click(within(live).getByRole("button", { name: /^Bash, Run the tests, .*exit 1/ }));
    expect(await within(live).findByText("FAIL")).toBeInTheDocument();
  });

  it("FRT-FR-VESF, FRT-FR-PZXM, FRT-FR-XAWL, FRT-FR-JAYF, FRT-FR-BAOS: a failed run shows the failure view in place of the live output", async () => {
    renderTab("r3");
    const view = await screen.findByTestId("frt-failure");
    expect(screen.queryByTestId("frt-live")).toBeNull();
    expect(view).toHaveTextContent("The work stays on its branch. Nothing is merged.");
    expect(view).toHaveTextContent("Other runs continue.");
    // FRT-FR-XAWL: the timeline under the view holds the verdict, with the
    // review profile of the item, and the view repeats none of it.
    const review = screen.getByTestId("run-timeline-review");
    expect(review).toHaveTextContent("asked for a revision");
    expect(review).toHaveTextContent("Order of equal items is not stable");
    await waitFor(() => expect(screen.getByTestId("run-timeline-review-profile")).toHaveTextContent("Codex"));
    expect(view).not.toHaveTextContent("Order of equal items is not stable");
    for (const name of ["Answer and continue", "Restart the run", "Re-plan the task", "Amend the HLD"]) {
      expect(view).toHaveTextContent(name);
    }
    expect(within(view).getByRole("button", { name: "Answer…" })).toBeDisabled();
    expect(view).toHaveTextContent("A failed run cannot continue.");
  });

  it("FRT-FR-TEHT: Re-plan opens the change request tab, and Amend the HLD opens the cited feature", async () => {
    renderTab("r3");
    const view = await screen.findByTestId("frt-failure");
    expect(view).toHaveTextContent("resets its approval");
    await userEvent.click(within(view).getByRole("button", { name: "Re-plan" }));
    await waitFor(() => expect(routes.openTab).toHaveBeenCalledWith({ kind: "change_request", itemId: "f1" }, "Change request"));
    await userEvent.click(within(view).getByRole("button", { name: "Open the HLD" }));
    await waitFor(() => expect(routes.openFile).toHaveBeenCalledWith("docs/HLD.md"));
  });

  it("FRT-FR-VESF, FRT-FR-BAOS: a run that spent its pass budget shows the failure view, and Answer goes to its Continue", async () => {
    runs[0] = makeRun("r1", "awaiting_author", { checkpoint: { pass: 3, passLimit: 3, passFloor: 1 } });
    renderTab();
    const view = await screen.findByTestId("frt-failure");
    expect(view).toHaveTextContent("did not end inside the pass budget");
    await userEvent.click(within(view).getByRole("button", { name: "Answer…" }));
    await waitFor(() => expect(document.activeElement?.getAttribute("data-action")).toBe("continue"));
  });
});

describe("the cost gate and the discussion", () => {
  it("FRT-FR-HQHM, FRT-FR-RQTO, FRT-FR-RITP: a reached limit shows the banner; Keep paused collapses it and changes nothing", async () => {
    milestoneSpend = { ...milestoneSpend, money: 120, reached: true };
    renderTab();
    const gate = await screen.findByTestId("frt-cost-gate");
    expect(gate).toHaveTextContent("Cost gate: Beta has spent $120.00 of its $120.00 limit.");
    expect(gate).toHaveTextContent("1 run in flight continues.");
    expect(calls("load_factory_spend")).toContainEqual({ scope: { kind: "milestone", itemId: "m1" } });
    await userEvent.click(within(gate).getByRole("button", { name: "Keep paused" }));
    expect(screen.queryByTestId("frt-cost-gate")).toBeNull();
    expect(calls("set_factory_limit")).toHaveLength(0);
  });

  it("FRT-FR-LXBY, FRT-FR-WNWQ: Raise limit sets the new limit, and a cleared gate offers Resume new runs", async () => {
    milestoneSpend = { ...milestoneSpend, money: 120, reached: true };
    state.paused = { reason: "cost_gate", at: "x" };
    renderTab();
    const gate = await screen.findByTestId("frt-cost-gate");
    await userEvent.click(within(gate).getByRole("button", { name: "Raise limit…" }));
    const money = within(gate).getByLabelText("Money limit, USD");
    await userEvent.clear(money);
    await userEvent.type(money, "150");
    await userEvent.click(within(gate).getByRole("button", { name: "Set limit" }));
    expect(calls("set_factory_limit")).toEqual([{ scope: { kind: "milestone", itemId: "m1" }, limit: { money: 150, tokens: null } }]);
    await userEvent.click(await within(screen.getByTestId("frt-cost-gate")).findByRole("button", { name: "Resume new runs" }));
    expect(calls("resume_factory")).toHaveLength(1);
    expect(logInfo).toHaveBeenCalledWith(["frontend"], "factory limit raised", { runId: "r1", scope: "milestone", cleared: true });
  });

  it("FRT-FR-RMCU: an open on the cost gate shows a banner that the tab had collapsed", async () => {
    milestoneSpend = { ...milestoneSpend, reached: true };
    renderTab();
    await userEvent.click(within(await screen.findByTestId("frt-cost-gate")).getByRole("button", { name: "Keep paused" }));
    act(() => requestTabView(factoryTabId(target("r1")), "cost_gate"));
    expect(await screen.findByTestId("frt-cost-gate")).toBeInTheDocument();
  });

  it("FRT-FR-MZIA, FRT-FR-VCUS: the discussion column follows the selected run, so each run keeps its own thread", async () => {
    const thread = (id: string, runId: string, body: string) =>
      ({
        id,
        target: { kind: "factory", surface: "run", subject: runId },
        fragmentTarget: null,
        comments: [{ id: `c-${id}`, author: { kind: "agent", agentId: "a1", handle: "architect" }, body, quotes: [], attachments: [], createdAt: "2026-12-20T10:01:00Z" }],
        resolved: false,
        createdAt: "x",
        updatedAt: "x",
      }) as unknown as Discussion;
    discussions = [thread("d1", "r1", "Thread of the first run."), thread("d2", "r2", "Thread of the second run.")];
    patchDiscussionRail(factoryColumn("run:r1"), { selectedThreadId: "d1" });
    patchDiscussionRail(factoryColumn("run:r2"), { selectedThreadId: "d2" });
    renderTab();
    expect(await screen.findByText("Thread of the first run.")).toBeInTheDocument();
    await userEvent.click(await screen.findByTestId("frt-rail-r2"));
    expect(await screen.findByText("Thread of the second run.")).toBeInTheDocument();
    expect(screen.queryByText("Thread of the first run.")).toBeNull();
  });

  it("FRT-FR-VCUS: the discussion is of the surface run, or failure while the failure view shows", async () => {
    renderTab();
    await waitFor(() => expect(calls("get_factory_discussion_context")[0]).toMatchObject({ target: { kind: "factory", surface: "run", subject: "r1" } }));
    await userEvent.click(screen.getByTestId("frt-rail-r3"));
    await waitFor(() =>
      expect(calls("get_factory_discussion_context")).toContainEqual(expect.objectContaining({ target: { kind: "factory", surface: "failure", subject: "r3" } })),
    );
  });
});

describe("an entry of the inbox", () => {
  const NOTES = {
    agentNotes: [
      { id: "n1", level: "warning", text: "A risk.", turnKind: "work", pass: 1, at: "2026-12-20T09:00:00Z", state: "new" },
    ],
    followUps: [
      {
        id: "f1",
        kind: "task",
        title: "A task",
        description: "d",
        reason: "r",
        turnKind: "work",
        pass: 1,
        at: "2026-12-20T09:00:00Z",
        state: "proposed",
      },
    ],
  };

  it("DCC-FR-ZIOD: an open that names a note brings its row into view with the focus, and a later request moves it to a follow-up", async () => {
    runs[1] = makeRun("r2", "working", NOTES as never);
    openRunTab("r2", "run", "note:n1");
    renderTab("r2");
    const note = await screen.findByTestId("graduation-agent-note-n1");
    await waitFor(() => expect(note).toHaveFocus());
    act(() => openRunTab("r2", "run", "follow_up:f1"));
    await waitFor(() => expect(screen.getByTestId("graduation-follow-up-f1")).toHaveFocus());
    // A read of the run again moves the focus nowhere.
    const reads = calls("list_graduation_queue").length;
    const elsewhere = screen.getByTestId("graduation-agent-note-n1");
    act(() => elsewhere.focus());
    runs[1] = makeRun("r2", "working", {
      ...NOTES,
      agentNotes: [...NOTES.agentNotes, { ...NOTES.agentNotes[0], id: "n2", text: "Marker." }],
    } as never);
    act(() => emit("graduation-run-changed", { runId: "r2", state: "working" }));
    await screen.findByTestId("graduation-agent-note-n2");
    await settle();
    expect(calls("list_graduation_queue").length).toBeGreaterThan(reads);
    expect(elsewhere).toHaveFocus();
  });

  it("DCC-FR-ZIOD: a tab that holds an older read reads the run once more, and the new entry takes the focus", async () => {
    renderTab("r2");
    await screen.findByTestId("frt-region");
    // The note comes after the tab read the run, with no run event.
    runs[1] = makeRun("r2", "working", NOTES as never);
    act(() => openRunTab("r2", "run", "note:n1"));
    const note = await screen.findByTestId("graduation-agent-note-n1");
    await waitFor(() => expect(note).toHaveFocus());
  });

  it("DCC-FR-ZIOD: an entry that the run does not hold after one more read ends the request, so a later read that adds it takes no focus", async () => {
    openRunTab("r2", "run", "note:n1");
    renderTab("r2");
    await screen.findByTestId("frt-region");
    // The read once more finds no entry either, and ends the request.
    await waitFor(() => expect(calls("list_graduation_queue").length).toBeGreaterThanOrEqual(2));
    await settle();
    runs[1] = makeRun("r2", "working", NOTES as never);
    act(() => emit("graduation-run-changed", { runId: "r2", state: "working" }));
    const note = await screen.findByTestId("graduation-agent-note-n1");
    // The effects of that render have run before the check.
    await settle();
    expect(note).not.toHaveFocus();
  });
});
