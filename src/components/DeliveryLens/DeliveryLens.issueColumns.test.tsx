/**
 * The side columns of the issue view, the step to another item, and the
 * discussion of the item in the view
 * (`../../../specifications/ui/MIV-map-issue-view.md` MIV-FR-HIHD ..
 * MIV-FR-TIRM; `SMP-specification-map.md` SMP-FR-VCEU).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../../test/flowMocks")).invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../../test/flowMocks")).listen,
}));

import { resetLogBufferForTest } from "../../logging";
import { resetDiscussionColumns } from "../../state/discussionColumn";
import { resetToasts } from "../../state/toasts";
import type { Discussion, MapNodeRef } from "../../types";
import { callsOf } from "../../test/flowCanvasHarness";
import { chooseIssueAction, clickItem, issueView, itemEl, queryIssueView } from "../../test/flowFixtures";
import { emitEvent, resetListeners } from "../../test/flowMocks";
import { item, plan } from "../../test/flowPlanFixtures";
import { CONTEXT_ESTIMATE } from "../../test/invokeMocks";
import { AGENT, createRow, HUMAN, mapComment, mapThread, proposal } from "../../test/mapPlanFixtures";
import {
  clearLensStores,
  collapsedLayout,
  deliveryBackend,
  expectCentred,
  githubAnswer,
  githubSource,
  issueFacts,
  milestoneFacts,
  renderLens,
  settle,
  type DeliveryBackend,
} from "../../test/deliveryLensHarness";

const DOC = plan([
  item("m1", "milestone"),
  item("t1", "task", { parentId: "m1" }),
  item("t2", "task", { parentId: "m1" }),
]);
const TRACKER = [milestoneFacts("m1", 3), issueFacts("t1", 51, { milestoneItemId: "m1" }), issueFacts("t2", 53)];
const node = (id: string): MapNodeRef => ({ lens: "delivery", kind: "item", id, label: id.toUpperCase() });

let b: DeliveryBackend;
let threads: Discussion[];

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  resetListeners();
  resetDiscussionColumns();
  b = deliveryBackend(DOC, githubAnswer(DOC, { tracker: TRACKER }));
  threads = [
    mapThread("a", ["Is this ready to start?", "Yes."], node("t1")),
    mapThread("done", ["An old question"], node("t1"), { resolved: true }),
    mapThread("b", ["About the other one"], node("t2")),
    mapThread("whole", ["About the map"]),
    mapThread("gone", ["About an item that left the plan"], node("gone")),
  ];
  b.on.list_map_discussions = () => threads;
  b.on.open_map_discussion = (args) => {
    const made = mapThread("made", [String(args.body)], args.mapNode as MapNodeRef);
    threads = [...threads, made];
    return made;
  };
  b.on.resolve_comment_author_identity = () => HUMAN;
  b.on.estimate_discussion_context = () => CONTEXT_ESTIMATE;
  for (const cmd of ["list_project_agents", "list_agent_turns", "list_ai_api_catalogs", "list_map_plan_proposals"]) {
    b.on[cmd] = () => [];
  }
  b.on.get_active_ai_api_catalog = () => ({ resolution: "none_configured", catalog: null });
});

afterEach(() => {
  vi.unstubAllGlobals();
  cleanup();
  clearLensStores();
  resetDiscussionColumns();
});

async function open(id: string | null, options: { windowWidth?: number } = {}) {
  const r = await renderLens({ source: async () => githubSource(), ...options });
  await screen.findByTestId("flow-item-t1");
  await settle();
  if (id) {
    clickItem(id);
    await screen.findByTestId("map-issue-view");
    await settle();
  }
  return r;
}

/** A control of the header of the view. */
const button = (name: string | RegExp) =>
  within(issueView().querySelector(".miv-head") as HTMLElement).getByRole("button", { name });
const talk = () => within(issueView()).queryByTestId("miv-discussion");
const properties = () => within(issueView()).queryByRole("complementary", { name: "Properties" });

