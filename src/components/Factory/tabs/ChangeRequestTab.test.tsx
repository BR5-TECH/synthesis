/**
 * The change request tab (`CRA-change-request-approval.md`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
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
import { getDiscussionSession } from "../../../state/discussionSession";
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
import { factoryState, item, PLAN_DOC } from "../../../test/factoryFixtures";
import type { FactoryState, FactoryTabTarget, ProjectAgenticStageIntegrations } from "../../../types";
import { FactoryTabView } from "./FactoryTabView";
import { openingKey } from "../floor/FactoryFloorColumn";

const DOC = {
  ...PLAN_DOC,
  items: [
    ...PLAN_DOC.items.map((i) => (i.id === "t2" ? { ...i, footprint: ["src/form.ts"] } : i)),
    { id: "t5", kind: "task" as const, name: "Card scan", parentId: "f1" },
    // CRA-FR-KQLN: the task that a publication creates. It shows once the state holds it.
    { id: "t9", kind: "task" as const, name: "Coverage", parentId: "f1" },
  ],
  edges: [{ id: "e1", from: "t1", to: "t2", type: "blocks" as const }],
};

const TARGET: FactoryTabTarget = { kind: "change_request", itemId: "f1" };

let state: FactoryState;
let integrations: ProjectAgenticStageIntegrations;
let approveError: unknown;
let applyError: unknown;
let linkError: unknown;
let openspecActive: boolean;
let routes: { [K in keyof FactoryShellRoutes]: ReturnType<typeof vi.fn> };
const openChange = vi.fn();

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);

beforeEach(() => {
  resetLogBufferForTest();
  resetFactoryTabsForTest();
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
        return Promise.resolve({ id: args.id, name: `Draft ${String(args.id)}`, promptPath: "prompt.md", status: "active", createdAt: "", updatedAt: "" });
      case "load_draft_file_contents":
        return Promise.resolve({ body: `Text of ${String(args.id)}`, checksum: "c" });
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
      case "get_factory_discussion_context":
        return Promise.resolve({ slot: "planning", agent: null, entries: [{ kind: "item", label: "T2 selected", ref: null }, { kind: "isolation", label: "no source code", ref: null }] });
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

describe("the discussion and the keys", () => {
  it("CRA-FR-SHLH: the docked discussion is of the surface change_request, and its Sees line follows the selected row", async () => {
    renderTab();
    await screen.findByTestId("cra-discussion");
    await waitFor(() =>
      expect(calls("get_factory_discussion_context")).toContainEqual({
        target: { kind: "factory", surface: "change_request", subject: "f1" },
        selection: { itemId: "t2", featureId: "FA-1" },
      }),
    );
    await userEvent.click(await row("t5"));
    await waitFor(() =>
      expect(calls("get_factory_discussion_context")).toContainEqual({
        target: { kind: "factory", surface: "change_request", subject: "f1" },
        selection: { itemId: "t5", featureId: "FA-1" },
      }),
    );
    expect(screen.getByTestId("cra-discussion-sees")).toHaveTextContent("no source code");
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

describe("unpublished change requests", () => {
  let publishError: unknown;
  beforeEach(() => {
    resetMapPlanFallbackForTest();
    publishError = null;
    state.unpublished = [
      { featureId: "f1", draftId: "d-new" },
      { featureId: "f2", draftId: "d-x" },
    ];
    const base = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
      if (cmd !== "publish_change_request") return base(cmd, args);
      if (publishError) return Promise.reject(publishError);
      // FOR-FR-EWIO: the draft becomes the change request of a new task of the feature.
      const task = item("t9", "task", { hld: ["FA-1"], approval: "proposed", status: "not_approved", changeRequest: { kind: "draft", draftId: String(args.draftId) } });
      state.unpublished = state.unpublished.filter((u) => u.draftId !== args.draftId);
      state.items.push(task);
      state.order.push("t9");
      return Promise.resolve(task);
    });
  });

  it("CRA-FR-RCBB, CRA-FR-DICC: the list shows each unpublished change request of the feature after the tasks, and the count line names them", async () => {
    renderTab();
    const draftRow = await row("draft:d-new");
    expect(within(draftRow).getByText("not published")).toHaveClass("badge--warn");
    await waitFor(() => expect(draftRow).toHaveTextContent("Draft d-new"));
    expect(screen.queryByTestId("cra-row-draft:d-x")).toBeNull();
    const rows = screen.getAllByRole("option").map((o) => o.getAttribute("data-testid"));
    expect(rows.indexOf("cra-row-draft:d-new")).toBe(rows.length - 1);
    expect(screen.getByTestId("cra-count")).toHaveTextContent("3 change requests · 1 approved · 1 not published");
  });

  it("CRA-FR-DBOX: a selected unpublished change request shows its draft with Edit, and its bar offers Publish as task and no Reject or Approve", async () => {
    renderTab();
    await userEvent.click(await row("draft:d-new"));
    const doc = await screen.findByTestId("cra-document");
    expect(await within(doc).findByText("Text of d-new")).toBeInTheDocument();
    expect(within(doc).getByRole("button", { name: "Edit" })).toBeInTheDocument();
    const bar = screen.getByTestId("cra-decision-bar");
    expect(within(bar).getByRole("button", { name: "Publish as task" })).toBeInTheDocument();
    expect(within(bar).getByRole("button", { name: /^Discuss with @/ })).toBeInTheDocument();
    expect(within(bar).queryByRole("button", { name: "Reject" })).toBeNull();
    expect(within(bar).queryByRole("button", { name: "Approve change request" })).toBeNull();
    expect(screen.queryByTestId("cra-profile")).toBeNull();
  });

  it("CRA-FR-KQLN, CRA-FR-TKQW: Publish as task publishes the draft, and the new task row is selected and waits for approval", async () => {
    renderTab();
    await userEvent.click(await row("draft:d-new"));
    await userEvent.click(screen.getByTestId("cra-publish"));
    expect(calls("publish_change_request")).toEqual([{ featureId: "f1", draftId: "d-new" }]);
    const task = await row("t9");
    await waitFor(() => expect(task).toHaveAttribute("aria-selected", "true"));
    expect(within(task).getByText("to approve")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByTestId("cra-row-draft:d-new")).toBeNull());
    expect(logInfo).toHaveBeenCalledWith(["frontend"], "change request published", { itemId: "t9", outcome: "published" });
  });

  it("CRA-FR-KQLN: the new task stays selected while the state read after the publication is still on its way", async () => {
    renderTab();
    await userEvent.click(await row("draft:d-new"));
    const base = invokeMock.getMockImplementation()!;
    let release: () => void = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
      if (cmd !== "get_factory_state") return base(cmd, args);
      // The state as it was before the publication, until the test releases the new one.
      const before = structuredClone(state);
      return held.then(() => structuredClone(state)).then((after) => (after.items.length > before.items.length ? after : before));
    });
    await userEvent.click(screen.getByTestId("cra-publish"));
    await waitFor(() => expect(calls("publish_change_request")).toHaveLength(1));
    await waitFor(() => expect(logInfo).toHaveBeenCalledWith(["frontend"], "change request published", { itemId: "t9", outcome: "published" }));
    expect(screen.getByTestId("cra-row-t2")).toHaveAttribute("aria-selected", "false");
    expect(screen.getByTestId("cra-row-t1")).toHaveAttribute("aria-selected", "false");
    release();
    await waitFor(() => expect(screen.getByTestId("cra-row-t9")).toHaveAttribute("aria-selected", "true"));
  });

  it("CRA-FR-KQLN: an unknown_draft refusal stays in the bar after the refused row leaves the list", async () => {
    renderTab();
    await userEvent.click(await row("draft:d-new"));
    publishError = { code: "unknown_draft", message: "x" };
    state.unpublished = state.unpublished.filter((u) => u.draftId !== "d-new");
    await userEvent.click(screen.getByTestId("cra-publish"));
    await waitFor(() => expect(screen.queryByTestId("cra-row-draft:d-new")).toBeNull());
    expect(screen.getByTestId("cra-refusal")).toHaveTextContent("This draft is no longer a change request of this feature.");
    await userEvent.click(await row("t1"));
    expect(screen.queryByTestId("cra-refusal")).toBeNull();
  });

  it("CRA-FR-KQLN: a refused publication says why in the decision bar, and the row stays", async () => {
    renderTab();
    await userEvent.click(await row("draft:d-new"));
    for (const [code, words] of [
      ["publish_unsupported", "This plan is not on GitHub."],
      ["unknown_draft", "This draft is no longer a change request of this feature."],
    ]) {
      publishError = { code, message: code };
      await userEvent.click(screen.getByTestId("cra-publish"));
      expect(await screen.findByTestId("cra-refusal")).toHaveTextContent(words);
    }
    expect(screen.getByTestId("cra-row-draft:d-new")).toHaveAttribute("aria-selected", "true");
    const records = logWarn.mock.calls.filter((c) => c[1] === "change request publication refused");
    expect(records.map((c) => c[2])).toEqual([
      { featureId: "f1", outcome: "publish_unsupported" },
      { featureId: "f1", outcome: "unknown_draft" },
    ]);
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

  it("CRA-FR-TSGD: an open that names an unpublished change request selects it", async () => {
    requestTabView(factoryTabId(TARGET), "draft:d-new");
    renderTab();
    const draftRow = await row("draft:d-new");
    await waitFor(() => expect(draftRow).toHaveAttribute("aria-selected", "true"));
  });

  it("CRA-FR-WMAS: J and K move the selection between the task rows and the unpublished rows", async () => {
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
