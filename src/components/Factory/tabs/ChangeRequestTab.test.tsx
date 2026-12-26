/**
 * The change request tab (`CRA-change-request-approval.md`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const listeners = new Map<string, Set<(event: { payload: unknown }) => void>>();
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    const held = listeners.get(name) ?? new Set();
    listeners.set(name, held.add(handler));
    return () => held.delete(handler);
  }),
}));
const logInfo = vi.fn();
const logWarn = vi.fn();
vi.mock("../../../logging", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../logging")>();
  return {
    ...actual,
    logInfo: (...args: Parameters<typeof actual.logInfo>) => (logInfo(...args), actual.logInfo(...args)),
    logWarn: (...args: Parameters<typeof actual.logWarn>) => (logWarn(...args), actual.logWarn(...args)),
  };
});

import { factoryTabRecord } from "../../../hooks/shell/factoryTabActions";
import { InPlaceReviewScope, resetMapPlanFallbackForTest } from "../../MapPlanProposal";
import { resetLogBufferForTest } from "../../../logging";
import { resetAgentRegistry } from "../../../state/agentRegistry";
import { resetDiscussionColumns } from "../../../state/discussionColumn";
import { getDiscussionSession, setComposerBody } from "../../../state/discussionSession";
import { requestFactoryPost, resetFactoryPostsForTest } from "../../../state/factoryPosts";
import { requestTabView, resetTabViewsForTest } from "../../../state/factoryTabRequests";
import {
  configureFactoryShell,
  factoryTabId,
  resetFactoryTabsForTest,
  type FactoryShellRoutes,
} from "../../../state/factoryTabs";
import { configureOpenSpecChangeRoutes } from "../../../state/openspec/changeRoutes";
import { setModalOpening } from "../../../state/modalOpening";
import { resetToasts, visibleToasts } from "../../../state/toasts";
import { coverageResult, factoryState, item, PLAN_DOC } from "../../../test/factoryFixtures";
import type { FactoryState, FactoryTabTarget, ProjectAgenticStageIntegrations } from "../../../types";
import { FactoryTabView } from "./FactoryTabView";
import { openingKey } from "../floor/FactoryFloorColumn";

const DOC = {
  ...PLAN_DOC,
  items: [
    ...PLAN_DOC.items.map((i) => (i.id === "t2" ? { ...i, footprint: ["src/form.ts"] } : i)),
    { id: "t5", kind: "task" as const, name: "Card scan", parentId: "f1" },
    // CRA-FR-KQLN: the task that the create action makes. It shows once the state holds it.
    { id: "t9", kind: "task" as const, name: "Coverage", parentId: "f1" },
    { id: "t10", kind: "task" as const, name: "Second", parentId: "f1" },
  ],
  edges: [{ id: "e1", from: "t1", to: "t2", type: "blocks" as const }],
};

const TARGET: FactoryTabTarget = { kind: "change_request", itemId: "f1" };

let state: FactoryState;
let integrations: ProjectAgenticStageIntegrations;
let approveError: unknown;
let draftWord: string;
let draftText: (id: string) => Promise<{ body: string; checksum: string }>;
let applyError: unknown;
let linkError: unknown;
let openspecActive: boolean;
let routes: { [K in keyof FactoryShellRoutes]: ReturnType<typeof vi.fn> };
const openChange = vi.fn();

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);

beforeEach(() => {
  listeners.clear();
  draftWord = "Draft";
  draftText = (id) => Promise.resolve({ body: `Text of ${id}`, checksum: "c" });
  resetLogBufferForTest();
  resetFactoryTabsForTest();
  resetFactoryPostsForTest();
  resetTabViewsForTest();
  resetToasts();
  resetDiscussionColumns();
  resetAgentRegistry();
  logInfo.mockClear();
  logWarn.mockClear();
  approveError = null;
  applyError = null;
  linkError = null;
  openspecActive = false;
  state = factoryState({
    items: [
      item("f1", "feature", { hld: ["FA-1"], changeRequest: null }),
      item("t1", "task", { hld: ["FA-1"] }),
      item("t2", "task", { hld: ["FA-1"], approval: "proposed", status: "not_approved" }),
      item("t5", "task", { hld: ["FA-1"], approval: "proposed", status: "not_approved", changeRequest: { kind: "openspec", change: "add-scan" } }),
    ],
    order: ["t1", "t2", "t5"],
    queueProposals: [
      { id: "qp1", change: [{ kind: "add_edge", from: "t2", to: "t5" }], agentId: "a1", commentRef: "c1", planRevision: "rev-1", at: "x" },
    ],
  });
  integrations = {
    work: { vendor: "claude_code", resolution: "inherited", overrideVendor: null },
    review: { vendor: "codex", resolution: "overridden", overrideVendor: "codex" },
    choosable: ["claude_code", "codex"],
    backends: [],
  };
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
      case "get_project_agentic_stage_integrations":
        return Promise.resolve(integrations);
      case "load_project_config":
        return Promise.resolve({ graduationPassBudget: 3 });
      case "preview_queue_change":
        return Promise.resolve({
          order: ["t1", "t2", "t5"],
          // CRA-FR-MNJU: the overlaps of the plan; an empty change adds none.
          overlaps: [{ items: ["t2", "t5"], paths: ["src/form.ts"] }],
          addedOverlaps: [],
          removedOverlaps: [],
          approvalsReset: [],
        });
      case "apply_queue_change":
        return applyError ? Promise.reject(applyError) : Promise.resolve(structuredClone(state));
      case "list_drafts":
        return Promise.resolve({
          folders: [],
          drafts: [
            { id: "d-a", name: "Card form", status: "active", updatedAt: "" },
            { id: "d-b", name: "Old form", status: "archived", updatedAt: "" },
            { id: "d-c", name: "Broken form", status: "active", inconsistent: true, updatedAt: "" },
          ],
        });
      case "load_task_coverage":
        return Promise.resolve([]);
      case "get_openspec_status":
        return Promise.resolve({ active: openspecActive });
      case "link_change_request": {
        if (linkError) return Promise.reject(linkError);
        const at = state.items.findIndex((i) => i.itemId === args.itemId);
        state.items[at] = { ...state.items[at], changeRequest: args.changeRequest as FactoryState["items"][number]["changeRequest"] };
        return Promise.resolve(state.items[at]);
      }
      case "approve_factory_item":
        return approveError ? Promise.reject(approveError) : Promise.resolve(item(String(args.itemId), "task"));
      case "revoke_factory_approval":
      case "set_factory_item_profile":
        return Promise.resolve(item(String(args.itemId), "task"));
      case "open_draft":
        return Promise.resolve({ id: args.id, name: `${draftWord} ${String(args.id)}`, promptPath: "prompt.md", status: "active", createdAt: "", updatedAt: "" });
      case "load_draft_file_contents":
        return draftText(String(args.id));
      case "read_openspec_change":
        return Promise.resolve({
          name: "add-scan",
          location: { kind: "active_worktree" },
          schema: "s",
          isComplete: false,
          completedTasks: 0,
          totalTasks: 0,
          artifacts: [{ id: "proposal", status: "done", files: [{ path: "proposal.md", text: "Why scan", unreadable: false }] }],
          deltas: [],
        });
      case "list_discussions":
      case "list_project_agents":
      case "list_agent_turns":
        return Promise.resolve([]);
      default:
        return Promise.reject(new Error(`unexpected ${cmd}`));
    }
  });
  routes = { openTab: vi.fn(), relabel: vi.fn(), close: vi.fn(), openFile: vi.fn(), openRun: vi.fn(), openRuns: vi.fn(), showPlanItem: vi.fn() };
  configureFactoryShell(routes as unknown as FactoryShellRoutes);
  openChange.mockReset();
  configureOpenSpecChangeRoutes({ open: openChange });
});
afterEach(() => {
  cleanup();
  configureOpenSpecChangeRoutes(null);
  setModalOpening(null);
});

const renderTab = () => render(<FactoryTabView target={TARGET} />);
const row = (id: string) => screen.findByTestId(`cra-row-${id}`);

describe("the list column", () => {
  it("CRA-FR-MNRU, CRA-FR-OHWR, CRA-FR-DICC, CRA-FR-QZWS: one row for each task in queue order, with its badge and the count line; the label is the feature", async () => {
    renderTab();
    const rows = within(await screen.findByRole("listbox", { name: "Change requests of the feature" })).getAllByRole("option");
    expect(rows.map((r) => r.getAttribute("data-testid"))).toEqual(["cra-row-t1", "cra-row-t2", "cra-row-t5"]);
    expect(rows[0]).toHaveTextContent("approved");
    expect(rows[1]).toHaveTextContent("to approve");
    await waitFor(() => expect(rows[2]).toHaveTextContent("add-scan"));
    expect(screen.getByTestId("cra-count")).toHaveTextContent("3 change requests · 1 approved");
    await waitFor(() => expect(routes.relabel).toHaveBeenCalledWith(TARGET, "FA-1 Card capture"));
    expect(factoryTabRecord(TARGET, "x").chip).toBe("CR");
  });

  it("CRA-FR-MNJU, CRA-FR-VPAG: an overlap with no edge marks both rows and draws a dashed line with its legend", async () => {
    renderTab();
    await waitFor(async () => expect(await row("t2")).toHaveTextContent("overlap T3"));
    expect(await row("t5")).toHaveTextContent("overlap T2");
    expect(calls("preview_queue_change")[0]).toEqual({ change: [] });
    const edges = screen.getByTestId("cra-edges");
    expect(within(edges).getAllByRole("button", { name: /^T\d$/ })).toHaveLength(3);
    expect(edges.querySelector(".fac-edges__edge")).not.toBeNull();
    expect(edges.querySelector(".fac-edges__overlap")).not.toBeNull();
    expect(edges).toHaveTextContent("Dashed: no edge, but the same files.");
  });

  it("CRA-FR-WGYA: Accept on a proposed edge applies that one edge with the revision the tab read", async () => {
    renderTab();
    await userEvent.click(await screen.findByRole("button", { name: "Accept the edge T2 to T3" }));
    expect(calls("apply_queue_change")).toEqual([{ change: [{ kind: "add_edge", from: "t2", to: "t5" }], planRevision: "rev-1" }]);
    await waitFor(() => expect(logInfo).toHaveBeenCalledWith(["frontend"], "change request edges applied", expect.objectContaining({ decision: "accept", outcome: "applied" })));
  });

  it("CRA-FR-NZCT: Accept edges accepts every proposed edge in one call", async () => {
    state.queueProposals.push({ id: "qp2", change: [{ kind: "add_edge", from: "t1", to: "t5" }], agentId: "a1", commentRef: "c2", planRevision: "rev-1", at: "x" });
    renderTab();
    await screen.findByRole("button", { name: "Accept the edge T2 to T3" });
    await screen.findByRole("button", { name: "Accept the edge T1 to T3" });
    await userEvent.click(screen.getByRole("button", { name: "Accept edges" }));
    await waitFor(() => expect(calls("apply_queue_change")).toHaveLength(1));
    const [applied] = calls("apply_queue_change");
    expect(applied.planRevision).toBe("rev-1");
    expect(applied.change).toHaveLength(2);
    expect(applied.change).toEqual(
      expect.arrayContaining([
        { kind: "add_edge", from: "t2", to: "t5" },
        { kind: "add_edge", from: "t1", to: "t5" },
      ]),
    );
  });

  it("CRA-FR-TENW, FOR-FR-UTFO: a preview of an older plan revision goes, and Confirm applies on the revision of the new preview", async () => {
    renderTab();
    await row("t1");
    await userEvent.click(screen.getByRole("button", { name: "Add edge…" }));
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Blocking task" }), "t1");
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Blocked task" }), "t5");
    await userEvent.click(screen.getByRole("button", { name: "Preview" }));
    await screen.findByTestId("cra-edge-preview");
    // An edge accepted here reads the state again, and the plan revision is now new.
    state = { ...state, planRevision: "rev-2" };
    await userEvent.click(screen.getByRole("button", { name: "Accept the edge T2 to T3" }));
    await waitFor(() => expect(screen.queryByTestId("cra-edge-preview")).toBeNull());
    expect(screen.getByRole("button", { name: "Confirm" })).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Preview" }));
    await screen.findByTestId("cra-edge-preview");
    await userEvent.click(screen.getByRole("button", { name: "Confirm" }));
    await waitFor(() => expect(calls("apply_queue_change")).toHaveLength(2));
    expect(calls("apply_queue_change")[1]).toEqual({ change: [{ kind: "add_edge", from: "t1", to: "t5" }], planRevision: "rev-2" });
  });

  it("CRA-FR-TENW: Add edge… previews the new order and the overlaps that remain, and Confirm applies it", async () => {
    renderTab();
    await row("t1");
    await userEvent.click(screen.getByRole("button", { name: "Add edge…" }));
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Blocking task" }), "t1");
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Blocked task" }), "t5");
    expect(screen.getByRole("button", { name: "Confirm" })).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Preview" }));
    const preview = await screen.findByTestId("cra-edge-preview");
    expect(preview).toHaveTextContent("New order: T1, T2, T3");
    expect(preview).toHaveTextContent("Overlap remains: T2 and T3 both change src/form.ts.");
    expect(calls("apply_queue_change")).toHaveLength(0);
    await userEvent.click(screen.getByRole("button", { name: "Confirm" }));
    expect(calls("apply_queue_change")[0]).toEqual({ change: [{ kind: "add_edge", from: "t1", to: "t5" }], planRevision: "rev-1" });
  });

  it("CRA-FR-XXEZ: a stale plan reads the state again and says so in words", async () => {
    applyError = { code: "stale_plan", message: "The plan changed." };
    renderTab();
    await userEvent.click(await screen.findByRole("button", { name: "Accept edges" }));
    expect(await screen.findByTestId("cra-edge-notice")).toHaveTextContent("The plan changed since you read it");
    await waitFor(() => expect(calls("get_factory_state").length).toBeGreaterThan(1));
  });
});

describe("the document column", () => {
  it("CRA-FR-BMKK, CRA-FR-KRXA: a draft shows its place, kind, citations, title, and its prompt read-only", async () => {
    renderTab();
    const doc = await screen.findByTestId("cra-document");
    expect(doc).toHaveTextContent(".synthesis/drafts/d-t2");
    expect(doc).toHaveTextContent("draft");
    expect(doc).toHaveTextContent("cites FA-1");
    expect(await within(doc).findByRole("heading", { name: "Draft d-t2" })).toBeInTheDocument();
    expect(await within(doc).findByText("Text of d-t2")).toBeInTheDocument();
    expect(doc.querySelector("textarea, [contenteditable='true']")).toBeNull();
  });

  it("CRA-FR-ZKUH: a draft that changes while it shows is read again, and the old text stays until the new one arrives", async () => {
    state.unpublished = [{ featureId: "f1", draftId: "d-new", after: [], itemId: null }];
    renderTab();
    await userEvent.click(await row("draft:d-new"));
    const doc = await screen.findByTestId("cra-document");
    expect(await within(doc).findByText("Text of d-new")).toBeInTheDocument();
    let answer: (value: { body: string; checksum: string }) => void = () => {};
    draftText = () => new Promise((resolve) => (answer = resolve));
    draftWord = "Renamed";
    act(() => listeners.get("drafts-changed")!.forEach((handler) => handler({ payload: null })));
    await waitFor(() => expect(screen.getByTestId("cra-row-draft:d-new")).toHaveTextContent("Renamed d-new"));
    expect(within(doc).getByText("Text of d-new")).toBeInTheDocument();
    await act(async () => answer({ body: "The merged text", checksum: "d" }));
    expect(await within(doc).findByText("The merged text")).toBeInTheDocument();
    expect(within(doc).getByRole("heading", { name: "Renamed d-new" })).toBeInTheDocument();
  });

  it("CRA-FR-KRXA, CRA-FR-HVEH: an OpenSpec change renders its artifacts, and Edit opens its change workspace", async () => {
    renderTab();
    await userEvent.click(await row("t5"));
    const doc = await screen.findByTestId("cra-document");
    expect(doc).toHaveTextContent("openspec/changes/add-scan");
    expect(doc).toHaveTextContent("OpenSpec change");
    expect(await within(doc).findByText("Why scan")).toBeInTheDocument();
    await userEvent.click(within(doc).getByRole("button", { name: "Edit" }));
    expect(openChange).toHaveBeenCalledWith({ kind: "active_worktree" }, "add-scan", {});
  });

  it("CRA-FR-WIVJ, CRA-FR-KTEJ: the profile block names each profile, the project default, the areas, and the pass budget", async () => {
    renderTab();
    const block = await screen.findByTestId("cra-profile");
    await waitFor(() => expect(within(block).getByTestId("cra-profile-implementation")).toHaveTextContent("Claude Code"));
    expect(within(block).getByTestId("cra-profile-implementation")).toHaveTextContent("project default");
    expect(within(block).getByTestId("cra-profile-review")).toHaveTextContent("Codex");
    expect(block).toHaveTextContent("src/form.ts");
    await waitFor(() => expect(block).toHaveTextContent("pass budget 3"));
    expect(screen.queryByTestId("cra-profile-same")).toBeNull();
  });

  it("CRA-FR-CSWJ: the same vendor and model for both roles shows the warning", async () => {
    integrations = { ...integrations, review: { vendor: "claude_code", resolution: "inherited", overrideVendor: null } };
    renderTab();
    expect(await screen.findByTestId("cra-profile-same")).toHaveTextContent("same vendor and model");
  });

  it("CRA-FR-QIDW: Change… sets the profile of the role; the row shows no marker", async () => {
    renderTab();
    const line = await screen.findByTestId("cra-profile-implementation");
    await userEvent.click(within(line).getByRole("button", { name: "Change…" }));
    await userEvent.selectOptions(within(line).getByRole("combobox", { name: "Implementation profile" }), "codex");
    expect(calls("set_factory_item_profile")).toEqual([{ itemId: "t2", role: "implementation", profile: "codex" }]);
    expect(await row("t2")).toHaveTextContent("to approve");
  });

  it("CRA-FR-TQQS: a row whose scope changed says that the text changed and asks for a new approval", async () => {
    state.items[2] = { ...state.items[2], approval: "scope_changed" };
    renderTab();
    expect(await screen.findByTestId("cra-scope-changed")).toHaveTextContent("Approve it again");
  });

  it("CRA-FR-WOSI: a task with no change request says so, offers Link change request… and Discuss, and no Approve", async () => {
    state.items[2] = { ...state.items[2], changeRequest: null };
    renderTab();
    expect(await row("t2")).toHaveTextContent("no change request");
    await userEvent.click(await row("t2"));
    const empty = await screen.findByTestId("cra-no-change-request");
    expect(empty).toHaveTextContent("No change request yet");
    expect(within(empty).getByRole("button", { name: "Link change request…" })).toBeInTheDocument();
    expect(within(empty).getByRole("button", { name: "Discuss with @planner" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Approve change request" })).toBeNull();
  });
});

describe("the link of a change request", () => {
  const openLink = async () => {
    state.items[2] = { ...state.items[2], changeRequest: null };
    renderTab();
    await userEvent.click(await row("t2"));
    const empty = await screen.findByTestId("cra-no-change-request");
    await userEvent.click(within(empty).getByRole("button", { name: "Link change request…" }));
    return screen.findByTestId("cra-link-dialog");
  };

  it("CRA-FR-HCKK, CRA-FR-GIPY, SNV-FR-56: the dialog offers the active drafts, and a link that lands closes it and shows Approve", async () => {
    const opening = vi.fn();
    setModalOpening(opening);
    const dialog = await openLink();
    expect(opening).toHaveBeenCalled();
    await within(dialog).findByRole("radio", { name: /Card form/ });
    expect(within(dialog).queryByText("Old form")).toBeNull();
    expect(within(dialog).queryByText("Broken form")).toBeNull();
    await waitFor(() => expect(calls("get_openspec_status")).toHaveLength(1));
    expect(within(dialog).queryByLabelText("OpenSpec change name")).toBeNull();
    expect(within(dialog).getByRole("button", { name: "Link" })).toBeDisabled();
    await userEvent.click(within(dialog).getByRole("radio", { name: /Card form/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Link" }));
    expect(calls("link_change_request")).toEqual([{ itemId: "t2", changeRequest: { kind: "draft", draftId: "d-a" } }]);
    await waitFor(() => expect(screen.queryByTestId("cra-link-dialog")).toBeNull());
    expect(await screen.findByRole("button", { name: "Approve change request" })).toBeEnabled();
    expect(visibleToasts().some((t) => t.title === "Change request linked")).toBe(true);
  });

  it("CRA-FR-HCKK: in OpenSpec mode the dialog takes the name of an OpenSpec change", async () => {
    openspecActive = true;
    const dialog = await openLink();
    const field = await within(dialog).findByLabelText("OpenSpec change name");
    await userEvent.type(field, "add-card");
    expect(within(dialog).getByRole("radio", { name: "OpenSpec change" })).toBeChecked();
    await userEvent.click(within(dialog).getByRole("button", { name: "Link" }));
    expect(calls("link_change_request")).toEqual([{ itemId: "t2", changeRequest: { kind: "openspec", change: "add-card" } }]);
  });

  it("CRA-FR-GIPY: a refused link keeps the dialog open and names the refusal in words", async () => {
    openspecActive = true;
    linkError = { code: "unknown_change", message: "No change." };
    const dialog = await openLink();
    await userEvent.type(await within(dialog).findByLabelText("OpenSpec change name"), "add-nothing");
    await userEvent.click(within(dialog).getByRole("button", { name: "Link" }));
    expect(await within(dialog).findByTestId("cra-link-refusal")).toHaveTextContent("No OpenSpec change of this name is in openspec/changes/.");
    expect(screen.getByTestId("cra-link-dialog")).toBeInTheDocument();
    linkError = { code: "unknown_draft", message: "No draft." };
    await userEvent.click(within(dialog).getByRole("radio", { name: /Card form/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Link" }));
    await waitFor(() => expect(within(dialog).getByTestId("cra-link-refusal")).toHaveTextContent("This draft is not in the project."));
    expect(screen.queryByRole("button", { name: "Approve change request" })).toBeNull();
  });
});

describe("the decision bar", () => {
  it("CRA-FR-XQME, CRA-FR-BBIN: Discuss, Reject, and Approve at the trailing end, with the scope line", async () => {
    renderTab();
    const bar = await screen.findByTestId("cra-decision-bar");
    await screen.findByTestId("cra-document");
    const buttons = within(bar).getAllByRole("button").map((b) => b.textContent);
    expect(buttons).toEqual(["Discuss with @planner", "Reject", "Approve change request"]);
    expect(bar).toHaveTextContent("A change of scope resets the approval. A change of order keeps it.");
  });

  it("CRA-FR-FNIK, CRA-FR-TKQW: Approve sends the revision the tab read, logs the item, and selects the next row that waits", async () => {
    renderTab();
    await screen.findByTestId("cra-document");
    await userEvent.click(screen.getByRole("button", { name: "Approve change request" }));
    expect(calls("approve_factory_item")).toEqual([{ itemId: "t2", planRevision: "rev-1" }]);
    await waitFor(() => expect((screen.getByTestId("cra-row-t5") as HTMLElement).getAttribute("aria-selected")).toBe("true"));
    expect(logInfo).toHaveBeenCalledWith(["frontend"], "change request approved", { itemId: "t2", outcome: "approved" });
    expect(visibleToasts().some((t) => t.title === "Change request approved")).toBe(true);
  });

  it.each([
    ["Approve change request", "t2", "approve_factory_item", "approved", "Approved, but not Ready on GitHub", "Change request approved"],
    ["Reject", "t1", "revoke_factory_approval", "proposed", "Revoked, but still Ready on GitHub", "Approval revoked"],
  ])("CRA-FR-GJSP, RMP-FR-MLJB: %s whose status GitHub did not take is made, and Retry makes it again", async (name, id, cmd, approval, title, done) => {
    const usual = invokeMock.getMockImplementation()!;
    const statusError = { code: "github_unreachable", message: "GitHub is unreachable." };
    const answers = [{ ...item(id, "task"), approval, statusError }, { ...item(id, "task"), approval }];
    invokeMock.mockImplementation((called: string, args?: Record<string, unknown>) =>
      called === cmd ? Promise.resolve(answers.shift()) : usual(called, args),
    );
    renderTab();
    await screen.findByTestId("cra-document");
    await userEvent.click(await row(id));
    await userEvent.click(screen.getByRole("button", { name }));
    await waitFor(() => expect(visibleToasts()[0]).toMatchObject({ title, body: "GitHub is unreachable." }));
    const retry = visibleToasts()[0].link!.onActivate;
    // A second press while the first runs sends nothing.
    act(() => (retry(), retry()));
    await waitFor(() => expect(visibleToasts()[0]?.title).toBe(done));
    expect(calls(cmd).map((c) => (c as { itemId: string }).itemId)).toEqual([id, id]);
  });

  it("CRA-FR-BMYQ: a refusal renders inline in words", async () => {
    approveError = { code: "not_approvable", message: "x" };
    renderTab();
    await screen.findByTestId("cra-document");
    await userEvent.click(screen.getByRole("button", { name: "Approve change request" }));
    expect(await screen.findByTestId("cra-refusal")).toHaveTextContent("This item cannot be approved");
  });

  it("CRA-FR-MBBV: Reject revokes an approved change request", async () => {
    renderTab();
    await userEvent.click(await row("t1"));
    await userEvent.click(screen.getByRole("button", { name: "Reject" }));
    expect(calls("revoke_factory_approval")).toEqual([{ itemId: "t1" }]);
  });

  it("CRA-FR-MBBV, CRA-FR-VFUY: Reject of one not approved writes nothing and quotes its title in the composer", async () => {
    renderTab();
    await screen.findByRole("heading", { name: "Draft d-t2" });
    await userEvent.click(screen.getByRole("button", { name: "Reject" }));
    expect(calls("revoke_factory_approval")).toHaveLength(0);
    expect(calls("approve_factory_item")).toHaveLength(0);
    const key = openingKey({ kind: "factory", surface: "change_request", subject: "f1" });
    await waitFor(() => expect(getDiscussionSession(key).body).toContain("> Draft d-t2"));
  });
});

/** Answers the discussion of the feature, so that the column can post to it. */
function answerDiscussion() {
  const base = invokeMock.getMockImplementation()!;
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) =>
    cmd === "open_factory_discussion"
      ? Promise.resolve({ id: "fd-f1", target: args.target, fragmentTarget: null, comments: [], resolved: false, createdAt: "", updatedAt: "" })
      : base(cmd, args),
  );
}
const DISCUSSION = { kind: "factory", surface: "change_request", subject: "f1" } as const;

