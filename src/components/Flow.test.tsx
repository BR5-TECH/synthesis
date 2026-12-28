import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { FlowCanvas, fileBinding } from "./Flow";
import { FlowSessionStore } from "../state/flowSessions";
import { parseFlowDocument, serializeFlowDocument } from "../state/flowDocument";
import { resetLogBufferForTest } from "../logging";
import { resetToasts } from "../state/toasts";
import { AUTOSAVE_DELAY_MS } from "../state/writeSchedule";
import { currentMainBranchWrite, requestMainBranchWrite } from "../state/mainBranchWrite";
import type { Discussion } from "../types";
import { DELIVERY_REST_MS } from "./Flow/useDeliveryState";
import {
  callsOf,
  advance,
  clearFlowStores,
  endFakeTimers,
  flowBackend,
  planOf,
  renderFlow,
} from "../test/flowCanvasHarness";
import { canvas, grip, ID, itemEl, panCanvas, descriptionSource, panel, queryItem, selectItem } from "../test/flowFixtures";
import { resetListeners } from "../test/flowMocks";
import { blocks, item, plan, relates, sampleLayout, samplePlan } from "../test/flowPlanFixtures";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../test/flowMocks")).invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../test/flowMocks")).listen,
}));

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  resetListeners();
});

afterEach(async () => {
  await endFakeTimers();
  cleanup();
  clearFlowStores();
});

const viewport = () => document.querySelector(".flow-viewport") as HTMLElement;

/** A discussion of the Flow file with one comment. */
function flowDiscussion(body: string): Discussion {
  return {
    id: "dsc1",
    target: { kind: "artifact", artifactId: ID },
    fragmentTarget: null,
    comments: [
      {
        id: "c1",
        author: { kind: "human", login: "raver119" },
        body,
        quotes: [],
        attachments: [],
        createdAt: "2026-01-01T00:00:00Z",
      },
    ],
    resolved: false,
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
  };
}

/** Press on `el`, move as a pan would, and release on the canvas. */
function pressAndDrag(el: HTMLElement) {
  fireEvent.pointerDown(el, { pointerId: 1, buttons: 1, clientX: 900, clientY: 900 });
  fireEvent.pointerMove(canvas(), { pointerId: 1, buttons: 1, clientX: 980, clientY: 940 });
  fireEvent.pointerUp(canvas(), { pointerId: 1, clientX: 980, clientY: 940 });
}

