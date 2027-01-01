/**
 * The roadmap proposal tab (`RMP-roadmap-proposal.md`) and the Factory tab
 * surfaces (`TAB-tabs.md` TAB-FR-RHHY).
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

import { resetLogBufferForTest } from "../../logging";
import { resetDiscussionColumns } from "../../state/discussionColumn";
import { requestFactoryPost, resetFactoryPostsForTest } from "../../state/factoryPosts";
import { configureFactoryShell, resetFactoryTabsForTest, type FactoryShellRoutes } from "../../state/factoryTabs";
import { resetHldIndexForTest } from "../../state/hldIndex";
import { resetToasts, visibleToasts } from "../../state/toasts";
import { factoryState, gaps, hldIndex, PLAN_DOC } from "../../test/factoryFixtures";
import type { FactoryDiscussionTarget, FactoryState, FactoryTabTarget, HldGaps, HldIndex, MapPlanProposal, MapPlanRow } from "../../types";
import { FactoryTabView } from "../Factory/tabs/FactoryTabView";
import { InPlaceReviewScope, MapPlanEntry, resetMapPlanFallbackForTest } from "../MapPlanProposal";
import { resetFirstBodiesForTest } from "./RowFeatureView";

const BODY = [
  "The merchant gets an alert.",
  "",
  "Value: no dispute is lost",
  "After: f2",
  "",
  "### S1 Alert",
  "",
  "```gherkin",
  "Scenario: One",
  "  Given a",
  "Scenario: Two",
  "  Given b",
  "```",
  "",
  "## Open questions",
  "",
  "- Which channel?",
].join("\n");

const issue = (key: string, fields: Record<string, unknown>, over: Partial<MapPlanRow> = {}): MapPlanRow =>
  ({
    key,
    kind: "create_issue",
    state: "waiting",
    blockedBy: null,
    error: null,
    result: null,
    fields: { title: key, labels: [], milestone: { number: "m2", title: "GA" }, ...fields },
    ...over,
  }) as MapPlanRow;

let proposals: MapPlanProposal[];
let state: FactoryState;
let approveFails: boolean;
let hldGaps: HldGaps;
let hld: HldIndex;
let routes: { [K in keyof FactoryShellRoutes]: ReturnType<typeof vi.fn> };

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);

function emit(name: string, payload: unknown = {}) {
  (listeners[name] ?? []).forEach((h) => h({ payload }));
}

beforeEach(() => {
  resetLogBufferForTest();
  resetFactoryTabsForTest();
  resetFactoryPostsForTest();
  resetHldIndexForTest();
  resetToasts();
  resetDiscussionColumns();
  resetMapPlanFallbackForTest();
  resetFirstBodiesForTest();
  for (const k in listeners) delete listeners[k];
  approveFails = false;
  hldGaps = gaps();
  hld = hldIndex();
  state = factoryState({ roles: { planning: null, floor: null, reconcile: null, architecture: null } });
  proposals = [
    {
      id: "pp1",
      discussionId: "d1",
      commentId: "c1",
      createdAt: "2026-12-20T09:00:00Z",
      source: "file",
      owner: { target: { kind: "factory", surface: "roadmap", subject: null } },
      rows: [
        issue("F-1", { title: "Alerts", hld: ["FA-3"], body: BODY }),
        issue("F-2", { title: "Report", hld: ["FA-2"], body: "A report." }),
        issue("F-3", { title: "Accepted one", body: "Done." }, { state: "accepted", result: { issueNumber: "f1" as unknown as number } }),
        issue("F-4", { title: "Rejected one", body: "No." }, { state: "rejected" }),
      ],
    },
  ];
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "list_map_plan_proposals":
        return Promise.resolve(structuredClone(proposals));
      case "accept_map_plan_row":
      case "reject_map_plan_row":
      case "reopen_map_plan_row": {
        const p = proposals[0];
        const row = p.rows.find((r) => r.key === args.rowKey)!;
        row.state = cmd === "accept_map_plan_row" ? "accepted" : cmd === "reject_map_plan_row" ? "rejected" : "waiting";
        if (cmd === "accept_map_plan_row") row.result = { issueNumber: `n-${row.key}` as unknown as number };
        return Promise.resolve(structuredClone(p));
      }
      case "get_factory_state":
        return Promise.resolve(state);
      case "approve_factory_item":
        return approveFails ? Promise.reject({ code: "stale_plan", message: "The plan changed." }) : Promise.resolve({});
      case "revoke_factory_approval":
        return Promise.resolve({});
      case "load_hld_gaps":
        return Promise.resolve(hldGaps);
      case "load_hld_index":
        return Promise.resolve(hld);
      case "get_delivery_source":
        return Promise.resolve({ kind: "file", flowId: "plan.flow.md", path: "plan.flow.md" });
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: JSON.stringify(PLAN_DOC), checksum: "c" });
      case "load_delivery_milestones":
        return Promise.resolve({ source: { kind: "file", flowId: "p", path: "p" }, planName: "Plan", milestones: [], readAt: null, stale: false });
      case "read_map_plan_catalog":
        return Promise.resolve({ milestones: [{ number: "m1", title: "Beta", state: "open" }, { number: "m2", title: "GA", state: "open" }], types: [], statuses: [], labels: null, issues: [] });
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
});
afterEach(cleanup);

const TARGET: FactoryTabTarget = { kind: "roadmap", discussionId: "d1", subject: null };
const ROADMAP = { kind: "factory", surface: "roadmap", subject: null } as const;

function renderTab(target: FactoryTabTarget = TARGET) {
  return render(
    <InPlaceReviewScope>
      <FactoryTabView target={target} />
    </InPlaceReviewScope>,
  );
}

const card = (key: string) => screen.findByTestId(`rmp-card-${key}`);

describe("roadmap proposal tab", () => {
  it("RMP-FR-HRGM, RMP-FR-RBLK: the tab reads the proposals of its discussion and reads them again on their event", async () => {
    renderTab();
    await card("F-1");
    expect(calls("list_map_plan_proposals")).toEqual([{ discussionId: "d1" }]);
    proposals[0].rows[1].fields = { ...proposals[0].rows[1].fields, title: "Report v2" } as never;
    emit("map-plan-proposals-changed", { discussionId: "d1" });
    expect(await screen.findByText("Report v2")).toBeInTheDocument();
  });

  it("RMP-FR-ZKNO: the header names the tab, the reads, the coverage, and the decision count", async () => {
    renderTab();
    await card("F-1");
    const tab = screen.getByTestId("roadmap-proposal-tab");
    expect(within(tab).getByRole("heading", { name: "Roadmap proposal" })).toBeInTheDocument();
    expect(tab).toHaveTextContent("read HLD, specs, plan · no source code");
    expect(await within(tab).findByText("1 gap in the HLD")).toBeInTheDocument();
    expect(within(tab).getByText("2 of 4 decided")).toBeInTheDocument();
  });

  it("RMP-FR-KSLV: the tab label names the one milestone of the pending cards", async () => {
    renderTab();
    await card("F-1");
    await waitFor(() => expect(routes.relabel).toHaveBeenLastCalledWith(TARGET, "Roadmap proposal · GA"));
  });

  it("RMP-FR-JABO: the cards group by release and milestone; an untouched milestone shows collapsed as context", async () => {
    renderTab();
    await card("F-1");
    const ga = await screen.findByRole("region", { name: "GA" });
    expect(within(ga).getAllByRole("article")).toHaveLength(4);
    await waitFor(() => expect(screen.getByText("Beta").closest(".rmp-milestone--context")).not.toBeNull());
  });

  it("RMP-FR-BTBA, RMP-FR-YETW: a card shows its state with its tone, ID, name, citations, summary, and facts", async () => {
    renderTab();
    const f1 = await card("F-1");
    expect(within(f1).getByText("to decide")).toHaveClass("badge--warn");
    expect(f1).toHaveTextContent("F-1Alerts");
    expect(f1).toHaveTextContent("cites FA-3");
    expect(f1).toHaveTextContent("The merchant gets an alert.");
    expect(f1).toHaveTextContent("value: no dispute is lost · 1 story · 2 scenarios · after f2");
    expect(within(await card("F-3")).getByText("accepted")).toHaveClass("badge--ok");
    expect(within(await card("F-4")).getByText("rejected")).toHaveClass("badge--danger");
  });

  it("RMP-FR-JZOA: the line under the cards", async () => {
    renderTab();
    await card("F-1");
    expect(screen.getByText("A feature that you do not accept gets no tasks and no runs.")).toBeInTheDocument();
  });

  it("RMP-FR-AZRJ: Accept feature accepts the row, then approves the new plan item with the plan revision of now", async () => {
    renderTab();
    await userEvent.click(within(await card("F-2")).getByRole("button", { name: "Accept feature" }));
    await waitFor(() => expect(calls("approve_factory_item")).toEqual([{ itemId: "n-F-2", planRevision: "rev-1" }]));
    expect(calls("accept_map_plan_row")[0]).toEqual(expect.objectContaining({ discussionId: "d1", proposalId: "pp1", rowKey: "F-2" }));
    // The plan revision is read after the accept and before the approval.
    const order = invokeMock.mock.calls.map((c) => c[0] as string);
    const accepted = order.indexOf("accept_map_plan_row");
    const read = order.indexOf("get_factory_state", accepted);
    expect(read).toBeGreaterThan(accepted);
    expect(order.indexOf("approve_factory_item")).toBeGreaterThan(read);
    expect(visibleToasts().map((t) => t.title)).toContain("Feature approved");
  });

  it("RMP-FR-VIBD: where the approval refuses, the card shows accepted, the line, and Approve, which approves again", async () => {
    approveFails = true;
    renderTab();
    await userEvent.click(within(await card("F-2")).getByRole("button", { name: "Accept feature" }));
    const f2 = await card("F-2");
    await within(f2).findByText("Added to the plan, not approved.");
    expect(within(f2).getByText("accepted")).toBeInTheDocument();
    approveFails = false;
    await userEvent.click(within(f2).getByRole("button", { name: "Approve" }));
    await waitFor(() => expect(calls("approve_factory_item")).toHaveLength(2));
    await waitFor(() => expect(within(f2).queryByText("Added to the plan, not approved.")).toBeNull());
  });

  it("RMP-FR-VTJF: an approved accepted card offers Revoke approval; a rejected one offers Reopen", async () => {
    renderTab();
    const f3 = await card("F-3");
    await userEvent.click(await within(f3).findByRole("button", { name: "Revoke approval" }));
    expect(calls("revoke_factory_approval")).toEqual([{ itemId: "f1" }]);
    await userEvent.click(within(await card("F-4")).getByRole("button", { name: "Reopen" }));
    await waitFor(() => expect(calls("reopen_map_plan_row")[0]).toEqual(expect.objectContaining({ rowKey: "F-4" })));
  });

  it.each([
    ["on the card", TARGET, true],
    ["in the tab of the feature", { kind: "plan_feature", itemId: "f1" } as FactoryTabTarget, false],
  ])("RMP-FR-MLJB: a revoke %s whose status GitHub did not take says so, and Retry revokes again", async (_where, target, onCard) => {
    const usual = invokeMock.getMockImplementation()!;
    const statusError = { code: "github_unreachable", message: "GitHub is unreachable." };
    const answers = [{ itemId: "f1", approval: "proposed", statusError }, { itemId: "f1", approval: "proposed" }];
    invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) =>
      cmd === "revoke_factory_approval"
        ? Promise.resolve(answers.shift())
        : cmd === "load_feature_stories"
          ? Promise.resolve({ text: BODY, source: "file", path: null })
          : usual(cmd, args),
    );
    renderTab(target);
    const at = onCard ? within(await card("F-3")) : screen;
    await userEvent.click(await at.findByRole("button", { name: "Revoke approval" }));
    await waitFor(() =>
      expect(visibleToasts()).toContainEqual(
        expect.objectContaining({ title: "Revoked, but still Ready on GitHub", body: "GitHub is unreachable." }),
      ),
    );
    act(() => visibleToasts().find((t) => t.link)!.link!.onActivate());
    await waitFor(() => expect(visibleToasts().map((t) => t.title)).toContain("Approval revoked"));
    expect(calls("revoke_factory_approval")).toEqual([{ itemId: "f1" }, { itemId: "f1" }]);
    expect(calls("approve_factory_item")).toHaveLength(0);
  });

  it("RMP-FR-MLJB, RMP-FR-VIBD: an accept whose status GitHub did not take is an approval", async () => {
    const usual = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) =>
      cmd === "approve_factory_item"
        ? Promise.resolve({ itemId: "n-F-2", approval: "approved", statusError: { code: "github_unreachable", message: "x" } })
        : usual(cmd, args),
    );
    renderTab();
    await userEvent.click(within(await card("F-2")).getByRole("button", { name: "Accept feature" }));
    await waitFor(() => expect(visibleToasts().map((t) => t.title)).toContain("Approved, but not Ready on GitHub"));
    expect(visibleToasts().map((t) => t.title)).not.toContain("Feature approved");
    expect(within(await card("F-2")).queryByText("Added to the plan, not approved.")).toBeNull();
  });

  it("RMP-FR-HUZJ: Reject rejects the row; Move to sets the milestone as a row edit that Accept feature sends", async () => {
    renderTab();
    await userEvent.click(within(await card("F-2")).getByRole("button", { name: "Reject" }));
    await waitFor(() => expect(calls("reject_map_plan_row")[0]).toEqual(expect.objectContaining({ rowKey: "F-2" })));
    const f1 = await card("F-1");
    await userEvent.click(within(f1).getByRole("button", { name: "Move to…" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Beta" }));
    await userEvent.click(within(await card("F-1")).getByRole("button", { name: "Accept feature" }));
    await waitFor(() => expect(calls("accept_map_plan_row")).toHaveLength(1));
    expect(calls("accept_map_plan_row")[0].edits).toEqual(expect.objectContaining({ milestone: { number: "m1", title: "Beta" } }));
  });

  it("RMP-FR-CAEW: a selected card takes A, R, Space, and D", async () => {
    renderTab();
    const f1 = await card("F-1");
    f1.focus();
    await userEvent.keyboard("r");
    await waitFor(() => expect(calls("reject_map_plan_row")).toHaveLength(1));
    const f2 = await card("F-2");
    f2.focus();
    await userEvent.keyboard("a");
    await waitFor(() => expect(calls("accept_map_plan_row")).toHaveLength(1));
    (await card("F-3")).focus();
    await userEvent.keyboard(" ");
    expect(await screen.findByTestId("rmp-feature-view")).toBeInTheDocument();
  });

  it("RMP-FR-WVPE, RMP-FR-OHTM, RMP-FR-ISEC: the column is the discussion of the surface roadmap, a selected card that is not accepted sends its first linked HLD part, and Coverage shows the gaps", async () => {
    renderTab();
    await card("F-1");
    await waitFor(() => expect(calls("open_factory_discussion")[0]).toEqual({ target: ROADMAP }));
    await userEvent.click(within(await card("F-1")).getByText("Alerts"));
    expect(await screen.findByTestId("composer-subject")).toHaveTextContent("F-1");
    act(() => requestFactoryPost(ROADMAP, "Why alerts?"));
    await waitFor(() => expect(calls("add_comment")[0]).toMatchObject({ body: "Why alerts?", selection: { featureId: "FA-3" } }));
    await userEvent.click(screen.getByRole("tab", { name: "Coverage" }));
    const coverage = await screen.findByTestId("rmp-coverage");
    expect(coverage).toHaveTextContent("FA-3Alerts");
    expect(within(coverage).getByRole("button", { name: "F-1 Alerts" })).toBeInTheDocument();
  });

  it.each([
    ["after a check", "2026-12-20T09:00:00Z", false, "The HLD has no gap."],
    ["before a check", null, false, "No check ran yet. Text with no requirement ID needs a check to show its gaps."],
    ["with no HLD file", null, true, "The project has no HLD file."],
  ])("RMP-FR-WVPE: Coverage with no gap %s", async (_case, checkedAt, noFile, sentence) => {
    hldGaps = { ...gaps(), unplanned: [], checkedAt };
    if (noFile) hld = { ...hld, files: [] };
    renderTab();
    await card("F-1");
    await userEvent.click(screen.getByRole("tab", { name: "Coverage" }));
    expect(await screen.findByText(sentence)).toBeInTheDocument();
  });
});

describe("full feature view", () => {
  async function openView(key = "F-1") {
    renderTab();
    await userEvent.click(within(await card(key)).getByRole("button", { name: "Open full feature" }));
    return screen.findByTestId("rmp-feature-view");
  }

  it("RMP-FR-DXVQ, RMP-FR-EHXP: the view opens over the tab with its header; Escape closes it and the focus returns to the card", async () => {
    const view = await openView();
    expect(view).toHaveAttribute("role", "dialog");
    expect(view).toHaveTextContent("to decideF-1Alerts");
    expect(view).toHaveTextContent("GA · after f2 · cites FA-3");
    expect(view).toHaveTextContent("1 of 4");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByTestId("rmp-feature-view")).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(screen.getByTestId("rmp-card-F-1")));
  });

  it("RMP-FR-UUAH: the outline lists the summary, the stories with their counts, More, and the footer counts", async () => {
    const view = await openView();
    const nav = within(view).getByRole("navigation", { name: "Feature outline" });
    expect(within(nav).getAllByRole("button").map((b) => b.textContent)).toEqual([
      "Summary and value",
      "S1 Alert2",
      "Requirements",
      "Qualities",
      "Out of scope",
      "Open questions1",
    ]);
    expect(nav).toHaveTextContent("2 scenarios · 17 lines");
    expect(nav).toHaveTextContent("this proposal");
  });

  it("RMP-FR-ZBFI: scenarios show as Gherkin, and a selected one is the subject of the next message", async () => {
    const view = await openView();
    const scenario = within(view).getByRole("button", { name: "Scenario: Two" });
    await userEvent.click(scenario);
    expect(scenario).toHaveAttribute("aria-pressed", "true");
    expect(within(view).getByText("Selected · in the discussion")).toBeInTheDocument();
    expect(within(view).getByTestId("composer-subject")).toHaveTextContent("S1 scenario 2");
    act(() => requestFactoryPost(calls("open_factory_discussion").slice(-1)[0].target as FactoryDiscussionTarget, "Is it enough?"));
    await waitFor(() => expect(calls("add_comment")[0]?.selection).toMatchObject({ story: "S1", scenario: "2" }));
  });

  it("RMP-FR-IHMA: the decision bar, and J and K between the cards", async () => {
    const view = await openView();
    expect(view).toHaveTextContent("Accept adds the feature and its stories to the plan. No task starts until you approve it.");
    for (const name of ["Edit stories", "Discuss", "Reject", "Accept feature"]) {
      expect(within(view).getByRole("button", { name })).toBeInTheDocument();
    }
    await userEvent.keyboard("j");
    expect(screen.getByTestId("rmp-feature-view")).toHaveTextContent("2 of 4");
    await userEvent.keyboard("k");
    expect(screen.getByTestId("rmp-feature-view")).toHaveTextContent("1 of 4");
  });

  it("RMP-FR-EEOU: Edit stories edits the body in place, and Accept feature sends the edit", async () => {
    const view = await openView("F-2");
    await userEvent.click(within(view).getByRole("button", { name: "Edit stories" }));
    const area = within(view).getByRole("textbox", { name: "Stories of F-2" });
    await userEvent.clear(area);
    await userEvent.type(area, "A better report.");
    await userEvent.click(within(view).getByRole("button", { name: "Keep the edit" }));
    expect(await within(view).findByText("A better report.")).toBeInTheDocument();
    await userEvent.click(within(view).getByRole("button", { name: "Accept feature" }));
    await waitFor(() => expect(calls("accept_map_plan_row")[0].edits).toEqual(expect.objectContaining({ body: "A better report." })));
  });

  it("RMP-FR-NAZM: an update of the row by the agent shows as a body diff", async () => {
    const view = await openView("F-2");
    expect(within(view).queryByTestId("pp-doc")).toBeNull();
    proposals[0].rows[1].fields = { ...proposals[0].rows[1].fields, body: "A report with totals." } as never;
    emit("map-plan-proposals-changed", { discussionId: "d1" });
    expect(await within(screen.getByTestId("rmp-feature-view")).findByTestId("pp-doc")).toBeInTheDocument();
  });

  it("RMP-FR-DNBG: Open as tab opens the feature tab of the row and closes the overlay", async () => {
    const view = await openView();
    await userEvent.click(within(view).getByRole("button", { name: "Open as tab" }));
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "feature", discussionId: "d1", rowKey: "pp1:F-1" }, "F-1 Alerts");
    expect(screen.queryByTestId("rmp-feature-view")).toBeNull();
  });

  it("RMP-FR-RBLK: a view whose row was withdrawn says so and offers only Close", async () => {
    await openView();
    proposals[0].rows = proposals[0].rows.filter((r) => r.key !== "F-1");
    emit("map-plan-proposals-changed", { discussionId: "d1" });
    const view = await screen.findByTestId("rmp-feature-view");
    await within(view).findByText("This feature was withdrawn.");
    expect(within(view).queryByRole("button", { name: "Accept feature" })).toBeNull();
    await userEvent.click(within(view).getAllByRole("button", { name: "Close" })[1]);
    expect(screen.queryByTestId("rmp-feature-view")).toBeNull();
  });
});

describe("feature tabs and placeholders", () => {
  it("RMP-FR-DNBG: the feature tab of a row shows the same view, without the overlay", async () => {
    renderTab({ kind: "feature", discussionId: "d1", rowKey: "pp1:F-1" });
    const view = await screen.findByTestId("rmp-feature-view");
    expect(view).toHaveAttribute("role", "region");
    expect(view).toHaveTextContent("F-1Alerts");
  });

  it("RMP-FR-VHAE, RMP-FR-WOTA: a feature in the plan reads its stories and offers Approve or Revoke approval and Open stories", async () => {
    invokeMock.mockImplementation(((base) => (cmd: string, args: Record<string, unknown>) =>
      cmd === "load_feature_stories"
        ? Promise.resolve({ text: BODY, source: "file", path: "plan/features/f1.md" })
        : base(cmd, args))(invokeMock.getMockImplementation()!));
    renderTab({ kind: "plan_feature", itemId: "f1" });
    const view = await screen.findByTestId("rmp-feature-view");
    expect(calls("load_feature_stories")).toEqual([{ itemId: "f1" }]);
    expect(view).toHaveTextContent("plan/features/f1.md");
    expect(within(view).queryByRole("button", { name: "Edit stories" })).toBeNull();
    expect(within(view).queryByRole("button", { name: "Accept feature" })).toBeNull();
    await userEvent.click(await within(view).findByRole("button", { name: "Revoke approval" }));
    expect(calls("revoke_factory_approval")).toEqual([{ itemId: "f1" }]);
    await userEvent.click(within(view).getByRole("button", { name: "Open stories" }));
    expect(routes.openFile).toHaveBeenCalledWith("plan/features/f1.md");
  });

  it("RMP-FR-WOTA, RMP-FR-VHAE: stories in a Flow description show no Open stories, and the footer names the Flow description", async () => {
    invokeMock.mockImplementation(((base) => (cmd: string, args: Record<string, unknown>) =>
      cmd === "load_feature_stories"
        ? Promise.resolve({ text: BODY, source: "file", path: null })
        : base(cmd, args))(invokeMock.getMockImplementation()!));
    renderTab({ kind: "plan_feature", itemId: "f1" });
    const view = await screen.findByTestId("rmp-feature-view");
    expect(view).toHaveTextContent("Flow description");
    expect(await within(view).findByRole("button", { name: "Revoke approval" })).toBeInTheDocument();
    expect(within(view).queryByRole("button", { name: "Open stories" })).toBeNull();
    expect(routes.openFile).not.toHaveBeenCalled();
    expect(calls("open_tracker_link")).toEqual([]);
  });

  it("TAB-FR-RHHY: the merge kind and the reconcile kind open their own surfaces", async () => {
    renderTab({ kind: "merge", itemId: "t-9" });
    expect(screen.queryByTestId("factory-tab-placeholder")).toBeNull();
    cleanup();
    renderTab({ kind: "reconcile" });
    expect(await screen.findByTestId("reconcile-tab")).toBeInTheDocument();
  });

  it("RMP-FR-HRGM: the summary row of a roadmap proposal opens the roadmap proposal tab", async () => {
    render(
      <InPlaceReviewScope>
        <MapPlanEntry discussionId="d1" proposalId="pp1" />
      </InPlaceReviewScope>,
    );
    await userEvent.click(await screen.findByRole("button", { name: "Open roadmap" }));
    expect(routes.openTab).toHaveBeenCalledWith(TARGET, "Roadmap proposal");
  });
});

describe("one decision at a time, and the keys of the overlay", () => {
  /** Hold one command until the test settles it. Every other command answers as the base mock does. */
  function hold(name: string): () => void {
    let settle: () => void = () => {};
    const base = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) =>
      cmd === name ? new Promise((resolve) => (settle = () => resolve({}))) : base(cmd, args),
    );
    return () => settle();
  }

  it("RMP-FR-VTJF: Revoke approval on a card is off while its call runs, and a second press sends nothing", async () => {
    const settle = hold("revoke_factory_approval");
    renderTab();
    const revoke = await within(await card("F-3")).findByRole("button", { name: "Revoke approval" });
    await userEvent.click(revoke);
    await waitFor(() => expect(revoke).toBeDisabled());
    await userEvent.click(revoke);
    expect(calls("revoke_factory_approval")).toHaveLength(1);
    settle();
    await waitFor(() => expect(revoke).toBeEnabled());
  });

  it("RMP-FR-VIBD: Approve after a refused approval is off while its call runs", async () => {
    approveFails = true;
    renderTab();
    await userEvent.click(within(await card("F-2")).getByRole("button", { name: "Accept feature" }));
    const f2 = await card("F-2");
    const approve = await within(f2).findByRole("button", { name: "Approve" });
    approveFails = false;
    const settle = hold("approve_factory_item");
    await userEvent.click(approve);
    await waitFor(() => expect(approve).toBeDisabled());
    await userEvent.click(approve);
    expect(calls("approve_factory_item")).toHaveLength(2);
    settle();
    await waitFor(() => expect(within(f2).queryByText("Added to the plan, not approved.")).toBeNull());
  });

  it("RMP-FR-WOTA: in the tab of a feature in the plan, Revoke approval is off while its call runs", async () => {
    const base = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) =>
      cmd === "load_feature_stories" ? Promise.resolve({ text: BODY, source: "file", path: "plan/features/f1.md" }) : base(cmd, args),
    );
    const settle = hold("revoke_factory_approval");
    renderTab({ kind: "plan_feature", itemId: "f1" });
    const view = await screen.findByTestId("rmp-feature-view");
    const revoke = await within(view).findByRole("button", { name: "Revoke approval" });
    await userEvent.click(revoke);
    await waitFor(() => expect(revoke).toBeDisabled());
    await userEvent.click(revoke);
    expect(calls("revoke_factory_approval")).toHaveLength(1);
    settle();
    await waitFor(() => expect(revoke).toBeEnabled());
  });

  it("RMP-FR-DXVQ: Tab and Shift+Tab stay inside the overlay", async () => {
    renderTab();
    await userEvent.click(within(await card("F-1")).getByRole("button", { name: "Open full feature" }));
    const view = await screen.findByTestId("rmp-feature-view");
    await waitFor(() => expect(document.activeElement).toBe(view));
    // The docked column of the overlay renders later: wait for its composer, and
    // read the stops again before each check, so a late control cannot move the last stop.
    await within(view).findByRole("textbox");
    const stops = () =>
      Array.from(
        view.querySelectorAll<HTMLElement>('button:not([disabled]), input:not([disabled]), textarea:not([disabled]), select:not([disabled]), [href], [tabindex]:not([tabindex="-1"])'),
      );
    await userEvent.tab();
    expect(document.activeElement).toBe(stops()[0]);
    await userEvent.tab({ shift: true });
    const last = stops();
    expect(document.activeElement).toBe(last[last.length - 1]);
    await userEvent.tab();
    expect(document.activeElement).toBe(stops()[0]);
  });

  it("RMP-FR-DXVQ: Escape in a field of the overlay leaves the field; the next Escape closes the overlay", async () => {
    renderTab();
    await userEvent.click(within(await card("F-1")).getByRole("button", { name: "Open full feature" }));
    const view = await screen.findByTestId("rmp-feature-view");
    // A field of the overlay, as the reply composer of its discussion is.
    const field = document.createElement("textarea");
    view.appendChild(field);
    field.focus();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByTestId("rmp-feature-view")).toBeInTheDocument();
    expect(document.activeElement).toBe(view);
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByTestId("rmp-feature-view")).toBeNull();
  });
});