describe("the side columns (MIV-FR-THGX, MIV-FR-QVSU, MIV-FR-CGYO)", () => {
  it("MIV-FR-THGX, MIV-FR-QVSU, MIV-FR-CGYO: the toggles are independent, stay for the next item, and the header sums up hidden properties", async () => {
    await open("t1");
    expect(button("Properties")).toHaveAttribute("aria-pressed", "true");
    expect(button(/^Discussion/)).toHaveAttribute("aria-pressed", "false");
    expect(within(issueView()).queryByTestId("miv-summary")).toBeNull();
    fireEvent.click(button(/^Discussion/));
    expect(properties()).not.toBeNull();
    expect(talk()).not.toBeNull();
    fireEvent.click(button("Properties"));
    expect(properties()).toBeNull();
    expect(talk()).not.toBeNull();
    expect(within(issueView()).getByTestId("miv-summary")).toHaveTextContent("todoM1");
    clickItem("t2");
    await waitFor(() => expect(issueView()).toHaveAttribute("data-item", "t2"));
    expect(properties()).toBeNull();
    fireEvent.click(within(issueView()).getByTestId("miv-summary"));
    expect(properties()).not.toBeNull();
    // The summary went away, so its toggle holds the focus.
    expect(button("Properties")).toHaveFocus();
  });

  it("MIV-FR-IIMQ: under 1440px the discussion collapses the properties to their header, and there is no splitter", async () => {
    await open("t1", { windowWidth: 1280 });
    const head = () => within(issueView()).getByTestId("miv-properties-head");
    expect(head()).toHaveAttribute("aria-expanded", "true");
    fireEvent.click(button(/^Discussion/));
    expect(head()).toHaveAttribute("aria-expanded", "false");
    expect(head()).toHaveTextContent("todoM1");
    expect(within(issueView()).queryByTestId("miv-side")).toBeNull();
    expect(within(issueView()).queryByTestId("miv-splitter")).toBeNull();
    fireEvent.click(head());
    expect(within(issueView()).getByTestId("miv-side")).toBeInTheDocument();
    // What the author expanded stays for the next item.
    fireEvent.click(button("Next item"));
    await waitFor(() => expect(issueView()).toHaveAttribute("data-item", "t2"));
    await settle();
    expect(head()).toHaveAttribute("aria-expanded", "true");
    fireEvent.click(head());
    fireEvent.click(button(/^Discussion/));
    expect(head()).toHaveAttribute("aria-expanded", "true");
  });

  it("MIV-FR-BYHD: the splitter moves with the arrow keys and the pointer within its limits, and the session holds the width", async () => {
    await open("t1");
    fireEvent.click(button(/^Discussion/));
    const splitter = within(issueView()).getByRole("separator", { name: "Resize the discussion column" });
    expect(splitter).toHaveAttribute("aria-valuenow", "360");
    for (const [key, width] of [["ArrowLeft", "376"], ["ArrowRight", "360"], ["Home", "640"], ["ArrowLeft", "640"], ["End", "280"]]) {
      fireEvent.keyDown(splitter, { key });
      expect(splitter).toHaveAttribute("aria-valuenow", width);
    }
    const bounds = vi
      .spyOn(HTMLElement.prototype, "getBoundingClientRect")
      .mockReturnValue({ left: 0, right: 1200, width: 1200, top: 0, bottom: 700, height: 700 } as DOMRect);
    fireEvent.pointerDown(splitter);
    fireEvent.pointerMove(window, { clientX: 700 });
    expect(splitter).toHaveAttribute("aria-valuenow", "500");
    fireEvent.pointerMove(window, { clientX: 100 });
    expect(splitter).toHaveAttribute("aria-valuenow", "640");
    fireEvent.pointerUp(window);
    fireEvent.pointerMove(window, { clientX: 700 });
    bounds.mockRestore();
    expect(talk()).toHaveStyle({ width: "640px" });
    fireEvent.click(button("Close"));
    clickItem("t1");
    await screen.findByTestId("map-issue-view");
    expect(talk()).toHaveStyle({ width: "640px" });
  });
});