describe("opening a Flow", () => {
  it("FLO-FR-01, FLO-FR-03, FLO-FR-46: renders the items and edges of a body that the validation calls valid", async () => {
    const b = flowBackend(samplePlan([blocks("e1", "t1", "t2")]), sampleLayout());
    await renderFlow(b);

    const order = b.calls.map((c) => c.cmd);
    expect(order.indexOf("load_artifact_contents_by_id")).toBeLessThan(
      order.indexOf("validate_flow_document"),
    );
    for (const id of ["m1", "f1", "t1", "t2", "ep1", "f2", "t3", "x1"]) {
      expect(itemEl(id)).toBeInTheDocument();
    }
    expect(screen.getByTestId("flow-edge-path-e1")).toBeInTheDocument();
    expect(screen.getByTestId("flow-status")).toHaveTextContent("8 items · 1 edge");
  });

  it("FLO-FR-04: an empty body opens as an empty plan, ready to edit", async () => {
    const b = flowBackend("");
    await renderFlow(b);

    expect(canvas()).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByTestId("flow-status")).toHaveTextContent("0 items · 0 edges");
    expect(screen.getByRole("button", { name: "Add to plan" })).toBeEnabled();
  });

  it("FLO-FR-05: an invalid body shows its violations with their items, renders no plan, and writes nothing", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    b.validation = {
      valid: false,
      violations: [
        { code: "invalid_parent_kind", message: "a task must sit in a feature", elementId: "t1" },
        { code: "dangling_edge_endpoint", message: "edge names no item", edgeId: "e9" },
      ],
    };
    const { flows } = await renderFlow(b);

    const alert = screen.getByRole("alert");
    expect(within(alert).getByText(/could not be read as a Flow/)).toBeInTheDocument();
    const list = screen.getByTestId("flow-violations");
    expect(list).toHaveTextContent("t1");
    expect(list).toHaveTextContent("a task must sit in a feature");
    expect(list).toHaveTextContent("e9");
    expect(canvas()).toBeNull();
    expect(screen.queryByRole("button", { name: "Add to plan" })).toBeNull();
    await act(async () => {
      await flows.flush(ID, { force: true });
    });
    expect(b.writes).toEqual([]);
  });

  it("FLO-FR-05: a version 1 document shows the error state with its unknown_version violation", async () => {
    const b = flowBackend(JSON.stringify({ version: 1, nodes: [], edges: [] }));
    b.validation = {
      valid: false,
      violations: [{ code: "unknown_version", message: "unknown Flow version 1" }],
    };
    await renderFlow(b);

    expect(screen.getByTestId("flow-violations")).toHaveTextContent("unknown Flow version 1");
    expect(canvas()).toBeNull();
  });

  it("FLO-FR-46: nothing of the plan renders, and nothing can be edited, before the validation answers", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    let answer: (r: typeof b.validation) => void = () => {};
    b.on.validate_flow_document = () => new Promise((res) => (answer = res));
    const flows = new FlowSessionStore();
    try {
      act(() => flows.openTab(ID));
      render(<FlowCanvas binding={fileBinding(flows, ID)} />);
      await waitFor(() => expect(callsOf(b, "validate_flow_document")).toHaveLength(1));

      expect(queryItem("t1")).toBeNull();
      expect(screen.queryByRole("button", { name: "Add to plan" })).toBeNull();
      expect(screen.queryByRole("alert")).toBeNull();
      expect(callsOf(b, "load_flow_delivery_state")).toEqual([]);

      await act(async () => answer({ valid: true, violations: [] }));
      expect(await screen.findByTestId("flow-item-t1")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Add to plan" })).toBeEnabled();
    } finally {
      flows.clear();
    }
  });

  it("FLO-FR-06, FLO-FR-14: an item with only a kind and a name renders and takes a connection", async () => {
    const b = flowBackend(plan([item("f1", "feature"), item("t1", "task", { parentId: "f1" }), item("t2", "task", { parentId: "f1" })]));
    const { flows } = await renderFlow(b);

    expect(itemEl("t1")).toHaveAccessibleName("Task T1");
    fireEvent.pointerDown(within(itemEl("t1")).getByLabelText("Connect from T1"), { pointerId: 1, buttons: 1 });
    fireEvent.pointerUp(itemEl("t2"), { pointerId: 1 });
    expect(planOf(flows).edges).toEqual([{ id: expect.any(String), from: "t1", to: "t2", type: "blocks" }]);
  });
});

describe("the band (FLO-FR-25)", () => {
  it("FLO-FR-25: the name and the description are edited in place and are part of the plan", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    const { flows } = await renderFlow(b);

    const name = screen.getByRole("textbox", { name: "Flow name" });
    await userEvent.clear(name);
    await userEvent.type(name, "Payments v2");
    await userEvent.type(screen.getByRole("textbox", { name: "Flow description" }), "EU launch");
    expect(planOf(flows).name).toBe("Payments v2");
    expect(planOf(flows).description).toBe("EU launch");
  });

  it("FLO-FR-25: a missing name is marked, and the Flow still writes", async () => {
    const b = flowBackend(plan([], [], { name: "" }));
    const { flows } = await renderFlow(b);

    const name = screen.getByRole("textbox", { name: "Flow name" });
    expect(name).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByTestId("flow-name-required")).toHaveTextContent("Name required");
    await userEvent.type(screen.getByRole("textbox", { name: "Flow description" }), "x");
    await act(async () => {
      await flows.flush(ID);
    });
    expect(b.writes).toHaveLength(1);
  });

  it("FLO-FR-25: an empty description is absent from the document", async () => {
    const b = flowBackend(plan([], [], { description: "Old" }));
    const { flows } = await renderFlow(b);

    await userEvent.clear(screen.getByRole("textbox", { name: "Flow description" }));
    await act(async () => {
      await flows.flush(ID);
    });
    expect(JSON.parse(b.writes[0])).not.toHaveProperty("description");
  });
});