describe("the discussion and the keys", () => {
  it("CRA-FR-SHLH: the docked discussion is of the surface change_request, and the selected row is the subject of the next message", async () => {
    answerDiscussion();
    renderTab();
    await waitFor(() => expect(calls("open_factory_discussion")[0]).toEqual({ target: DISCUSSION }));
    await userEvent.click(await row("t5"));
    const chip = within(screen.getByTestId("cra-discussion")).getByTestId("composer-subject");
    await waitFor(() => expect(chip).toHaveTextContent(/T\d/));
    act(() => requestFactoryPost(DISCUSSION, "Why this one?"));
    await waitFor(() => expect(calls("add_comment")).toHaveLength(1));
    expect(calls("add_comment")[0]).toMatchObject({ body: "Why this one?", selection: { itemId: "t5", featureId: "FA-1" } });
  });

  it("CRA-FR-WMAS: J and K move the selection, and A approves, outside a text field", async () => {
    renderTab();
    const list = await screen.findByRole("listbox", { name: "Change requests of the feature" });
    await waitFor(() => expect(screen.getByTestId("cra-row-t2").getAttribute("aria-selected")).toBe("true"));
    fireEvent.keyDown(list, { key: "j" });
    expect(screen.getByTestId("cra-row-t5").getAttribute("aria-selected")).toBe("true");
    fireEvent.keyDown(list, { key: "k" });
    expect(screen.getByTestId("cra-row-t2").getAttribute("aria-selected")).toBe("true");
    fireEvent.keyDown(list, { key: "a" });
    await waitFor(() => expect(calls("approve_factory_item")).toEqual([{ itemId: "t2", planRevision: "rev-1" }]));
  });

  it("CRA-FR-TSGD: an open that names a change request selects it, also in a tab that is open", async () => {
    requestTabView(factoryTabId(TARGET), "t5");
    renderTab();
    await waitFor(() => expect(screen.getByTestId("cra-row-t5").getAttribute("aria-selected")).toBe("true"));
    requestTabView(factoryTabId(TARGET), "t1");
    await waitFor(() => expect(screen.getByTestId("cra-row-t1").getAttribute("aria-selected")).toBe("true"));
  });
});