describe("the step to another item and the actions (MIV-FR-HIHD, MIV-FR-PVSL)", () => {
  it("MIV-FR-HIHD, MIV-FR-HULC: Next and Previous keep the view open, select the item, keep the focus, and stop at the ends", async () => {
    await open("m1");
    expect(button("Previous item")).toHaveAttribute("aria-disabled", "true");
    const next = button("Next item");
    next.focus();
    fireEvent.click(next);
    await waitFor(() => expect(issueView()).toHaveAttribute("data-item", "t1"));
    expect(itemEl("t1")).toHaveAttribute("data-selected", "true");
    expect(button("Next item")).toHaveFocus();
    fireEvent.click(button("Next item"));
    await waitFor(() => expect(issueView()).toHaveAttribute("data-item", "t2"));
    // The control keeps the focus at the end, and does nothing.
    expect(button("Next item")).toHaveAttribute("aria-disabled", "true");
    expect(button("Next item")).toHaveFocus();
    fireEvent.click(button("Next item"));
    expect(issueView()).toHaveAttribute("data-item", "t2");
    fireEvent.click(button("Previous item"));
    await waitFor(() => expect(issueView()).toHaveAttribute("data-item", "t1"));
  });

  it("MIV-FR-HIHD: Next passes an item that the status filter hides, and expands the group of the item it shows", async () => {
    const doc = plan([
      item("f1", "feature"),
      item("t1", "task", { parentId: "f1" }),
      item("t2", "task", { parentId: "f1" }),
    ]);
    const tracker = [issueFacts("f1", 42), issueFacts("t1", 51, { status: "Done", state: "closed" }), issueFacts("t2", 53)];
    b.plan = () => githubAnswer(doc, { tracker });
    b.view = { hidden: ["done"], blockedOnly: false };
    b.layout = collapsedLayout(["f1"]);
    await renderLens({ source: async () => githubSource() });
    await screen.findByTestId("flow-item-f1");
    await settle();
    clickItem("f1");
    await screen.findByTestId("map-issue-view");
    fireEvent.click(button("Next item"));
    await waitFor(() => expect(issueView()).toHaveAttribute("data-item", "t2"));
    await waitFor(() => expect(itemEl("f1")).toHaveAttribute("data-collapsed", "false"));
  });

  it("MIV-FR-YPWK: Escape in the menu closes the menu alone", async () => {
    await open("t1");
    fireEvent.click(button("More actions"));
    expect(within(issueView()).getByRole("menuitem", { name: "Remove from the plan…" })).toHaveClass("menu-item--danger");
    fireEvent.keyDown(within(issueView()).getByRole("menu"), { key: "Escape" });
    expect(within(issueView()).queryByRole("menu")).toBeNull();
    expect(button("More actions")).toHaveFocus();
  });

  it("MIV-FR-PVSL: Copy link copies the address, and Show on the map closes the view and centres the item", async () => {
    await open("t1");
    const writeText = vi.fn(async (_: string) => undefined);
    vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { clipboard: { writeText } }));
    chooseIssueAction("Copy link");
    expect(writeText).toHaveBeenCalledWith("https://github.com/acme/payments/issues/51");
    chooseIssueAction("Show on the map");
    expect(queryIssueView()).toBeNull();
    expect(itemEl("t1")).toHaveAttribute("data-selected", "true");
    expectCentred("t1");
  });
});