describe("unsaved changes and writes (FLO-FR-26, FLO-FR-27, FLO-FR-47)", () => {
  it("FLO-FR-26, FLO-FR-27: an edit makes the Flow dirty and writes it a short rest later", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    const { flows } = await renderFlow(b);
    vi.useFakeTimers();

    const field = screen.getByRole("textbox", { name: "Flow description" });
    fireEvent.change(field, { target: { value: "Q" } });
    await advance(AUTOSAVE_DELAY_MS - 100);
    // A further edit restarts the rest, so a burst of typing is one write.
    fireEvent.change(field, { target: { value: "Q3" } });
    expect(flows.get(ID)!.dirty).toBe(true);
    await advance(AUTOSAVE_DELAY_MS - 1);
    expect(b.writes).toEqual([]);
    await advance(1);
    await vi.waitFor(() => expect(b.writes).toHaveLength(1));
    expect(flows.get(ID)!.dirty).toBe(false);
    const written = parseFlowDocument(b.writes[0]);
    expect(written.ok && written.doc.description).toBe("Q3");
    expect(flows.hasPendingWrite(ID)).toBe(false);
  });

  it("FLO-FR-26, FLO-FR-22: selecting, collapsing, panning, and zooming are not edits", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    const { flows } = await renderFlow(b);
    const body = b.body;
    vi.useFakeTimers();

    selectItem("t1");
    expect(itemEl("t1")).toHaveAttribute("data-selected", "true");
    fireEvent.click(screen.getByRole("button", { name: "Collapse F1" }));
    expect(screen.getByRole("button", { name: "Expand F1" })).toBeInTheDocument();
    panCanvas(40, 30);
    expect(viewport().style.transform).toContain("translate(64px, 54px)");
    fireEvent.click(screen.getByRole("button", { name: "Zoom in" }));
    expect(screen.getByTestId("flow-zoom")).toHaveTextContent("110%");
    fireEvent.click(screen.getByRole("button", { name: "Fit" }));

    // Each of them took effect, and none is an edit: past both rests, nothing
    // was written and the state was not asked again.
    await advance(AUTOSAVE_DELAY_MS + DELIVERY_REST_MS);
    expect(flows.get(ID)!.dirty).toBe(false);
    expect(flows.hasPendingWrite(ID)).toBe(false);
    expect(b.writes).toEqual([]);
    expect(callsOf(b, "load_flow_delivery_state")).toHaveLength(1);
    expect(serializeFlowDocument(planOf(flows))).toBe(body);
  });

  it("FLO-FR-47: a write the validation refuses lists every violation, keeps the plan dirty, and writes nothing", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    const { flows } = await renderFlow(b);
    b.validation = {
      valid: false,
      violations: [{ code: "edge_within_lineage", message: "edge joins a lineage", edgeId: "e1" }],
    };

    await userEvent.type(screen.getByRole("textbox", { name: "Flow description" }), "x");
    let result: { ok: boolean } | undefined;
    await act(async () => {
      result = await flows.flush(ID);
    });
    expect(result?.ok).toBe(false);
    expect(b.writes).toEqual([]);
    expect(flows.get(ID)!.dirty).toBe(true);
    expect(screen.getByText("This Flow was not written.")).toBeInTheDocument();
    expect(screen.getByTestId("flow-violations")).toHaveTextContent("edge joins a lineage");
    expect(flows.hasPendingWrite(ID)).toBe(false);
  });
});

