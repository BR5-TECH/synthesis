/**
 * The Factory region on the Dashboard (`FRG-factory-region.md`, and
 * `DSH-dashboard.md` DSH-FR-03, DSH-FR-DFDW for the region).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { Dashboard } from "../Dashboard";
import { flushLogs, resetLogBufferForTest } from "../../logging";
import { resetLayoutPreferencesCache } from "../../state/layoutPreferences";
import { factoryKindColumn, discussionColumnState, resetDiscussionColumns, restoreDiscussionColumns } from "../../state/discussionColumn";
import { resetToasts, visibleToasts } from "../../state/toasts";
import { configureFactoryShell, resetFactoryTabsForTest, takeHldRequest, type FactoryShellRoutes } from "../../state/factoryTabs";
import { coverageResult, factoryState, gaps, hldIndex, inboxItem, settings, spend, PLAN_DOC } from "../../test/factoryFixtures";
import type { DeliveryMilestones, FactoryState, HldIndex, InboxItem, LayoutPreferences } from "../../types";
import type { ReconcileFinding } from "../../types/reconcile";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

const listeners: Record<string, ((payload: unknown) => void)[]> = {};
function emitEvent(name: string, payload: unknown = {}) {
  (listeners[name] ?? []).forEach((handler) => handler(payload));
}
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    const wrapped = (payload: unknown) => handler({ payload });
    (listeners[name] ??= []).push(wrapped);
    return () => {
      listeners[name] = (listeners[name] ?? []).filter((h) => h !== wrapped);
    };
  }),
}));

const clock = () => new Date("2026-11-14T12:00:00.000Z");

const milestone = (itemId: string, name: string, current = false) => ({
  itemId,
  name,
  due: null,
  state: "in_progress" as const,
  leafCounts: { notStarted: 1, drafting: 0, inProgress: 0, done: 0, dropped: 0 },
  blockedLeaves: 0,
  current,
});

let delivery: DeliveryMilestones;
let index: HldIndex;
let state: FactoryState;
let inbox: InboxItem[];
let layout: LayoutPreferences;
let handlers: Record<string, (args: Record<string, unknown>) => unknown>;
let findings: ReconcileFinding[];

const finding = (id: string, kind: ReconcileFinding["kind"]): ReconcileFinding => ({
  id,
  kind,
  featureId: "FA-1",
  itemIds: [],
  evidence: { commits: [], runId: null, hasProof: false, answers: [] },
  proposalRef: null,
  mergedAt: "2026-11-14T10:00:00.000Z",
});

function calls(cmd: string) {
  return invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);
}

beforeEach(() => {
  resetLogBufferForTest();
  resetLayoutPreferencesCache();
  resetToasts();
  resetDiscussionColumns();
  // A test that fails before its own cleanup leaves no shell routes and no HLD request to the next one.
  resetFactoryTabsForTest();
  configureFactoryShell(null);
  for (const k in listeners) delete listeners[k];
  delivery = {
    source: { kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" },
    planName: "Plan",
    milestones: [milestone("m1", "Beta", true), milestone("m2", "GA")],
    readAt: null,
    stale: false,
  };
  index = hldIndex();
  state = factoryState();
  inbox = [
    inboxItem("q1", "run_question", { title: "Which window?", runId: "r-t4", featureIds: ["FA-2"], askedBy: "implementation agent" }),
    inboxItem("a1", "feature", { title: "Features of Beta", itemId: "m1", featureIds: ["SV-1"] }),
    inboxItem("c1", "change_request", { title: "Requests of Card capture", itemId: "f1", featureIds: ["FA-1"] }),
    inboxItem("mg", "merge", { title: "Tokenize", itemId: "t1", runId: "r-t1", featureIds: ["FA-1"] }),
  ];
  layout = {};
  handlers = {};
  findings = [];
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    if (handlers[cmd]) return Promise.resolve().then(() => handlers[cmd](args));
    switch (cmd) {
      case "append_log_records":
      case "save_layout_preferences":
        return Promise.resolve();
      case "load_layout_preferences":
        return Promise.resolve(layout);
      case "list_recently_edited_artifacts":
      case "list_active_drafts":
      case "list_recent_agent_runs":
        return Promise.resolve([]);
      case "list_pending_git_activity":
        return Promise.resolve({ modifiedArtifacts: 0, modifiedSourceFiles: 0, unpushedCommits: null, fetchableCommits: null });
      case "load_delivery_milestones":
        return Promise.resolve(delivery);
      case "get_delivery_source":
        return Promise.resolve(delivery.source);
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: JSON.stringify(PLAN_DOC), checksum: "c" });
      case "get_factory_state":
        return Promise.resolve(state);
      case "load_hld_index":
        return Promise.resolve(index);
      case "load_hld_gaps":
        return Promise.resolve({ ...gaps(), offHldSpecifications: ["specs/a.md"] });
      case "list_factory_inbox":
        return Promise.resolve(inbox);
      case "get_factory_settings":
        return Promise.resolve(settings({ components: [{ name: "desktop", path: "." }, { name: "server", path: "server" }] }));
      case "load_factory_spend":
        return Promise.resolve(spend({ scope: args.scope as never }));
      case "list_reconcile_findings":
        return Promise.resolve(findings);
      case "load_task_coverage":
        return Promise.resolve([]);
      default:
        return Promise.reject(new Error(`unexpected command ${cmd}`));
    }
  });
});
afterEach(cleanup);

function renderDashboard() {
  const props = {
    onOpenArtifact: vi.fn(),
    onOpenRuns: vi.fn(),
    onOpenGit: vi.fn(),
    onOpenRun: vi.fn(),
    onShowDeliveryItem: vi.fn(),
  };
  render(<Dashboard {...props} clock={clock} projectKey="/p" />);
  return props;
}

const region = () => screen.findByTestId("factory-region");

describe("Factory region: place and visibility", () => {
  it("FRG-FR-PMVX, FRG-FR-FEJR, DSH-FR-03: the region is first, with header, HLD line, Delivery, inbox, and queue in order", async () => {
    renderDashboard();
    const el = await region();
    expect(el.parentElement?.firstElementChild).toBe(el);
    await within(el).findByTestId("dashboard-delivery");
    const order = [...el.children].map((c) => c.getAttribute("data-testid"));
    expect(order).toEqual(["factory-header", "factory-hld-line", "dashboard-delivery", "decision-inbox", "work-queue"]);
  });

  it("FRG-FR-PMVX: absent with no HLD file and a none source", async () => {
    index = { files: [], duplicates: [] };
    delivery = { ...delivery, source: { kind: "none", reason: "no_source" }, milestones: [] };
    renderDashboard();
    await waitFor(() => expect(calls("load_hld_index")).toHaveLength(1));
    await screen.findByText("Nothing here yet");
    expect(screen.queryByTestId("factory-region")).toBeNull();
  });

  it("FRG-FR-PMVX: shown with an HLD file and a none source", async () => {
    delivery = { ...delivery, source: { kind: "none", reason: "no_source" }, milestones: [] };
    renderDashboard();
    expect(await region()).toBeInTheDocument();
  });
});

describe("Factory region: header", () => {
  it("FRG-FR-POKI, FRG-FR-TVLZ: the eyebrow, the source line, and the component filter with Program first", async () => {
    renderDashboard();
    const head = await screen.findByTestId("factory-header");
    expect(within(head).getByText("Factory")).toBeInTheDocument();
    expect(await within(head).findByText("2 HLD files · 4 features")).toBeInTheDocument();
    const filter = await within(head).findByRole("radiogroup", { name: "Component" });
    expect(within(filter).getAllByRole("radio").map((r) => r.textContent)).toEqual(["Program", "desktop", "server"]);
    expect(within(filter).getByRole("radio", { name: "Program" })).toHaveAttribute("aria-checked", "true");
  });

  it("FRG-FR-UJCR, FRG-FR-QOFK: a level is set with no confirmation, and the control shows the level the core returns", async () => {
    handlers.set_factory_autonomy = () => ({ ...state, autonomy: { project: "next_gate", milestones: [] } });
    renderDashboard();
    const control = await screen.findByRole("radiogroup", { name: "Autonomy" });
    expect(within(control).getByRole("radio", { name: "Step by step" })).toHaveAttribute("aria-checked", "true");
    await userEvent.click(within(control).getByRole("radio", { name: "Batch" }));
    expect(calls("set_factory_autonomy")).toEqual([{ scope: { kind: "project" }, level: "batch" }]);
    await waitFor(() =>
      expect(within(control).getByRole("radio", { name: "Run to next gate" })).toHaveAttribute("aria-checked", "true"),
    );
    expect(within(control).getByRole("radio", { name: "Batch" })).toHaveAttribute("aria-checked", "false");
  });

  it("FRG-FR-QOFK: a refused level keeps the shown level and shows an error toast", async () => {
    handlers.set_factory_autonomy = () => Promise.reject({ code: "no_project_open", message: "No project is open." });
    renderDashboard();
    const control = await screen.findByRole("radiogroup", { name: "Autonomy" });
    await userEvent.click(within(control).getByRole("radio", { name: "Batch" }));
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    expect(visibleToasts()[0]).toMatchObject({ level: "Error", body: "No project is open." });
    expect(within(control).getByRole("radio", { name: "Step by step" })).toHaveAttribute("aria-checked", "true");
  });

  it("FRG-FR-SYJN: Pause new runs pauses with the reason author; a paused Factory says who and offers Resume", async () => {
    handlers.pause_factory = () => ({ ...state, paused: { reason: "author", at: "x" } });
    renderDashboard();
    await userEvent.click(await screen.findByRole("button", { name: "Pause new runs" }));
    expect(calls("pause_factory")).toEqual([{ reason: "author" }]);
    expect(await screen.findByTestId("factory-paused")).toHaveTextContent("New runs paused by you");
    handlers.resume_factory = () => ({ ...state, paused: null });
    await userEvent.click(screen.getByRole("button", { name: "Resume" }));
    expect(calls("resume_factory")).toHaveLength(1);
    expect(await screen.findByRole("button", { name: "Pause new runs" })).toBeInTheDocument();
  });

  it("FRG-FR-SYJN: a pause by the cost limit is named", async () => {
    state = factoryState({ paused: { reason: "cost_gate", at: "x" } });
    renderDashboard();
    expect(await screen.findByTestId("factory-paused")).toHaveTextContent("New runs paused by the cost limit");
  });

  it("FRG-FR-SYJN: a pause by an agent names the Factory Floor", async () => {
    state = factoryState({ paused: { reason: "agent", at: "x" } });
    renderDashboard();
    expect(await screen.findByTestId("factory-paused")).toHaveTextContent("New runs paused by the Factory Floor");
    expect(screen.getByRole("button", { name: "Resume" })).toBeInTheDocument();
  });

  it("FRG-FR-SYJN, FRG-FR-ZPKP: a refused pause and a refused resume show an error toast and keep the shown state", async () => {
    handlers.pause_factory = () => Promise.reject({ code: "no_project_open", message: "No project is open." });
    renderDashboard();
    await userEvent.click(await screen.findByRole("button", { name: "Pause new runs" }));
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    expect(visibleToasts()[0]).toMatchObject({ level: "Error", body: "No project is open." });
    expect(screen.getByRole("button", { name: "Pause new runs" })).toBeInTheDocument();
    cleanup();
    resetToasts();
    state = factoryState({ paused: { reason: "author", at: "x" } });
    handlers.resume_factory = () => Promise.reject({ code: "no_project_open", message: "No project is open." });
    renderDashboard();
    await userEvent.click(await screen.findByRole("button", { name: "Resume" }));
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    expect(visibleToasts()[0]).toMatchObject({ level: "Error", body: "No project is open." });
    expect(screen.getByTestId("factory-paused")).toHaveTextContent("New runs paused by you");
  });

  it("FRG-FR-UJCR: the autonomy control is disabled while a change is under way", async () => {
    let answer!: (s: FactoryState) => void;
    handlers.set_factory_autonomy = () => new Promise<FactoryState>((res) => (answer = res));
    renderDashboard();
    const control = await screen.findByRole("radiogroup", { name: "Autonomy" });
    await userEvent.click(within(control).getByRole("radio", { name: "Batch" }));
    await waitFor(() => expect(within(control).getByRole("radio", { name: "Batch" })).toBeDisabled());
    expect(within(control).getByRole("radio", { name: "Step by step" })).toBeDisabled();
    expect(calls("set_factory_autonomy")).toHaveLength(1);
    await act(async () => answer({ ...state, autonomy: { project: "batch", milestones: [] } }));
    await waitFor(() => expect(within(control).getByRole("radio", { name: "Batch" })).toBeEnabled());
    expect(within(control).getByRole("radio", { name: "Batch" })).toHaveAttribute("aria-checked", "true");
  });

  it("FRG-FR-DZQO, FRG-FR-QKQU: the spend of the project, then of the selected milestone", async () => {
    handlers.load_factory_spend = (args) =>
      (args.scope as { kind: string }).kind === "milestone"
        ? spend({ scope: args.scope as never, money: 7 })
        : spend({ scope: args.scope as never });
    renderDashboard();
    const line = await screen.findByTestId("factory-spend");
    await waitFor(() => expect(line).toHaveTextContent("$41.20 · project"));
    expect(line.getAttribute("title")).toContain("1 without money from the vendor");
    await userEvent.click(await screen.findByTestId("delivery-milestone-m2"));
    await waitFor(() => expect(screen.getByTestId("factory-spend")).toHaveTextContent("$7.00 · GA"));
    expect(calls("load_factory_spend")).toContainEqual({ scope: { kind: "milestone", itemId: "m2" } });
  });

  it("DSH-FR-MFWR, DSH-FR-DFDW, FRG-FR-QKQU: the map control of a milestone opens the map and leaves the spend scope and the selection as they are", async () => {
    handlers.load_factory_spend = (args) => spend({ scope: args.scope as never });
    const { onShowDeliveryItem } = renderDashboard();
    const line = await screen.findByTestId("factory-spend");
    await waitFor(() => expect(line).toHaveTextContent("· project"));
    const reads = calls("load_factory_spend").length;
    await userEvent.click(await screen.findByTestId("delivery-map-m2"));
    expect(onShowDeliveryItem).toHaveBeenCalledWith("m2");
    expect(screen.getByTestId("delivery-milestone-m2")).toHaveAttribute("aria-pressed", "false");
    expect(document.querySelector('[data-selected="true"]')).toBeNull();
    expect(screen.getByTestId("factory-spend")).toHaveTextContent("· project");
    expect(calls("load_factory_spend")).toHaveLength(reads);
    await userEvent.click(screen.getByTestId("delivery-milestone-m2"));
    expect(screen.getByTestId("delivery-milestone-m2")).toHaveAttribute("aria-pressed", "true");
    await waitFor(() =>
      expect(calls("load_factory_spend")).toContainEqual({ scope: { kind: "milestone", itemId: "m2" } }),
    );
  });

  it("FRG-FR-WTPW: a reached limit takes the danger tone and the words limit reached", async () => {
    handlers.load_factory_spend = (args) => spend({ scope: args.scope as never, limit: { money: 40, tokens: null }, reached: true });
    renderDashboard();
    const line = await screen.findByTestId("factory-spend");
    expect(line).toHaveTextContent("$41.20 of $40.00 · project · limit reached");
    expect(line).toHaveAttribute("data-reached", "true");
  });
});

describe("Factory region: the limit dialog", () => {
  const limitOf = (scope: { kind: string; itemId?: string; name?: string }) =>
    scope.kind === "milestone" ? { money: 50, tokens: null } : scope.kind === "release" ? { money: null, tokens: 900_000 } : null;

  async function openForGa() {
    delivery.milestones[1] = { ...delivery.milestones[1], release: "R1" } as DeliveryMilestones["milestones"][number];
    handlers.load_factory_spend = (args) => spend({ scope: args.scope as never, limit: limitOf(args.scope as never) });
    renderDashboard();
    await userEvent.click(await screen.findByTestId("delivery-milestone-m2"));
    await waitFor(() => expect(screen.getByTestId("factory-spend")).toHaveTextContent("· GA"));
    await userEvent.click(screen.getByRole("button", { name: "Set limit…" }));
    return screen.findByTestId("factory-limit-dialog");
  }

  it("FRG-FR-OIFA, FRG-FR-DEIV: Set limit… opens one dialog for the selected milestone with its stored limit, and the release is a scope choice", async () => {
    const dialog = await openForGa();
    expect(within(dialog).getByRole("radio", { name: "Milestone GA" })).toBeChecked();
    await waitFor(() => expect(within(dialog).getByTestId("factory-limit-stored")).toHaveTextContent("The limit is $50.00."));
    expect(within(dialog).getByLabelText("Money (USD)")).toHaveValue("50");
    expect(within(dialog).getByLabelText("Tokens")).toHaveValue("");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Release R1" }));
    await waitFor(() => expect(within(dialog).getByTestId("factory-limit-stored")).toHaveTextContent("The limit is 900,000 tokens."));
    expect(calls("load_factory_spend")).toContainEqual({ scope: { kind: "release", name: "R1" } });
    expect(within(dialog).getByLabelText("Money (USD)")).toHaveValue("");
  });

  it("FRG-FR-DEIV, FRG-FR-ASPK: Save sends the units that are filled, closes the dialog, reads the spend again, and adds no gate", async () => {
    handlers.set_factory_limit = (args) => spend({ scope: args.scope as never });
    const dialog = await openForGa();
    const money = within(dialog).getByLabelText("Money (USD)");
    await waitFor(() => expect(money).toHaveValue("50"));
    await userEvent.clear(money);
    await userEvent.type(within(dialog).getByLabelText("Tokens"), "200000");
    const reads = calls("load_factory_spend").length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(calls("set_factory_limit")).toEqual([{ scope: { kind: "milestone", itemId: "m2" }, limit: { money: null, tokens: 200000 } }]);
    await waitFor(() => expect(screen.queryByTestId("factory-limit-dialog")).toBeNull());
    await waitFor(() => expect(calls("load_factory_spend").length).toBeGreaterThan(reads));
    expect(calls("load_factory_spend").slice(-1)[0]).toEqual({ scope: { kind: "milestone", itemId: "m2" } });
    expect(visibleToasts().some((t) => t.title === "Limit saved")).toBe(true);
    for (const gate of ["pause_factory", "approve_factory_item", "revoke_factory_approval", "set_factory_autonomy"]) {
      expect(calls(gate)).toEqual([]);
    }
  });

  it("FRG-FR-DEIV: Clear limit sends no limit for the chosen scope", async () => {
    handlers.set_factory_limit = (args) => spend({ scope: args.scope as never });
    const dialog = await openForGa();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Release R1" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Clear limit" }));
    expect(calls("set_factory_limit")).toEqual([{ scope: { kind: "release", name: "R1" }, limit: null }]);
    await waitFor(() => expect(screen.queryByTestId("factory-limit-dialog")).toBeNull());
    expect(visibleToasts().some((t) => t.title === "Limit cleared")).toBe(true);
  });

  it("FRG-FR-ASPK: a refused write keeps the dialog open and shows the error in it", async () => {
    handlers.set_factory_limit = () => Promise.reject({ code: "limit_invalid", message: "limit_invalid" });
    const dialog = await openForGa();
    const money = within(dialog).getByLabelText("Money (USD)");
    await waitFor(() => expect(money).toHaveValue("50"));
    await userEvent.clear(money);
    await userEvent.type(money, "0");
    await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(await within(dialog).findByTestId("factory-limit-error")).toHaveTextContent("The limit is not valid.");
    expect(screen.getByTestId("factory-limit-dialog")).toBeInTheDocument();
  });

  it("FRG-FR-OIFA: with no milestone selected the dialog is for the project, which has no limit, and offers no Save", async () => {
    renderDashboard();
    await screen.findByTestId("factory-spend");
    await userEvent.click(screen.getByRole("button", { name: "Set limit…" }));
    const dialog = await screen.findByTestId("factory-limit-dialog");
    expect(within(dialog).getByTestId("factory-limit-project")).toHaveTextContent("The project has no limit of its own.");
    expect(within(dialog).queryByRole("button", { name: "Save" })).toBeNull();
    await userEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    expect(screen.queryByTestId("factory-limit-dialog")).toBeNull();
    expect(calls("set_factory_limit")).toEqual([]);
  });
});

describe("Factory region: HLD line and filters", () => {
  it("FRG-FR-LYUU, FRG-FR-NNAN, FRG-FR-KQVD: six steps; the HLD features step warns with both counts and names the specs not in the HLD", async () => {
    renderDashboard();
    const step = await screen.findByTestId("factory-step-features");
    await waitFor(() => expect(step).toHaveTextContent("1 not planned · 1 changed"));
    expect(step).toHaveAttribute("data-warn", "true");
    expect(within(step).getByText("1 spec not in the HLD")).toBeInTheDocument();
    expect(screen.getByTestId("factory-hld-line").querySelectorAll(".fac-step")).toHaveLength(6);
  });

  it("FRG-FR-MFEZ, TCC-FR-PNFF, TCC-FR-BDGU, TCC-FR-CAHA: an old coverage check shows under the HLD line, opens its feature, follows the component, and goes when it is checked again", async () => {
    let old = true;
    handlers.load_task_coverage = () => [coverageResult({ old })];
    renderDashboard();
    const line = await screen.findByTestId("coverage-old-line");
    expect(screen.getByTestId("factory-hld-line").nextElementSibling).toBe(line);
    await waitFor(() => expect(line).toHaveTextContent("Task coverage is old:Card capture"));
    const openTab = vi.fn();
    configureFactoryShell({ openTab } as unknown as FactoryShellRoutes);
    await userEvent.click(within(line).getByRole("button", { name: "Card capture" }));
    expect(openTab).toHaveBeenCalledWith({ kind: "plan_feature", itemId: "f1" }, expect.anything());
    configureFactoryShell(null);
    await userEvent.click(await screen.findByRole("radio", { name: "server" }));
    expect(screen.queryByTestId("coverage-old-line")).toBeNull();
    await userEvent.click(screen.getByRole("radio", { name: "desktop" }));
    expect(await screen.findByTestId("coverage-old-line")).toBeInTheDocument();
    old = false;
    emitEvent("factory-changed", { revision: "rev-1" });
    await waitFor(() => expect(screen.queryByTestId("coverage-old-line")).toBeNull());
  });

  it("FRG-FR-SHHG, FRG-FR-LJNN: To merge counts the items with the proof attached, and Merged the findings to reconcile, read again on their event", async () => {
    state = factoryState({
      items: state.items.map((i) =>
        i.itemId === "t1"
          ? { ...i, latestRun: { runId: "r-t1", state: "completed", pass: 1, phase: "proof" as const, proof: "attached" as const } }
          : i,
      ),
    });
    findings = [finding("a", "hld_hunk"), finding("b", "in_sync")];
    renderDashboard();
    await waitFor(() => expect(screen.getByTestId("factory-step-to_merge")).toHaveTextContent("1 with proof"));
    await waitFor(() => expect(screen.getByTestId("factory-step-merged")).toHaveTextContent("1 to reconcile"));
    await waitFor(() => expect((listeners["reconcile-findings-changed"] ?? []).length).toBeGreaterThan(0));
    findings = [finding("a", "hld_hunk"), finding("c", "off_hld")];
    emitEvent("reconcile-findings-changed", { open: 2, running: false });
    await waitFor(() => expect(screen.getByTestId("factory-step-merged")).toHaveTextContent("2 to reconcile"));
  });

  it("FRG-FR-SMQR: each step opens its place", async () => {
    const props = renderDashboard();
    await userEvent.click(await screen.findByTestId("factory-step-features"));
    expect(props.onOpenArtifact).toHaveBeenCalledWith({ id: "docs/HLD.md", name: "HLD.md" });
    // HLE-FR-ESMW: the HLD file takes the Gaps filter when its tab opens.
    expect(takeHldRequest("docs/HLD.md")).toEqual({ gapFilter: true });
    await userEvent.click(screen.getByTestId("factory-step-in_runs"));
    expect(props.onOpenRuns).toHaveBeenCalled();
    // RCT-FR-TOFZ: Merged opens the Reconcile tab.
    const openTab = vi.fn();
    configureFactoryShell({ openTab } as unknown as FactoryShellRoutes);
    await userEvent.click(screen.getByTestId("factory-step-merged"));
    expect(openTab).toHaveBeenCalledWith({ kind: "reconcile" }, "Reconcile");
    configureFactoryShell(null);
  });

  it("FRG-FR-SMQR, INB-FR-VBTJ: Approved filters the inbox to features, and the chip clears the filter", async () => {
    renderDashboard();
    const box = await screen.findByTestId("decision-inbox");
    await within(box).findByText("Which window?");
    await userEvent.click(screen.getByTestId("factory-step-approved"));
    expect(within(box).queryByText("Which window?")).toBeNull();
    expect(within(box).getByText("Features of Beta")).toBeInTheDocument();
    await userEvent.click(within(box).getByRole("button", { name: "Clear the filter features" }));
    expect(within(box).getByText("Which window?")).toBeInTheDocument();
  });

  it("FRG-FR-YHJH: a component filters the HLD line, the inbox, and the queue, writes nothing to the Factory, and is restored per project", async () => {
    renderDashboard();
    const box = await screen.findByTestId("decision-inbox");
    await within(box).findByText("Which window?");
    await screen.findByTestId("queue-lane-f1");
    // The HLD index is read before the filter applies to it.
    expect(await screen.findByText("2 HLD files · 4 features")).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("radio", { name: "server" }));
    expect(within(box).queryByText("Which window?")).toBeNull();
    expect(within(box).getByText("Features of Beta")).toBeInTheDocument();
    expect(screen.queryByTestId("queue-lane-f1")).toBeNull();
    expect(screen.getByTestId("queue-lane-f2")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByTestId("factory-source")).toHaveTextContent("from HLD.md · 1 feature"));
    await waitFor(() => expect(calls("save_layout_preferences").length).toBeGreaterThan(0));
    const saved = calls("save_layout_preferences").pop() as { prefs?: LayoutPreferences } & LayoutPreferences;
    expect(JSON.stringify(saved)).toContain('"component":"server"');
    expect(calls("set_factory_settings")).toHaveLength(0);
  });

  it("FRG-FR-YHJH, DSH-FR-DFDW: the restored view selects the component and the milestone", async () => {
    layout = { factoryView: { component: "server", selectedMilestone: "m2" } };
    renderDashboard();
    await waitFor(() => expect(screen.getByRole("radio", { name: "server" })).toHaveAttribute("aria-checked", "true"));
    expect(await screen.findByTestId("delivery-milestone-m2")).toHaveAttribute("aria-pressed", "true");
  });

  it("DSH-FR-DFDW, WQU-FR-PEJC: a restored milestone that the plan no longer holds reads as no selection", async () => {
    layout = { factoryView: { component: "server", selectedMilestone: "gone" } };
    renderDashboard();
    // The restored view has landed once the restored component is checked.
    await waitFor(() => expect(screen.getByRole("radio", { name: "server" })).toHaveAttribute("aria-checked", "true"));
    const queue = await screen.findByTestId("work-queue");
    await within(queue).findByTestId("queue-lane-f2");
    // WQU-FR-PEJC: the queue falls back to the current milestone.
    expect(within(queue).getByText("Beta", { selector: ".fac-queue__milestone" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByTestId("factory-spend")).toHaveTextContent("· project"));
    expect(calls("load_factory_spend")).not.toContainEqual({ scope: { kind: "milestone", itemId: "gone" } });
  });

  it("WQU-FR-LGEC: a change of the selected milestone reads the Factory state again", async () => {
    renderDashboard();
    await screen.findByTestId("queue-lane-f1");
    const before = calls("get_factory_state").length;
    await userEvent.click(await screen.findByTestId("delivery-milestone-m2"));
    await waitFor(() => expect(calls("get_factory_state").length).toBeGreaterThan(before));
    expect(await screen.findByTestId("queue-lane-f3")).toBeInTheDocument();
    // The same milestone again is no change.
    const settled = calls("get_factory_state").length;
    await userEvent.click(screen.getByTestId("delivery-milestone-m2"));
    expect(calls("get_factory_state")).toHaveLength(settled);
  });

  it("FRG-FR-SMQR, FRG-FR-YHJH: To merge filters the inbox to merges, under the selected component", async () => {
    inbox = [...inbox, inboxItem("mg2", "merge", { title: "Refund merge", itemId: "t3", featureIds: ["SV-1"] })];
    renderDashboard();
    const box = await screen.findByTestId("decision-inbox");
    await within(box).findByText("Refund merge");
    expect(await screen.findByText("2 HLD files · 4 features")).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("radio", { name: "desktop" }));
    await userEvent.click(screen.getByTestId("factory-step-to_merge"));
    expect(within(box).getByText("Tokenize")).toBeInTheDocument();
    expect(within(box).queryByText("Refund merge")).toBeNull();
    expect(within(box).queryByText("Which window?")).toBeNull();
    expect(within(box).getByRole("button", { name: "Clear the filter merge" })).toBeInTheDocument();
  });
});

describe("Factory region: refresh", () => {
  it("FRG-FR-OPQM: each event re-invokes its loaders", async () => {
    renderDashboard();
    await screen.findByTestId("queue-lane-f1");
    await waitFor(() => expect((listeners["factory-inbox-changed"] ?? []).length).toBeGreaterThan(0));
    const before = (cmd: string) => calls(cmd).length;
    const inboxCalls = before("list_factory_inbox");
    emitEvent("factory-inbox-changed", { count: 1 });
    await waitFor(() => expect(calls("list_factory_inbox").length).toBeGreaterThan(inboxCalls));

    const stateCalls = before("get_factory_state");
    emitEvent("factory-changed", { revision: "rev-2" });
    await waitFor(() => expect(calls("get_factory_state").length).toBeGreaterThan(stateCalls));

    const indexCalls = before("load_hld_index");
    emitEvent("hld-index-changed", {});
    await waitFor(() => expect(calls("load_hld_index").length).toBeGreaterThan(indexCalls));

    // FRG-FR-OPQM: "factory changed" also reads the inbox and the spend again.
    const inboxAfter = before("list_factory_inbox");
    const spendCalls = before("load_factory_spend");
    emitEvent("factory-changed", { revision: "rev-3" });
    await waitFor(() => expect(calls("list_factory_inbox").length).toBeGreaterThan(inboxAfter));
    await waitFor(() => expect(calls("load_factory_spend").length).toBeGreaterThan(spendCalls));

    // FRG-FR-OPQM: "delivery source changed" reads all six parts again.
    const six = ["get_factory_state", "load_hld_index", "load_hld_gaps", "list_factory_inbox", "load_artifact_contents_by_id", "get_factory_settings"];
    const counts = Object.fromEntries(six.map((cmd) => [cmd, before(cmd)]));
    emitEvent("delivery-source-changed", {});
    for (const cmd of six) await waitFor(() => expect(calls(cmd).length).toBeGreaterThan(counts[cmd]));
  });

  it("DSH-FR-19: a change of the worktree discards an outstanding answer and reads every part again", async () => {
    // Each read before the change waits; each read after it answers at once.
    const late: ((value: FactoryState) => void)[] = [];
    let switched = false;
    handlers.get_factory_state = () =>
      switched ? state : new Promise<FactoryState>((res) => late.push(res));
    renderDashboard();
    await waitFor(() => expect(late.length).toBeGreaterThan(0));
    await waitFor(() => expect((listeners["worktree-context-changed"] ?? []).length).toBeGreaterThan(0));
    const before = calls("get_factory_state").length;
    const indexCalls = calls("load_hld_index").length;
    switched = true;
    emitEvent("worktree-context-changed", {});
    await waitFor(() => expect(calls("get_factory_state").length).toBeGreaterThan(before));
    await waitFor(() => expect(calls("load_hld_index").length).toBeGreaterThan(indexCalls));
    expect(await screen.findByRole("button", { name: "Pause new runs" })).toBeInTheDocument();
    // The answers of the old worktree arrive last, and are not shown.
    await act(async () => late.forEach((res) => res(factoryState({ paused: { reason: "author", at: "x" } }))));
    expect(screen.queryByTestId("factory-paused")).toBeNull();
    expect(screen.getByRole("button", { name: "Pause new runs" })).toBeInTheDocument();
  });

  it("DSH-FR-17, DSH-FR-18: a failed inbox shows its own error while the rest of the region renders", async () => {
    handlers.list_factory_inbox = () => Promise.reject({ code: "no_project_open", message: "No project is open." });
    renderDashboard();
    const box = await screen.findByTestId("decision-inbox");
    expect(await within(box).findByRole("alert")).toHaveTextContent("The decision inbox could not be read.");
    expect(await screen.findByTestId("queue-lane-f1")).toBeInTheDocument();
    expect(screen.getByRole("radiogroup", { name: "Autonomy" })).toBeInTheDocument();
  });

  it("FRG-FR-ZPKP: no log record holds an item name or a title", async () => {
    handlers.set_factory_autonomy = () => Promise.reject({ code: "no_project_open", message: "No project is open." });
    renderDashboard();
    await userEvent.click(await screen.findByRole("radio", { name: "Batch" }));
    await userEvent.click(await screen.findByText("Which window?"));
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    flushLogs();
    const logged = JSON.stringify(calls("append_log_records"));
    for (const text of ["Which window?", "Card capture", "Beta", "Tokenize"]) expect(logged).not.toContain(text);
    // FRG-FR-ZPKP: the refusal is logged with its code under the frontend domain.
    const records = calls("append_log_records").flatMap(
      (c) => (c.records as { domains: string[]; message: string; fields?: Record<string, unknown> }[]) ?? [],
    );
    expect(records).toContainEqual(
      expect.objectContaining({
        domains: ["frontend"],
        message: "factory autonomy refused",
        fields: expect.objectContaining({ code: "no_project_open" }),
      }),
    );
  });
});

describe("Factory Floor on the Dashboard", () => {
  it("FRG-FR-NAOG, FFL-FR-JDKN: the Floor column docks at the trailing side of the whole Dashboard, beside the region and the widgets", async () => {
    renderDashboard();
    const el = await region();
    const dock = screen.getByTestId("floor-dock");
    expect(dock).toHaveClass("dds-split");
    expect(dock.firstElementChild).toHaveClass("dash");
    expect(dock.firstElementChild).toContainElement(el);
    expect(dock.lastElementChild).toBe(screen.getByTestId("factory-floor"));
    await waitFor(() => expect(calls("get_factory_discussion_context")[0]).toMatchObject({ target: { kind: "factory", surface: "floor", subject: null } }));
  });

  it("FRG-FR-ICHO, FFL-FR-GXXV: one toggle at the trailing end of the region header hides and shows the Floor, and the region takes the full width", async () => {
    renderDashboard();
    const el = await region();
    const toggle = within(el).getByTestId("floor-toggle");
    expect(toggle.closest(".fac-head")?.lastElementChild).toContainElement(toggle);
    await userEvent.click(toggle);
    const dock = screen.getByTestId("floor-dock");
    expect(dock).toHaveAttribute("data-discussion", "hidden");
    expect(dock.style.gridTemplateColumns).toBe("1fr");
    expect(screen.getByTestId("factory-floor")).not.toBeVisible();
    expect(discussionColumnState(factoryKindColumn("floor")).hidden).toBe(true);
    await userEvent.click(toggle);
    expect(dock).toHaveAttribute("data-discussion", "shown");
  });

  it("FRG-FR-NAOG, FFL-FR-OOPM: the presets and the accelerator of DDS-FR-PNXR set the split of the Floor, and it is stored per project", async () => {
    await restoreDiscussionColumns("/p");
    renderDashboard();
    await region();
    const before = discussionColumnState(factoryKindColumn("floor")).ratio;
    fireEvent.keyDown(window, { key: "\\", metaKey: true });
    await waitFor(() => expect(discussionColumnState(factoryKindColumn("floor")).ratio).not.toBe(before));
    await waitFor(() => expect(calls("save_layout_preferences").length).toBeGreaterThan(0));
    const saved = calls("save_layout_preferences").slice(-1)[0]?.preferences as LayoutPreferences | undefined;
    expect(saved?.documentDiscussionRatios?.["factory:kind:floor"]).toBeTruthy();
  });

  it("FRG-FR-ICHO, FFL-FR-GXXV: a project whose Floor was hidden restores it hidden; one never hidden shows it", async () => {
    layout = { documentDiscussionHidden: { "factory:kind:floor": true, "doc-1": false } };
    await restoreDiscussionColumns("/p");
    expect(discussionColumnState(factoryKindColumn("floor")).hidden).toBe(true);
    expect(discussionColumnState("document:doc-1").hidden).toBe(false);
    resetDiscussionColumns();
    layout = {};
    await restoreDiscussionColumns("/p2");
    expect(discussionColumnState(factoryKindColumn("floor")).hidden).toBe(false);
  });
});