describe("the discussion of the item (MIV-FR-ZXWQ, MIV-FR-UQFX, MIV-FR-TIRM)", () => {
  it("MIV-FR-ZXWQ, MIV-FR-UQFX: the toggle counts the messages in the open threads of the item, and the column shows those threads alone", async () => {
    await open("t1");
    const toggle = await within(issueView()).findByRole("button", { name: "Discussion, 2 messages" });
    fireEvent.click(toggle);
    const column = await within(issueView()).findByTestId("issue-discussion-column");
    expect(within(column).getByRole("tab", { name: /Is this ready to start/ })).toBeInTheDocument();
    expect(column).not.toHaveTextContent("About the other one");
    expect(column).not.toHaveTextContent("About the map");
    // The resolved thread stands behind the disclosure, and there is no Focus chip.
    expect(within(column).getAllByRole("tab")).toHaveLength(1);
    expect(within(column).getByRole("button", { name: /resolved/i })).toBeInTheDocument();
    expect(within(column).queryByTestId("map-focus-chip")).toBeNull();
    // MIV-FR-YPWK: Escape in the column closes no view.
    fireEvent.keyDown(column, { key: "Escape" });
    expect(issueView()).toBeInTheDocument();
  });

  it("MIV-FR-ZXWQ: the first message of an item with no thread opens one about the item, with the item as its focus", async () => {
    threads = [];
    await open("t2");
    const toggle = button("Discussion");
    expect(toggle).toHaveTextContent("");
    fireEvent.click(toggle);
    const column = await within(issueView()).findByTestId("issue-discussion-column");
    const field = await within(column).findByRole("textbox");
    await userEvent.type(field, "What blocks this?");
    await userEvent.click(within(column).getByRole("button", { name: /^(Post|Send|Start|Open)/ }));
    await waitFor(() => expect(callsOf(b, "open_map_discussion")).toHaveLength(1));
    expect(callsOf(b, "open_map_discussion")[0]).toMatchObject({
      mapNode: node("t2"),
      body: "What blocks this?",
      attachments: [{ kind: "mapNode", node: node("t2") }],
    });
  });

  it("MIV-FR-TIRM, SMP-FR-WNLR: the Map column gives way to the view and returns, and the toolbar toggle acts on the view", async () => {
    const r = await open(null);
    act(() => r.store.setDiscussionVisible(true));
    expect(await screen.findByTestId("map-discussion")).toBeInTheDocument();
    clickItem("t1");
    await screen.findByTestId("map-issue-view");
    await waitFor(() => expect(screen.queryByTestId("map-discussion")).toBeNull());
    const toolbar = within(screen.getByRole("toolbar", { name: "Map controls" }));
    fireEvent.click(toolbar.getByRole("button", { name: "Discussion" }));
    expect(talk()).not.toBeNull();
    expect(r.store.snapshot().discussion.visible).toBe(true);
    fireEvent.click(button("Close"));
    expect(await screen.findByTestId("map-discussion")).toBeInTheDocument();
  });

  it("SMP-FR-VCEU, MIV-FR-TTZU: a revealed thread of an item opens the view of that item on the thread; any other thread stays in the Map column", async () => {
    const r = await open(null);
    act(() => r.store.revealThread("whole", false));
    await waitFor(() => expect(r.store.snapshot().threadReveal).toBeNull());
    expect(queryIssueView()).toBeNull();
    const map = () => within(screen.getByTestId("map-discussion-column"));
    await waitFor(() => expect(map().getByRole("tab", { name: "Map" })).toHaveAttribute("aria-selected", "true"));
    act(() => r.store.revealThread("b", false));
    expect(await screen.findByTestId("map-issue-view")).toHaveAttribute("data-item", "t2");
    const column = await within(issueView()).findByTestId("issue-discussion-column");
    expect(await within(column).findByRole("tab", { name: /About the other one/ })).toHaveAttribute("aria-selected", "true");
    // The same route, while the view of another item is open.
    act(() => r.store.revealThread("a", false));
    await waitFor(() => expect(issueView()).toHaveAttribute("data-item", "t1"));
    // A thread that the view cannot show closes it, so the Map column shows the thread.
    act(() => r.store.revealThread("gone", false));
    await waitFor(() => expect(queryIssueView()).toBeNull());
    await waitFor(() => expect(map().getByRole("tab", { name: "GONE" })).toHaveAttribute("aria-selected", "true"));
  });

  it("MIV-FR-ITSA, MPV-FR-UWQL: a proposal that arrives in the shown thread opens its sheet, and the Map column shows that thread", async () => {
    b.on.list_map_plan_proposals = () => [{ ...proposal([createRow("r1", "Payout schedule")]), id: "p1", discussionId: "a" }];
    const r = await open("t1");
    fireEvent.click(await within(issueView()).findByRole("button", { name: "Discussion, 2 messages" }));
    await within(issueView()).findByRole("tab", { name: /Is this ready to start/ });
    const a = threads[0];
    const arrived = {
      ...a,
      comments: [
        ...a.comments,
        mapComment("a-c9", AGENT, "I propose one step.", { attachments: [{ kind: "mapPlanProposal", proposalId: "p1" }] }),
      ],
    };
    act(() => emitEvent("discussion-changed", arrived));
    await waitFor(() => expect(queryIssueView()).toBeNull());
    expect(r.store.snapshot().discussion).toMatchObject({ visible: true, threadId: "a" });
  });
});
