/** The brief of the Factory Floor (`FFL-factory-floor.md` FFL-FR-VFDN to FFL-FR-ACQY). */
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

import { resetLogBufferForTest } from "../../../logging";
import { batchDecisionRequest, resetBatchDecisionForTest } from "../../../state/batchDecision";
import { resetBriefVisitForTest } from "../../../state/briefVisit";
import { resetDiscussionColumns } from "../../../state/discussionColumn";
import { resetFactoryPostsForTest, takeFactoryPost } from "../../../state/factoryPosts";
import { configureFactoryShell, resetFactoryTabsForTest, roadmapTarget, type FactoryShellRoutes } from "../../../state/factoryTabs";
import { factoryBrief } from "../../../test/factoryBriefFixtures";
import { factoryState, inboxItem, plan } from "../../../test/factoryFixtures";
import type { FactoryBrief as Brief } from "../../../types/factoryBrief";
import { FactoryBrief, type FactoryBriefProps } from "./FactoryBrief";
import { NO_FOCUS } from "./FocusPart";

let answer: Brief | Promise<Brief>;
let routes: Partial<Record<keyof FactoryShellRoutes, ReturnType<typeof vi.fn>>>;
const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);

beforeEach(() => {
  resetLogBufferForTest();
  resetFactoryTabsForTest();
  resetFactoryPostsForTest();
  resetBriefVisitForTest();
  resetBatchDecisionForTest();
  resetDiscussionColumns();
  answer = factoryBrief();
  routes = { openTab: vi.fn(), openRunTab: vi.fn(), showPlanItem: vi.fn(), openPlanFeature: vi.fn(), openMerge: vi.fn() };
  configureFactoryShell(routes as unknown as FactoryShellRoutes);
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: { focus?: { text: string } | null }) => {
    switch (cmd) {
      case "append_log_records":
      case "mark_factory_brief_seen":
      case "open_settings_window":
        return Promise.resolve();
      case "get_factory_brief":
        return Promise.resolve(answer);
      case "set_factory_focus":
        return Promise.resolve(factoryBrief({ focus: args.focus ? { text: args.focus.text, items: [] } : null }));
      case "open_factory_discussion":
        return Promise.resolve({ id: "roadmap-1" });
      default:
        return Promise.reject(new Error(`unexpected ${cmd}`));
    }
  });
});
afterEach(() => cleanup());

function show(extra: Partial<FactoryBriefProps> = {}) {
  const props: FactoryBriefProps = {
    factory: factoryState(),
    plan: plan(),
    label: (id) => id.toUpperCase(),
    folded: false,
    onFolded: vi.fn(),
    setupDismissed: false,
    onDismissSetup: vi.fn(),
    nicknameOf: () => "helga",
    onOpenExternal: vi.fn(),
    onFocusProposal: vi.fn(),
    ...extra,
  };
  const view = render(<FactoryBrief {...props} />);
  return { ...view, props };
}
const part = (name: string) => screen.findByRole("region", { name });