describe("the view (FLO-FR-22, FLO-FR-23)", () => {
  it("FLO-FR-22: the view controls zoom and fit, and a press on them neither pans nor clears the selection", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    await renderFlow(b);

    selectItem("t1");
    expect(itemEl("t1")).toHaveAttribute("data-selected", "true");
    const before = viewport().style.transform;
    // A press and a drag that would pan the view if they began on the canvas.
    for (const name of ["Zoom in", "Zoom out", "Fit"]) {
      pressAndDrag(screen.getByRole("button", { name }));
      expect(viewport().style.transform).toBe(before);
      expect(itemEl("t1")).toHaveAttribute("data-selected", "true");
    }

    await userEvent.click(screen.getByRole("button", { name: "Zoom in" }));
    expect(screen.getByTestId("flow-zoom")).toHaveTextContent("110%");
    expect(viewport().style.transform).toBe("translate(24px, 24px) scale(1.1)");
    await userEvent.click(screen.getByRole("button", { name: "Zoom out" }));
    expect(screen.getByTestId("flow-zoom")).toHaveTextContent("100%");
    await userEvent.click(screen.getByRole("button", { name: "Fit" }));
    expect(viewport().style.transform).not.toBe(before);
    expect(itemEl("t1")).toHaveAttribute("data-selected", "true");
  });

  it("FLO-FR-22: a press on empty canvas pans the view and clears the selection", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    await renderFlow(b);

    selectItem("t1");
    expect(viewport().style.transform).toContain("translate(24px, 24px)");
    panCanvas(50, 20);
    expect(viewport().style.transform).toContain("translate(74px, 44px)");
    expect(itemEl("t1")).toHaveAttribute("data-selected", "false");
  });

  it("FLO-FR-22, FLO-FR-ZASL: a reopened Flow shows the default view, and its layout keeps what was collapsed", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    const first = await renderFlow(b);
    await userEvent.click(screen.getByRole("button", { name: "Collapse F1" }));
    await userEvent.click(screen.getByRole("button", { name: "Zoom in" }));
    first.view.unmount();

    render(<FlowCanvas binding={fileBinding(first.flows, ID)} />);
    expect(screen.getByRole("button", { name: "Expand F1" })).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByTestId("flow-zoom")).toHaveTextContent("100%");
  });

  it("FLO-FR-23: a plan of several hundred items renders with no cap", async () => {
    const tasks = Array.from({ length: 300 }, (_, i) =>
      item(`t${i}`, "task", { parentId: "f1" }),
    );
    const b = flowBackend(plan([item("f1", "feature"), ...tasks]));
    await renderFlow(b);

    expect(screen.getByTestId("flow-status")).toHaveTextContent("301 items");
    expect(itemEl("t299")).toBeInTheDocument();
  });
});

describe("the action control (FLO-FR-34, FLO-FR-35, FLO-FR-36)", () => {
  it("FLO-FR-34, FLO-FR-36: the tab carries the action control, bound to the Flow file", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    await renderFlow(b);

    expect(within(canvas()).getByRole("button", { name: "Actions" })).toBeInTheDocument();
    await waitFor(() =>
      expect(callsOf(b, "list_discussions").some((a) => JSON.stringify(a).includes(ID))).toBe(true),
    );
  });

  it("FLO-FR-34: a press on the action control neither pans the view nor clears the selection", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    await renderFlow(b);

    selectItem("t1");
    const before = viewport().style.transform;
    pressAndDrag(within(canvas()).getByRole("button", { name: "Actions" }));
    expect(viewport().style.transform).toBe(before);
    expect(itemEl("t1")).toHaveAttribute("data-selected", "true");
    await userEvent.click(within(canvas()).getByRole("button", { name: "Actions" }));
    expect(screen.getByRole("menu")).toBeInTheDocument();
    expect(itemEl("t1")).toHaveAttribute("data-selected", "true");
    expect(viewport().style.transform).toBe(before);
  });

  it("FLO-FR-35: the Flow's discussions are read in the floating panel, shown and hidden by the discussions control", async () => {
    const opened: Discussion = {
      id: "dsc1",
      target: { kind: "artifact", artifactId: ID },
      fragmentTarget: null,
      comments: [
        {
          id: "c1",
          author: { kind: "human", login: "raver119" },
          body: "Is the order of the refunds right?",
          quotes: [],
          attachments: [],
          createdAt: "2026-01-01T00:00:00Z",
        },
      ],
      resolved: false,
      createdAt: "2026-01-01T00:00:00Z",
      updatedAt: "2026-01-01T00:00:00Z",
    };
    const b = flowBackend(samplePlan(), sampleLayout());
    b.on.list_discussions = () => [opened];
    b.on.list_project_agents = () => [];
    b.on.list_agent_turns = () => [];
    const { flows } = await renderFlow(b);

    // No discussion column: the panel is closed until the control opens it.
    expect(screen.queryByRole("dialog", { name: "Discussion" })).toBeNull();
    expect(document.querySelector(".comment-rail")).toBeNull();
    const control = await within(canvas()).findByRole("button", { name: "Show discussion (1)" });
    await userEvent.click(control);
    const floating = screen.getByRole("dialog", { name: "Discussion" });
    expect(canvas()).toContainElement(floating);
    expect(within(floating).getByText("Is the order of the refunds right?")).toBeInTheDocument();

    await userEvent.click(within(canvas()).getByRole("button", { name: "Hide discussion" }));
    expect(screen.queryByRole("dialog", { name: "Discussion" })).toBeNull();
    expect(flows.get(ID)!.dirty).toBe(false);
    expect(b.writes).toEqual([]);
  });

  it("FLO-FR-07, FLO-FR-34: the add menu and the action control share one transient surface", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    const { flows } = await renderFlow(b);

    await userEvent.click(screen.getByRole("button", { name: "Add to plan" }));
    expect(screen.getByTestId("flow-add-menu")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Actions" }));
    expect(screen.queryByTestId("flow-add-menu")).toBeNull();
    expect(flows.get(ID)!.dirty).toBe(false);
  });

  it("FLO-FR-07: opening the add menu closes no floating overlay of the window, and dismisses the discussion panel as ACT-FR-12 says", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    b.on.list_discussions = () => [flowDiscussion("Is the order of the refunds right?")];
    b.on.list_project_agents = () => [];
    b.on.list_agent_turns = () => [];
    await renderFlow(b);
    await userEvent.click(await within(canvas()).findByRole("button", { name: "Show discussion (1)" }));
    expect(screen.getByRole("dialog", { name: "Discussion" })).toBeInTheDocument();
    // SNV-FR-56: the main branch write confirmation is a floating overlay of the window.
    void requestMainBranchWrite({ write: "edit_file", branch: "main", guard: null, readError: null });
    const overlay = currentMainBranchWrite();
    expect(overlay).not.toBeNull();

    await userEvent.click(screen.getByRole("button", { name: "Add to plan" }));
    expect(screen.getByTestId("flow-add-menu")).toBeInTheDocument();
    expect(currentMainBranchWrite()).toBe(overlay);
    expect(screen.queryByRole("dialog", { name: "Discussion" })).toBeNull();
  });

  it("FLO-FR-36: a discussion opened from the action control targets the Flow file, with no fragment", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    b.on.list_project_agents = () => [];
    b.on.list_agent_turns = () => [];
    b.on.resolve_comment_author_identity = () => ({ kind: "human", login: "raver119" });
    b.on.open_discussion = () => flowDiscussion("Check the order.");
    await renderFlow(b);

    await userEvent.click(within(canvas()).getByRole("button", { name: "Actions" }));
    await userEvent.click(screen.getByRole("menuitem", { name: /Discuss/ }));
    await userEvent.type(await screen.findByRole("textbox", { name: "Discuss this flow" }), "Check the order.");
    await userEvent.click(screen.getByRole("button", { name: "Post" }));
    await waitFor(() => expect(callsOf(b, "open_discussion")).toHaveLength(1));
    expect(callsOf(b, "open_discussion")[0]).toMatchObject({
      target: { kind: "artifact", artifactId: ID },
      fragmentTarget: null,
      body: "Check the order.",
    });
  });
});