describe("change requests with no task", () => {
  let createAnswers: ((args: Record<string, unknown>) => unknown)[];
  const TASK_OF: Record<string, string> = { "d-new": "t9", "d-two": "t10" };
  /** FOR-FR-EWIO: the draft becomes the change request of a new task of the feature, once. */
  const createTask = (draftId: string) => {
    const itemId = TASK_OF[draftId];
    if (state.items.some((i) => i.itemId === itemId)) return itemId;
    state.items.push(
      item(itemId, "task", { hld: ["FA-1"], approval: "proposed", status: "not_approved", changeRequest: { kind: "draft", draftId } }),
    );
    state.order.push(itemId);
    return itemId;
  };
  const complete = () => {
    const tasks = ["d-new", "d-two"].map((draftId) => ({ draftId, itemId: createTask(draftId) }));
    state.unpublished = [];
    return { tasks, complete: true, error: null, statusError: null };
  };
  beforeEach(() => {
    resetMapPlanFallbackForTest();
    createAnswers = [];
    state.unpublished = [
      { featureId: "f1", draftId: "d-new", after: [], itemId: null },
      { featureId: "f1", draftId: "d-two", after: ["d-new", "t2", "d-gone"], itemId: null },
      { featureId: "f2", draftId: "d-x", after: [], itemId: null },
    ];
    const base = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
      if (cmd !== "create_feature_tasks") return base(cmd, args);
      const answer = createAnswers.shift();
      return Promise.resolve().then(() => (answer ?? complete)(args));
    });
  });
  const openDialog = async () => {
    renderTab();
    await row("draft:d-two");
    await waitFor(() => expect(screen.getByTestId("cra-row-draft:d-two")).toHaveTextContent("Draft d-two"));
    await userEvent.click(screen.getByTestId("cra-create"));
    return screen.findByRole("dialog");
  };

  it("CRA-FR-RCBB, CRA-FR-DICC, CRA-FR-RFPI: the list shows each change request with no task after the tasks, with its order, the count line, and the create button", async () => {
    renderTab();
    const first = await row("draft:d-new");
    expect(within(first).getByText("no task yet")).toHaveClass("badge--warn");
    await waitFor(() => expect(first).toHaveTextContent("Draft d-new"));
    // An order names what the author can read. An id that names nothing is left out.
    await waitFor(() => expect(screen.getByTestId("cra-row-draft:d-two")).toHaveTextContent("after Draft d-new, Draft d-t2"));
    expect(screen.queryByTestId("cra-row-draft:d-x")).toBeNull();
    const rows = screen.getAllByRole("option").map((o) => o.getAttribute("data-testid"));
    expect(rows.slice(-2)).toEqual(["cra-row-draft:d-new", "cra-row-draft:d-two"]);
    expect(screen.getByTestId("cra-count")).toHaveTextContent("3 change requests · 1 approved · 2 with no task yet");
    expect(screen.getByTestId("cra-create")).toHaveTextContent("Create 2 tasks…");
  });

  it("CRA-FR-DBOX, CRA-FR-SHLH: a selected change request with no task shows its draft with Edit, no Reject or Approve, and is the subject of the next message", async () => {
    answerDiscussion();
    renderTab();
    await userEvent.click(await row("draft:d-new"));
    const doc = await screen.findByTestId("cra-document");
    expect(await within(doc).findByText("Text of d-new")).toBeInTheDocument();
    expect(within(doc).getByRole("button", { name: "Edit" })).toBeInTheDocument();
    const bar = screen.getByTestId("cra-decision-bar");
    expect(within(bar).getByRole("button", { name: /^Discuss with @/ })).toBeInTheDocument();
    expect(within(bar).queryByRole("button", { name: "Reject" })).toBeNull();
    expect(within(bar).queryByRole("button", { name: "Approve change request" })).toBeNull();
    expect(screen.queryByTestId("cra-profile")).toBeNull();
    act(() => requestFactoryPost(DISCUSSION, "Is this enough?"));
    await waitFor(() => expect(calls("add_comment")).toHaveLength(1));
    expect(calls("add_comment")[0].selection).toMatchObject({ draftId: "d-new" });
  });

  it("CRA-FR-UZPE, CRA-FR-KQLN, CRA-FR-TKQW: the dialog starts with the stored order, sends what the author confirms, and the first new task is selected", async () => {
    const dialog = await openDialog();
    const second = within(within(dialog).getByTestId("cra-create-d-two"));
    expect(second.getByRole("checkbox", { name: "Draft d-new" })).toBeChecked();
    expect(second.getByRole("checkbox", { name: "Draft d-t2" })).toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: "Approve the tasks" })).toBeChecked();
    await userEvent.click(second.getByRole("checkbox", { name: "Draft d-t2" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Create 2 tasks" }));
    expect(calls("create_feature_tasks")).toEqual([
      {
        featureId: "f1",
        planRevision: "rev-1",
        order: [{ draftId: "d-new", after: [] }, { draftId: "d-two", after: ["d-new"] }],
        approve: true,
      },
    ]);
    await waitFor(() => expect(screen.getByTestId("cra-row-t9")).toHaveAttribute("aria-selected", "true"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(visibleToasts()[0]).toMatchObject({ level: "Info", title: "2 tasks created" });
    expect(logInfo).toHaveBeenCalledWith(["frontend"], "feature tasks created", { featureId: "f1", count: 2, approve: true, outcome: "created" });
  });

  it.each([
    { name: "nothing true", feature: {}, paused: false, approves: false, starts: false },
    { name: "a feature with no approval", feature: { approval: "proposed" as const }, paused: false, approves: true, starts: false },
    { name: "run to next gate", feature: { level: "next_gate" as const }, paused: false, approves: false, starts: true },
    { name: "run to next gate with a pause", feature: { level: "next_gate" as const }, paused: true, approves: false, starts: false },
  ])("CRA-FR-PPQR: the dialog states each effect that is true, for $name", async ({ feature, paused, approves, starts }) => {
    state.items[0] = { ...state.items[0], ...feature };
    state.paused = paused ? { reason: "author", at: "x" } : null;
    const dialog = await openDialog();
    const lines = () => [/^The feature is not approved\. This approves it too\.$/, /^The tasks that wait for nothing start at once\.$/].map((t) => within(dialog).queryByText(t) !== null);
    expect(lines()).toEqual([approves, starts]);
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Approve the tasks" }));
    expect(lines()).toEqual([false, false]);
  });

  it("CRA-FR-UZPE, FOR-FR-HJIP: a merged task is no choice, and an order on the work of another feature stays", async () => {
    state.items[1] = { ...state.items[1], status: "merged" };
    state.unpublished[0] = { ...state.unpublished[0], after: ["t3", "d-x"] };
    const dialog = await openDialog();
    const first = within(within(dialog).getByTestId("cra-create-d-new"));
    expect(first.queryByRole("checkbox", { name: "Draft d-t1" })).toBeNull();
    expect(first.getByRole("checkbox", { name: "Refund API" })).toBeChecked();
    expect(first.getByRole("checkbox", { name: "Draft d-x" })).toBeChecked();
    await userEvent.click(within(dialog).getByRole("button", { name: "Create 2 tasks" }));
    await waitFor(() => expect(calls("create_feature_tasks")).toHaveLength(1));
    expect((calls("create_feature_tasks")[0].order as { after: string[] }[])[0].after).toEqual(["t3", "d-x"]);
  });

  it("CRA-FR-DKZS: the dialog does not close while the call runs, so its answer always shows", async () => {
    let answer: (value: unknown) => void = () => {};
    createAnswers = [() => new Promise((resolve) => (answer = resolve))];
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Create 2 tasks" }));
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Cancel" })).toBeDisabled());
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    await act(async () => answer(complete()));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("CRA-FR-DKZS, CRA-FR-RFPI: an answer that is not complete keeps the dialog, marks what exists, and Continue calls again with the plan as it is now", async () => {
    createAnswers = [
      () => {
        createTask("d-new");
        state.unpublished[0] = { ...state.unpublished[0], itemId: "t9" };
        state.planRevision = "rev-2";
        return {
          tasks: [{ draftId: "d-new", itemId: "t9" }, { draftId: "d-two", itemId: null }],
          complete: false,
          error: { code: "github_unreachable", message: "GitHub did not answer.", draftId: "d-two" },
          statusError: null,
        };
      },
    ];
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Create 2 tasks" }));
    expect(await within(dialog).findByTestId("cra-create-refusal")).toHaveTextContent("GitHub did not answer.");
    expect(within(within(dialog).getByTestId("cra-create-d-new")).getByText("created")).toBeInTheDocument();
    expect(within(within(dialog).getByTestId("cra-create-d-two")).queryByText("created")).toBeNull();
    await waitFor(() => expect(screen.getByTestId("cra-create")).toHaveTextContent("Finish creating tasks…"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Continue" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(calls("create_feature_tasks").map((c) => c.planRevision)).toEqual(["rev-1", "rev-2"]);
  });

  it("CRA-FR-IVNM: a refusal stays in the dialog, in words, and nothing is lost", async () => {
    createAnswers = [
      () => Promise.reject({ code: "order_cycle", message: "x" }),
      () => Promise.reject({ code: "stale_plan", message: "x" }),
    ];
    const dialog = await openDialog();
    const create = within(dialog).getByRole("button", { name: "Create 2 tasks" });
    await userEvent.click(create);
    expect(await within(dialog).findByTestId("cra-create-refusal")).toHaveTextContent("These change requests wait for each other.");
    await userEvent.click(create);
    await waitFor(() => expect(within(dialog).getByTestId("cra-create-refusal")).toHaveTextContent(/^The plan changed since you read it/));
    await waitFor(() => expect(create).toHaveFocus());
    expect(logWarn).toHaveBeenCalledWith(["frontend"], "feature tasks refused", { featureId: "f1", count: 2, approve: true, outcome: "order_cycle" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.getByTestId("cra-create")).toHaveFocus();
  });

  it("CRA-FR-GJSP: tasks that GitHub did not mark as Ready show the status toast, and Retry approves them again", async () => {
    createAnswers = [() => ({ ...complete(), statusError: { code: "github_unreachable", message: "No answer." } })];
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Create 2 tasks" }));
    await waitFor(() => expect(visibleToasts()[0]).toMatchObject({ level: "Error", title: "Approved, but not Ready on GitHub" }));
    act(() => visibleToasts()[0].link!.onActivate());
    await waitFor(() => expect(calls("approve_factory_item").map((c) => c.itemId)).toEqual(["f1", "t9", "t10"]));
  });

  it("CRA-FR-GXCS, TCC-FR-FGIJ, TCC-FR-GLYR, TCC-FR-CAHA, TCC-FR-XISE, TCC-FR-PCCX: the coverage card asks for the check, takes its own keys, and follows the event", async () => {
    let results = [] as ReturnType<typeof coverageResult>[];
    const base = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
      if (cmd === "load_task_coverage") return Promise.resolve(results);
      if (cmd !== "open_factory_discussion") return base(cmd, args);
      return Promise.resolve({ id: "fd-f1", target: args.target, fragmentTarget: null, comments: [], resolved: false, createdAt: "", updatedAt: "" });
    });
    renderTab();
    const card = await screen.findByTestId("coverage-card");
    expect(card).toHaveTextContent("Not checked");
    expect(screen.getByRole("listbox").compareDocumentPosition(card) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    const check = within(card).getByRole("button", { name: /^Check with @/ });
    check.focus();
    await userEvent.keyboard("a");
    expect(calls("approve_factory_item")).toEqual([]);
    await userEvent.click(check);
    await waitFor(() => expect(getDiscussionSession("fd-f1").body).toBe('Check if the change requests of "Card capture" are enough for its whole ticket.'));
    expect(logInfo).toHaveBeenCalledWith(["frontend"], "task coverage check asked", { featureId: "f1", again: false });
    results = [coverageResult()];
    act(() => listeners.get("factory-changed")!.forEach((handler) => handler({ payload: null })));
    expect(await within(card).findByText("3 gaps")).toBeInTheDocument();
  });

  it("CRA-FR-JPVI: a feature with nothing planned offers the planning agent, with a text in an empty composer and nothing sent", async () => {
    state.unpublished = [];
    state.items = [state.items[0]];
    state.order = [];
    const id = "fd-f1";
    answerDiscussion();
    renderTab();
    await userEvent.click(await screen.findByTestId("cra-discussion-toggle"));
    expect(document.querySelector(".rmp-tab__split")).toHaveAttribute("data-discussion", "hidden");
    const empty = await screen.findByTestId("cra-nothing-planned");
    expect(empty).toHaveTextContent("This feature has no change request yet.");
    expect(screen.queryByTestId("cra-create")).toBeNull();
    // TCC-FR-FGIJ: nothing to compare.
    await waitFor(() => expect(calls("load_task_coverage").length).toBeGreaterThan(0));
    expect(screen.queryByTestId("coverage-card")).toBeNull();
    const plan = within(empty).getByRole("button", { name: /^Plan with @/ });
    await userEvent.click(plan);
    await waitFor(() => expect(getDiscussionSession(id).body).toMatch(/^Plan the change requests of "Card capture"/));
    expect(document.querySelector(".rmp-tab__split")).toHaveAttribute("data-discussion", "shown");
    act(() => setComposerBody(id, "My own words"));
    await userEvent.click(plan);
    await waitFor(() => expect(calls("open_factory_discussion").length).toBeGreaterThan(2));
    expect(getDiscussionSession(id).body).toBe("My own words");
    expect(invokeMock.mock.calls.some(([cmd]) => cmd === "add_comment")).toBe(false);
  });

  it("CRA-FR-TSGD: an open that names a task keeps it selected while the plan is still read after the state", async () => {
    const base = invokeMock.getMockImplementation()!;
    let release: () => void = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) =>
      cmd === "load_artifact_contents_by_id" ? held.then(() => base(cmd, args)) : base(cmd, args),
    );
    requestTabView(factoryTabId(TARGET), "t1");
    renderTab();
    const draftRow = await row("draft:d-new");
    expect(draftRow).toHaveAttribute("aria-selected", "false");
    release();
    await waitFor(() => expect(screen.getByTestId("cra-row-t1")).toHaveAttribute("aria-selected", "true"));
    expect(draftRow).toHaveAttribute("aria-selected", "false");
  });

  it("CRA-FR-TSGD: an open that names a change request with no task selects it", async () => {
    requestTabView(factoryTabId(TARGET), "draft:d-new");
    renderTab();
    const draftRow = await row("draft:d-new");
    await waitFor(() => expect(draftRow).toHaveAttribute("aria-selected", "true"));
  });

  it("CRA-FR-WMAS: J and K move the selection between the task rows and the rows with no task", async () => {
    renderTab();
    await userEvent.click(await row("t5"));
    fireEvent.keyDown(screen.getByRole("listbox"), { key: "j" });
    expect(await row("draft:d-new")).toHaveAttribute("aria-selected", "true");
    fireEvent.keyDown(screen.getByRole("listbox"), { key: "k" });
    expect(await row("t5")).toHaveAttribute("aria-selected", "true");
  });

  it("CRA-FR-ZDRY: the review sheet of a plan proposal of the discussion shows over the document column", async () => {
    render(
      <InPlaceReviewScope>
        <FactoryTabView target={TARGET} />
      </InPlaceReviewScope>,
    );
    await row("t1");
    const column = document.querySelector(".fac-cr__column") as HTMLElement;
    expect(within(column).getByTestId("map-plan-announcement")).toBeInTheDocument();
  });
});