describe("the brief", () => {
  it("FFL-FR-VFDN, FFL-FR-KXTI: it answers before the author asks, and folds to its headline", async () => {
    answer = factoryBrief({ stuck: [{ itemId: "t2", root: { kind: "tracker_status", itemId: "t2" } }] });
    const { props, rerender } = show();
    const head = screen.getByTestId("factory-brief-headline");
    expect(head).toHaveTextContent("Loading…");
    await waitFor(() => expect(head).toHaveTextContent("1 stuck"));
    const toggle = screen.getByRole("button", { expanded: true });
    await userEvent.click(toggle);
    expect(props.onFolded).toHaveBeenCalledWith(true);
    rerender(<FactoryBrief {...props} folded />);
    expect(screen.getByTestId("factory-brief-headline")).toHaveTextContent("1 stuck");
    expect(screen.queryByRole("region", { name: "Stuck" })).toBeNull();
  });

  it("FFL-FR-KXTI, FFL-FR-RLGR: a quiet project says so, and shows no empty part", async () => {
    show();
    await screen.findByText("Nothing changed.");
    for (const name of ["Changed", "Running", "Stuck", "Next", "Reminders"]) {
      expect(screen.queryByRole("region", { name })).toBeNull();
    }
  });

  it("FFL-FR-RLGR: a part shows five rows, and the rest on request", async () => {
    answer = factoryBrief({
      changed: Array.from({ length: 7 }, (_, n) => ({ itemId: `x${n}`, before: "ready" as const, after: "running" as const, at: "" })),
    });
    show();
    const changed = await part("Changed");
    expect(within(changed).getAllByRole("listitem")).toHaveLength(5);
    await userEvent.click(within(changed).getByRole("button", { name: "2 more" }));
    expect(within(changed).getAllByRole("listitem")).toHaveLength(7);
  });

  it("FFL-FR-LFSD: a row opens the surface of its item, and an external blocker opens in the browser", async () => {
    const url = "https://github.com/acme/api/issues/7";
    answer = factoryBrief({
      stuck: [
        { itemId: "t2", root: { kind: "external", title: "API v2", url } },
        { itemId: "t3", root: { kind: "item", itemId: "x1", status: "failed" } },
      ],
    });
    const { props } = show();
    const stuck = await part("Stuck");
    await userEvent.click(within(stuck).getByRole("button", { name: /API v2/ }));
    expect(props.onOpenExternal).toHaveBeenCalledWith(url);
    await userEvent.click(within(stuck).getByRole("button", { name: /: failed/ }));
    expect(routes.openTab).toHaveBeenCalledWith(expect.objectContaining({ kind: "run", runId: "r-x1" }), expect.anything());
  });

  it("FFL-FR-AQAJ, FFL-FR-RLGR: one line counts what the Maintainer did, and opens the list with each reason", async () => {
    const at = "2026-12-25T10:00:00Z";
    const base = { at, cause: "event" as const, signals: [], until: [], outcome: "done" as const };
    answer = factoryBrief({
      maintainer: [
        { ...base, id: "a2", kind: "hold", runId: null, itemId: "t2", until: ["t1"], reason: "Both change the API." },
        { ...base, id: "a1", kind: "restart", runId: "r-t1", itemId: "t1", reason: "The dev server hangs." },
      ],
    });
    show();
    const line = await screen.findByTestId("brief-maintainer");
    expect(line).toHaveTextContent("1 restart, 1 hold");
    const part = within(screen.getByRole("region", { name: "Maintainer" }));
    expect(part.queryByRole("listitem")).not.toBeInTheDocument();
    await userEvent.click(line);
    expect(part.getAllByRole("listitem")[0]).toHaveTextContent(/Held .* until .* merges.*Both change the API\./);
    await userEvent.click(part.getByRole("button", { name: /The dev server hangs\./ }));
    expect(routes.openTab).toHaveBeenCalled();
    // A quiet Maintainer shows no part.
    cleanup();
    answer = factoryBrief({ maintainer: [] });
    show();
    await screen.findByTestId("factory-brief-headline");
    expect(screen.queryByTestId("brief-maintainer")).not.toBeInTheDocument();
  });

  it("FFL-FR-UBNR, HLE-FR-HQYT: the action of a next item opens its window, and Plan this asks the agent", async () => {
    answer = factoryBrief({
      next: [
        { itemId: "t4", reason: "start", inFocus: true },
        { itemId: "f3", reason: "plan", inFocus: false },
      ],
    });
    show();
    const next = await part("Next");
    expect(next).toHaveTextContent("in the focus");
    await userEvent.click(within(next).getByRole("button", { name: /^Start…/ }));
    expect(batchDecisionRequest()?.itemIds).toEqual(["t4"]);
    await userEvent.click(within(next).getByRole("button", { name: /^Plan this/ }));
    const target = { kind: "factory", surface: "feature", subject: "f3" } as const;
    expect(takeFactoryPost(target)).toMatch(/^Plan the feature \S/);
    expect(takeFactoryPost(target)).toBeNull();
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "plan_feature", itemId: "f3" }, expect.anything());
  });

  it("FFL-FR-VDUV: Update the plan asks for the corrections in the roadmap discussion", async () => {
    answer = factoryBrief({
      outside: [{ commit: "abc1234", title: "Add X (#2)", at: "", pullRequest: 2, featureIds: ["FA-1"] }],
    });
    show();
    const outside = await part("Merged outside the Factory");
    expect(outside).toHaveTextContent("Concerns FA-1");
    await userEvent.click(within(outside).getByRole("button", { name: "Update the plan…" }));
    expect(takeFactoryPost(roadmapTarget(null))).toContain("- abc1234 Add X (#2) (FA-1)");
    await waitFor(() => expect(routes.openTab).toHaveBeenCalledWith(expect.objectContaining({ kind: "roadmap" }), expect.anything()));
  });

  it("FFL-FR-CAZG: the author sets the focus in place, and an empty text removes it", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: NO_FOCUS }));
    await userEvent.type(screen.getByRole("textbox", { name: "Focus" }), " Ship the API ");
    const add = screen.getByRole("combobox", { name: "Add an item to the focus" });
    await userEvent.selectOptions(add, "f1");
    await userEvent.selectOptions(add, "f2");
    expect(within(add).queryByRole("option", { name: "Refunds" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: /^Remove Card capture/ }));
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await screen.findByText("Ship the API");
    expect(calls("set_factory_focus")[0]).toEqual({ focus: { text: "Ship the API", itemIds: ["f2"] } });
    await userEvent.click(screen.getByRole("button", { name: "Edit" }));
    await userEvent.clear(screen.getByRole("textbox", { name: "Focus" }));
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(calls("set_factory_focus")[1]).toEqual({ focus: null }));
    expect(await screen.findByRole("button", { name: NO_FOCUS })).toHaveFocus();
  });

  it("FFL-FR-RNUD: a visit counts from one instant, each shown answer is kept as seen, and Mark as read ends the visit", async () => {
    const first = show();
    await screen.findByText("Nothing changed.");
    expect(calls("get_factory_brief")).toEqual([{ since: null }]);
    await waitFor(() => expect(calls("mark_factory_brief_seen")).toHaveLength(1));
    expect(calls("mark_factory_brief_seen")[0].at).toMatch(/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/);
    // The surface mounts again in the same visit.
    first.unmount();
    show();
    await screen.findByText("Nothing changed.");
    expect(calls("get_factory_brief")[1]).toEqual({ since: factoryBrief().since });
    await waitFor(() => expect(calls("mark_factory_brief_seen")).toHaveLength(2));
    await userEvent.click(screen.getByRole("button", { name: "Mark as read" }));
    await waitFor(() => expect(calls("get_factory_brief")).toHaveLength(3));
    expect(calls("get_factory_brief")[2]).toEqual({ since: null });
    await userEvent.selectOptions(screen.getByRole("combobox"), "week");
    await waitFor(() => expect(calls("get_factory_brief").slice(-1)[0].since).toMatch(/^\d{4}-.*\dZ$/));
  });

  it("FFL-FR-AGJN: it names the agent that answers where none is chosen", async () => {
    answer = factoryBrief({ setup: [{ slot: "planning", agentId: "a1" }] });
    const { props, rerender } = show();
    expect(await screen.findByTestId("factory-brief-setup")).toHaveTextContent("@helga answers here");
    await userEvent.click(screen.getByRole("button", { name: "Choose agent…" }));
    expect(calls("open_settings_window")).toHaveLength(1);
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(props.onDismissSetup).toHaveBeenCalled();
    rerender(<FactoryBrief {...props} setupDismissed />);
    expect(screen.queryByTestId("factory-brief-setup")).toBeNull();
  });

  it("FFL-FR-ACQY: it reads again on each event, keeps the shown answer, and names a part it cannot read", async () => {
    answer = factoryBrief({ changed: null, waits: { counts: { blocks_work: 1, approvals: 0, merges: 0 }, first: [inboxItem("q1", "run_question", { runId: "r-t4" })] } });
    show();
    expect(await part("Changed")).toHaveTextContent("Not available now.");
    let release: (b: Brief) => void = () => {};
    answer = new Promise((resolve) => (release = resolve));
    for (const name of ["factory-changed", "factory-inbox-changed", "factory-brief-changed", "hld-index-changed"]) {
      const before = calls("get_factory_brief").length;
      act(() => listeners[name].forEach((h) => h({ payload: {} })));
      await waitFor(() => expect(calls("get_factory_brief").length).toBe(before + 1));
    }
    expect(screen.getByTestId("factory-brief-headline")).toHaveTextContent("1 waits for you");
    await act(async () => release(factoryBrief()));
    await screen.findByText("Nothing changed.");
  });
});