describe("description and name (FLO-FR-09, FLO-FR-13)", () => {
  it("FLO-FR-13, FLO-FR-CMPK: a card shows the excerpt alone; the panel renders the description as rich text, and Edit shows its Markdown source", async () => {
    const description = "## Intent\n\nUse **bold** text\n\n## Inputs\n\n- one";
    const b = flowBackend(plan([item("f1", "feature"), item("t1", "task", { parentId: "f1", description })]));
    const { flows } = await renderFlow(b);

    expect(screen.queryByTestId("flow-item-description-t1")).toBeNull();
    expect(screen.getByTestId("flow-item-excerpt-t1")).toHaveTextContent(/^Use bold text$/);
    selectItem("t1");
    const rendered = within(panel()).getByTestId("flow-item-description-t1");
    expect(within(rendered).getByText("bold").tagName).toBe("STRONG");
    expect(within(rendered).getByText("Inputs")).toBeInTheDocument();
    expect(within(panel()).queryByRole("textbox", { name: "Description" })).toBeNull();
    const source = descriptionSource();
    expect(source).toHaveValue(description);
    expect(within(panel()).queryByRole("toolbar")).toBeNull();
    await userEvent.clear(source);
    await userEvent.type(source, "Plain");
    expect(planOf(flows).items[1].description).toBe("Plain");
  });

  it("FLO-FR-13: a description that opens with its own Description heading does not show the panel's Description label as well", async () => {
    const b = flowBackend(plan([item("f1", "feature"), item("t1", "task", { parentId: "f1", description: "## Description\n\nBody" }), item("t2", "task", { parentId: "f1", description: "Body" })]));
    await renderFlow(b);

    selectItem("t1");
    expect(within(panel()).getByText("Description", { selector: "label" })).toHaveClass("sr-only");
    selectItem("t2");
    expect(within(panel()).getByText("Description", { selector: "label" })).not.toHaveClass("sr-only");
  });

  it("FLO-FR-13: a container's panel renders its description as rich text; an item with none says so", async () => {
    const b = flowBackend(plan([item("f1", "feature", { description: "A **wide** feature" }), item("t1", "task", { parentId: "f1" })]));
    await renderFlow(b);

    selectItem("f1");
    expect(within(within(panel()).getByTestId("flow-item-description-f1")).getByText("wide").tagName).toBe("STRONG");
    selectItem("t1");
    expect(within(panel()).getByText("No description.")).toBeInTheDocument();
  });

  it("FLO-FR-09: an item is renamed in place, and two items may share a name", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    const { flows } = await renderFlow(b);

    fireEvent.doubleClick(screen.getByTestId("flow-item-name-t1"));
    const field = within(itemEl("t1")).getByRole("textbox", { name: "Item name" });
    await userEvent.clear(field);
    await userEvent.type(field, "T2{Enter}");
    expect(planOf(flows).items.find((i) => i.id === "t1")!.name).toBe("T2");
    expect(within(itemEl("t1")).queryByRole("textbox", { name: "Item name" })).toBeNull();
    expect(screen.getAllByText("T2")).toHaveLength(2);
  });

  it("FLO-FR-09, FLO-FR-21: a press captures no pointer, so the double-click reaches the name; a drag captures it once it moves", async () => {
    const proto = HTMLElement.prototype as { setPointerCapture?: (id: number) => void };
    const original = proto.setPointerCapture;
    const capture = vi.fn();
    proto.setPointerCapture = capture;
    try {
      await renderFlow(flowBackend(samplePlan(), sampleLayout()));
      // A real double-click is two presses and releases, then the dblclick.
      for (let i = 0; i < 2; i += 1) {
        fireEvent.pointerDown(grip("t1"), { pointerId: 1, buttons: 1, clientX: 10, clientY: 10 });
        fireEvent.pointerUp(grip("t1"), { pointerId: 1 });
      }
      expect(capture).not.toHaveBeenCalled();
      fireEvent.doubleClick(screen.getByTestId("flow-item-name-t1"));
      expect(within(itemEl("t1")).getByRole("textbox", { name: "Item name" })).toBeInTheDocument();
      fireEvent.keyDown(within(itemEl("t1")).getByRole("textbox", { name: "Item name" }), { key: "Escape" });

      fireEvent.pointerDown(grip("t2"), { pointerId: 2, buttons: 1, clientX: 10, clientY: 10 });
      expect(capture).not.toHaveBeenCalled();
      fireEvent.pointerMove(canvas(), { pointerId: 2, buttons: 1, clientX: 40, clientY: 30 });
      expect(capture).toHaveBeenCalledTimes(1);
      expect(capture).toHaveBeenCalledWith(2);
      fireEvent.pointerUp(canvas(), { pointerId: 2 });
    } finally {
      if (original) proto.setPointerCapture = original;
      else delete proto.setPointerCapture;
    }
  });

  it("FLO-FR-09: the panel's Rename turns a container's name into a field", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    await renderFlow(b);

    selectItem("f1");
    await userEvent.click(within(panel()).getByRole("button", { name: "Rename" }));
    expect(within(grip("f1")).getByRole("textbox", { name: "Item name" })).toHaveValue("F1");
  });

  it("FLO-FR-44: selecting an item opens its panel and changes no item's size", async () => {
    const b = flowBackend(samplePlan(), sampleLayout());
    const { flows } = await renderFlow(b);
    const before = itemEl("f1").getAttribute("style");

    selectItem("f1");
    expect(panel()).toBeInTheDocument();
    expect(itemEl("f1").getAttribute("style")).toBe(before);
    expect(itemEl("f1").style.width).toBe("420px");
    expect(itemEl("f1").style.height).toBe("300px");
  });
});

describe("a plan with relates edges", () => {
  it("FLO-FR-15: a relates edge and a blocks edge both render with their own type", async () => {
    const b = flowBackend(samplePlan([blocks("e1", "t1", "t2"), relates("e2", "t1", "x1")]), sampleLayout());
    await renderFlow(b);

    expect(screen.getByTestId("flow-edge-path-e1")).toHaveAttribute("data-type", "blocks");
    expect(screen.getByTestId("flow-edge-path-e2")).toHaveAttribute("data-type", "relates");
    expect(queryItem("e1")).toBeNull();
  });
});
