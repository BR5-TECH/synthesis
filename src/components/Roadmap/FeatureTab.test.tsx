/**
 * The feature tab (`RMP-roadmap-proposal.md` RMP-FR-AEOG, RMP-FR-OZFI,
 * RMP-FR-DTUN, RMP-FR-YUBK, RMP-FR-NTCR, RMP-FR-YVXU): its label, its
 * resizable columns, its review sheet, and the change requests of a feature
 * in the plan.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { resetLogBufferForTest } from "../../logging";
import { discussionColumnState, factoryKindColumn, resetDiscussionColumns } from "../../state/discussionColumn";
import { featureOutlineWidth, OUTLINE_MAX, OUTLINE_MIN, resetFeatureOutlineForTest } from "../../state/featureOutline";
import { takeTabView, resetTabViewsForTest } from "../../state/factoryTabRequests";
import { configureFactoryShell, factoryTabId, resetFactoryTabsForTest, type FactoryShellRoutes } from "../../state/factoryTabs";
import { resetHldIndexForTest } from "../../state/hldIndex";
import { getDiscussionSession } from "../../state/discussionSession";
import { resetToasts } from "../../state/toasts";
import { coverageResult, factoryState, gaps, hldIndex, item, PLAN_DOC } from "../../test/factoryFixtures";
import type { Discussion, FactoryState, FactoryTabTarget, MapPlanProposal } from "../../types";
import { FactoryTabView } from "../Factory/tabs/FactoryTabView";
import { InPlaceReviewScope, resetMapPlanFallbackForTest } from "../MapPlanProposal";
import { resetFirstBodiesForTest } from "./RowFeatureView";

const BODY = ["The merchant gets an alert.", "", "### S1 Alert", "", "```gherkin", "Scenario: One", "  Given a", "```"].join("\n");

let state: FactoryState;
let proposals: MapPlanProposal[];
let thread: Discussion | null;
let routes: { [K in keyof FactoryShellRoutes]: ReturnType<typeof vi.fn> };

beforeEach(() => {
  resetLogBufferForTest();
  resetFactoryTabsForTest();
  resetTabViewsForTest();
  resetHldIndexForTest();
  resetToasts();
  resetDiscussionColumns();
  resetMapPlanFallbackForTest();
  resetFirstBodiesForTest();
  resetFeatureOutlineForTest();
  state = factoryState({
    items: [
      item("f1", "feature", { hld: ["FA-1"], changeRequest: null, status: "waiting" }),
      item("t1", "task", { hld: ["FA-1"] }),
    ],
    order: ["t1"],
    unpublished: [
      { featureId: "f1", draftId: "d-cov", after: [], itemId: null },
      { featureId: "f2", draftId: "d-other", after: [], itemId: null },
    ],
  });
  proposals = [];
  thread = null;
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "get_factory_state":
        return Promise.resolve(state);
      case "load_feature_stories":
        return Promise.resolve({ text: BODY, source: "issue", path: null });
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: JSON.stringify(PLAN_DOC), checksum: "c" });
      case "get_delivery_source":
        return Promise.resolve({ kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" });
      case "open_draft":
        return Promise.resolve({ id: args.id, name: args.id === "d-cov" ? "Coverage check" : "Tokenize the card", promptPath: null });
      case "load_task_coverage":
        return Promise.resolve([coverageResult(), coverageResult({ featureId: "f2", status: "cut" })]);
      case "load_hld_gaps":
        return Promise.resolve(gaps());
      case "load_hld_index":
        return Promise.resolve(hldIndex());
      case "list_map_plan_proposals":
        return Promise.resolve(structuredClone(proposals));
      case "get_factory_discussion_context":
        return Promise.resolve({ slot: "planning", agent: null, entries: [{ kind: "isolation", label: "no source code", ref: null }] });
      case "open_factory_discussion":
      case "read_discussion":
        return thread ? Promise.resolve(structuredClone(thread)) : Promise.reject(new Error(`unexpected ${cmd}`));
      case "list_discussions":
        return Promise.resolve(thread ? [structuredClone(thread)] : []);
      case "list_project_agents":
      case "list_agent_turns":
        return Promise.resolve([]);
      default:
        return Promise.reject(new Error(`unexpected ${cmd}`));
    }
  });
  routes = { openTab: vi.fn(), relabel: vi.fn(), close: vi.fn(), openFile: vi.fn(), openRun: vi.fn(), openRuns: vi.fn(), showPlanItem: vi.fn() };
  configureFactoryShell(routes as unknown as FactoryShellRoutes);
});
afterEach(cleanup);

const PLAN_TARGET: FactoryTabTarget = { kind: "plan_feature", itemId: "f1" };

function renderTab(target: FactoryTabTarget = PLAN_TARGET) {
  return render(
    <InPlaceReviewScope>
      <FactoryTabView target={target} />
    </InPlaceReviewScope>,
  );
}

describe("feature tab", () => {
  it("RMP-FR-AEOG: the label of a feature tab in the plan is the name of the feature", async () => {
    renderTab();
    await screen.findByTestId("rmp-feature-view");
    await waitFor(() => expect(routes.relabel).toHaveBeenLastCalledWith(PLAN_TARGET, "Card capture"));
  });

  it("RMP-FR-AEOG: the label of a feature tab of a proposal row is the name of its row", async () => {
    proposals = [
      {
        id: "pp1",
        discussionId: "d1",
        commentId: "c1",
        createdAt: "2026-12-20T09:00:00Z",
        source: "file",
        owner: { target: { kind: "factory", surface: "roadmap", subject: null } },
        rows: [
          {
            key: "F-1",
            kind: "create_issue",
            state: "waiting",
            blockedBy: null,
            error: null,
            result: null,
            fields: { title: "Alerts", labels: [], hld: ["FA-3"], body: BODY },
          },
        ],
      } as unknown as MapPlanProposal,
    ];
    const target: FactoryTabTarget = { kind: "feature", discussionId: "d1", rowKey: "pp1:F-1" };
    renderTab(target);
    await screen.findByTestId("rmp-feature-view");
    await waitFor(() => expect(routes.relabel).toHaveBeenLastCalledWith(target, "Alerts"));
  });

  it("RMP-FR-OZFI: the separator of the outline moves with the arrow keys and Home and End, and the width holds for the next feature tab", async () => {
    const view = renderTab();
    const separator = await screen.findByTestId("rmp-outline-splitter");
    expect(separator).toHaveAttribute("role", "separator");
    expect(separator).toHaveAttribute("aria-valuenow", "220");
    fireEvent.keyDown(separator, { key: "ArrowRight" });
    expect(separator).toHaveAttribute("aria-valuenow", "236");
    fireEvent.keyDown(separator, { key: "ArrowLeft" });
    fireEvent.keyDown(separator, { key: "ArrowLeft" });
    expect(separator).toHaveAttribute("aria-valuenow", "204");
    fireEvent.keyDown(separator, { key: "End" });
    expect(separator).toHaveAttribute("aria-valuenow", String(OUTLINE_MAX));
    fireEvent.keyDown(separator, { key: "Home" });
    expect(separator).toHaveAttribute("aria-valuenow", String(OUTLINE_MIN));
    const body = separator.parentElement as HTMLElement;
    expect(body.style.gridTemplateColumns).toContain(`min(${OUTLINE_MIN}px, 40%)`);
    view.unmount();
    renderTab({ kind: "plan_feature", itemId: "f3" });
    expect(await screen.findByTestId("rmp-outline-splitter")).toHaveAttribute("aria-valuenow", String(featureOutlineWidth()));
    expect(featureOutlineWidth()).toBe(OUTLINE_MIN);
  });

  it("RMP-FR-OZFI: a drag of the separator sets the width from the leading edge of the body, inside its bounds", async () => {
    renderTab();
    const separator = await screen.findByTestId("rmp-outline-splitter");
    const body = separator.parentElement as HTMLElement;
    body.getBoundingClientRect = () => ({ left: 100, top: 0, right: 1100, bottom: 600, width: 1000, height: 600, x: 100, y: 0, toJSON: () => ({}) });
    fireEvent.pointerDown(separator);
    act(() => {
      window.dispatchEvent(Object.assign(new Event("pointermove"), { clientX: 400 }));
    });
    expect(separator).toHaveAttribute("aria-valuenow", "300");
    act(() => {
      window.dispatchEvent(Object.assign(new Event("pointermove"), { clientX: 5000 }));
    });
    expect(separator).toHaveAttribute("aria-valuenow", String(OUTLINE_MAX));
    act(() => {
      window.dispatchEvent(new Event("pointerup"));
    });
    act(() => {
      window.dispatchEvent(Object.assign(new Event("pointermove"), { clientX: 400 }));
    });
    expect(separator).toHaveAttribute("aria-valuenow", String(OUTLINE_MAX));
  });

  it("RMP-FR-DTUN: the toggle in the action row hides and shows the discussion column, as the state of the surface kind feature", async () => {
    renderTab();
    const view = await screen.findByTestId("rmp-feature-view");
    const split = view.querySelector(".rmp-fv__split") as HTMLElement;
    expect(split).toHaveAttribute("data-discussion", "shown");
    expect(within(view).getByRole("separator", { name: "Resize the feature text and discussion columns" })).toBeInTheDocument();
    await userEvent.click(screen.getByTestId("rmp-discussion-toggle"));
    expect(split).toHaveAttribute("data-discussion", "hidden");
    expect(split.style.gridTemplateColumns).toBe("1fr");
    expect(view.querySelector(".rmp-fv__discussion")).toHaveAttribute("hidden");
    expect(discussionColumnState(factoryKindColumn("feature")).hidden).toBe(true);
    await userEvent.click(screen.getByTestId("rmp-discussion-toggle"));
    expect(split).toHaveAttribute("data-discussion", "shown");
  });

  it("RMP-FR-DTUN: the separator of the discussion column moves the split of the surface kind feature", async () => {
    renderTab();
    const separator = await screen.findByRole("separator", { name: "Resize the feature text and discussion columns" });
    const before = discussionColumnState(factoryKindColumn("feature")).ratio;
    fireEvent.keyDown(separator, { key: "End" });
    expect(discussionColumnState(factoryKindColumn("feature")).ratio).not.toEqual(before);
  });

  it("RMP-FR-NTCR: the outline lists the tasks of the feature and its change requests with no task, and an entry opens the change request tab on it", async () => {
    renderTab();
    const outline = await screen.findByRole("navigation", { name: "Feature outline" });
    expect(await within(outline).findByText("Change requests · 2")).toBeInTheDocument();
    const task = await within(outline).findByTestId("rmp-cr-t1");
    await waitFor(() => expect(task).toHaveTextContent("Tokenize the card"));
    const draft = within(outline).getByTestId("rmp-cr-draft:d-cov");
    await waitFor(() => expect(draft).toHaveTextContent("Coverage check"));
    expect(draft).toHaveTextContent("no task yet");
    expect(within(outline).queryByTestId("rmp-cr-draft:d-other")).toBeNull();
    await userEvent.click(draft);
    const target: FactoryTabTarget = { kind: "change_request", itemId: "f1" };
    expect(routes.openTab).toHaveBeenCalledWith(target, "Change request");
    expect(takeTabView(factoryTabId(target))).toBe("draft:d-cov");
  });

  it("RMP-FR-NTCR: a task entry opens the change request tab on that task", async () => {
    renderTab();
    const outline = await screen.findByRole("navigation", { name: "Feature outline" });
    await userEvent.click(await within(outline).findByTestId("rmp-cr-t1"));
    expect(takeTabView(factoryTabId({ kind: "change_request", itemId: "f1" }))).toBe("t1");
  });

  it("RMP-FR-JKKN, TCC-FR-FGIJ, TCC-FR-GLYR: the outline shows the coverage of this feature, and its action puts the request in the composer and sends nothing", async () => {
    const base = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) =>
      cmd === "open_factory_discussion" ? Promise.resolve({ id: "fd-cov" }) : base(cmd, args),
    );
    renderTab();
    const outline = await screen.findByRole("navigation", { name: "Feature outline" });
    const card = await within(outline).findByTestId("coverage-card");
    await within(card).findByText("3 gaps");
    await userEvent.click(within(card).getByRole("button", { name: /^Check again with @/ }));
    await waitFor(() => expect(routes.openTab).toHaveBeenCalledWith({ kind: "change_request", itemId: "f1" }, "Change request"));
    expect(getDiscussionSession("fd-cov").body).toBe('Check if the change requests of "Card capture" are enough for its whole ticket.');
    expect(invokeMock.mock.calls.some(([cmd]) => cmd === "add_comment")).toBe(false);
  });

  it("RMP-FR-YVXU: Change requests in the decision bar opens the change request tab of the feature", async () => {
    renderTab();
    const view = await screen.findByTestId("rmp-feature-view");
    await userEvent.click(within(view).getByRole("button", { name: "Change requests" }));
    const target: FactoryTabTarget = { kind: "change_request", itemId: "f1" };
    expect(routes.openTab).toHaveBeenCalledWith(target, "Change request");
    expect(takeTabView(factoryTabId(target))).toBeNull();
  });

  it("RMP-FR-ECNC: a feature with nothing planned offers Plan with the agent, which opens the change request tab with a text in the composer", async () => {
    state.unpublished = [];
    state.items = state.items.filter((i) => i.itemId === "f1");
    state.order = [];
    const base = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) =>
      cmd === "open_factory_discussion" ? Promise.resolve({ id: "fd-f1" }) : base(cmd, args),
    );
    renderTab();
    const view = await screen.findByTestId("rmp-feature-view");
    const plan = await within(view).findByRole("button", { name: /^Plan with @/ });
    expect(within(view).queryByRole("button", { name: "Change requests" })).toBeNull();
    await userEvent.click(plan);
    await waitFor(() => expect(routes.openTab).toHaveBeenCalledWith({ kind: "change_request", itemId: "f1" }, "Change request"));
    expect(invokeMock).toHaveBeenCalledWith("open_factory_discussion", {
      target: { kind: "factory", surface: "change_request", subject: "f1" },
    });
    expect(getDiscussionSession("fd-f1").body).toMatch(/^Plan the change requests of "Card capture"/);
  });

  it("RMP-FR-YUBK: the review sheet of a plan proposal of the discussion shows over the text of the feature tab", async () => {
    renderTab();
    const view = await screen.findByTestId("rmp-feature-view");
    const box = view.querySelector(".rmp-fv__textbox") as HTMLElement;
    expect(within(box).getByTestId("map-plan-announcement")).toBeInTheDocument();
    expect(view.querySelector(".rmp-fv__discussion [data-testid='map-plan-announcement']")).toBeNull();
  });

  it("RMP-FR-OZFI, RMP-FR-DTUN: the feature tab of a proposal row has the outline separator and the discussion toggle too", async () => {
    proposals = [ROW_PROPOSAL];
    renderTab({ kind: "feature", discussionId: "d1", rowKey: "pp1:F-1" });
    const view = await screen.findByTestId("rmp-feature-view");
    expect(within(view).getByTestId("rmp-outline-splitter")).toBeInTheDocument();
    await userEvent.click(screen.getByTestId("rmp-discussion-toggle"));
    expect(view.querySelector(".rmp-fv__discussion")).toHaveAttribute("hidden");
  });

  it("RMP-FR-YUBK, MPV-FR-ZQRE: Review on a plan proposal of the feature discussion opens the sheet over the text, and the discussion column stays usable", async () => {
    thread = {
      id: "fd1",
      target: { kind: "factory", surface: "feature", subject: "f1" },
      fragmentTarget: null,
      comments: [
        { id: "c1", author: { kind: "human", login: "me" }, body: "@planner write a change request", quotes: [], attachments: [], createdAt: AT },
        {
          id: "c2",
          author: { kind: "agent", agentId: "a1", handle: "planner", title: "Planning" },
          body: "One change request.",
          quotes: [],
          attachments: [{ kind: "mapPlanProposal", proposalId: "pp-cr" }],
          createdAt: AT,
        },
      ],
      resolved: false,
      createdAt: AT,
      updatedAt: AT,
    } as unknown as Discussion;
    proposals = [
      {
        id: "pp-cr",
        discussionId: "fd1",
        commentId: "c2",
        createdAt: AT,
        source: "github",
        owner: { target: { kind: "factory", surface: "feature", subject: "f1" } },
        rows: [
          { key: "cr", kind: "new_draft", state: "waiting", blockedBy: null, error: null, result: null, fields: { name: "Coverage check", body: "## Intent\n\nCheck the tasks." } },
        ],
      } as unknown as MapPlanProposal,
    ];
    renderTab();
    const view = await screen.findByTestId("rmp-feature-view");
    const column = view.querySelector(".rmp-fv__discussion") as HTMLElement;
    const review = await within(column).findByRole("button", { name: /^Review:/ });
    const composer = column.querySelector("textarea") as HTMLTextAreaElement;
    const usableBefore = !composer.disabled;
    await userEvent.click(review);
    const box = view.querySelector(".rmp-fv__textbox") as HTMLElement;
    const sheet = await within(box).findByTestId("pp-sheet");
    expect(sheet).toHaveTextContent("Coverage check");
    expect(within(column).queryByTestId("pp-sheet")).toBeNull();
    // No scrim and no lock: the composer is as usable as it was before the sheet.
    expect(!composer.disabled).toBe(usableBefore);
    expect(composer.isConnected).toBe(true);
  });
});

const AT = "2026-12-20T09:00:00Z";

const ROW_PROPOSAL = {
  id: "pp1",
  discussionId: "d1",
  commentId: "c1",
  createdAt: AT,
  source: "file",
  owner: { target: { kind: "factory", surface: "roadmap", subject: null } },
  rows: [
    { key: "F-1", kind: "create_issue", state: "waiting", blockedBy: null, error: null, result: null, fields: { title: "Alerts", labels: [], hld: ["FA-3"], body: BODY } },
  ],
} as unknown as MapPlanProposal;
