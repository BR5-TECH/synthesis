/**
 * The No date track and the blocked marks of the Delivery widget
 * (`../../specifications/ui/DSH-dashboard.md` DSH-FR-NZXN, DSH-FR-HVOQ,
 * DSH-FR-NNWM, DSH-FR-OUPX). The widget renders a state it is given, so these
 * tests render it alone, with no backend.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { DeliveryWidget } from "./DashboardDelivery";
import { blocksFor, decl, sheet } from "../test/cssRules";
import { resetLogBufferForTest } from "../logging";
import type { DeliveryMilestone, DeliveryMilestones } from "../types";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string) =>
    cmd === "append_log_records" ? Promise.resolve() : Promise.reject(new Error(`unexpected ${cmd}`)),
}));

function milestone(itemId: string, due: string | null, extra: Partial<DeliveryMilestone> = {}): DeliveryMilestone {
  return {
    itemId,
    name: itemId.toUpperCase(),
    due,
    state: "not_started",
    leafCounts: { notStarted: 1, drafting: 0, inProgress: 0, done: 0, dropped: 0 },
    blockedLeaves: 0,
    current: false,
    ...extra,
  };
}

/** The dateless plan of the second wireframe in DSH-dashboard.md. */
const DATELESS: DeliveryMilestone[] = [
  milestone("m0", null, {
    state: "done",
    leafCounts: { notStarted: 0, drafting: 0, inProgress: 0, done: 4, dropped: 0 },
  }),
  milestone("m1", null, {
    state: "in_progress",
    leafCounts: { notStarted: 3, drafting: 0, inProgress: 0, done: 1, dropped: 0 },
    blockedLeaves: 3,
    current: true,
  }),
  milestone("m2", null),
  milestone("m3", null),
];

function renderWidget(milestones: DeliveryMilestone[]) {
  const data: DeliveryMilestones = {
    source: { kind: "file", flowId: "plans/workforce.flow", path: "plans/workforce.flow" },
    planName: "Workforce",
    milestones,
    readAt: null,
    stale: false,
  };
  const onShow = vi.fn<(itemId: string | null) => void>();
  render(
    <DeliveryWidget
      state={{ data, error: null, loading: false, stale: false }}
      today="2026-11-16"
      onShow={onShow}
    />,
  );
  return { onShow };
}

function renderSelecting(milestones: DeliveryMilestone[]) {
  const data: DeliveryMilestones = {
    source: { kind: "file", flowId: "plans/workforce.flow", path: "plans/workforce.flow" },
    planName: "Workforce",
    milestones,
    readAt: null,
    stale: false,
  };
  const onShow = vi.fn<(itemId: string | null) => void>();
  const onSelect = vi.fn<(itemId: string) => void>();
  render(
    <DeliveryWidget
      state={{ data, error: null, loading: false, stale: false }}
      today="2026-11-16"
      onShow={onShow}
      onSelect={onSelect}
    />,
  );
  return { onShow, onSelect };
}

/** One card on the axis and one in the No date track. */
const MIXED: DeliveryMilestone[] = [
  milestone("ma", "2026-12-01"),
  milestone("mb", "2027-01-15"),
  milestone("mc", null),
  milestone("md", null),
];

beforeEach(() => resetLogBufferForTest());
afterEach(cleanup);

describe("a plan with no dated milestone (DSH-FR-NZXN, DSH-FR-HVOQ)", () => {
  it("DSH-FR-NZXN: no axis and no Today line where no milestone has a due date", () => {
    renderWidget(DATELESS);
    expect(screen.queryByTestId("delivery-scroller")).toBeNull();
    expect(screen.queryByTestId("delivery-today")).toBeNull();
    expect(screen.queryByText("today")).toBeNull();
  });

  it("DSH-FR-HVOQ, DSH-FR-XEPT: the track is the whole content, in plan order, with no No date label", () => {
    renderWidget(DATELESS);
    const track = screen.getByTestId("delivery-no-date");
    expect(within(track).queryByText("No date")).toBeNull();
    // DSH-FR-DNIU: the steps sit in runs of one release, so the steps are read by class.
    const steps = [...track.querySelectorAll<HTMLElement>(".dash-delivery__step")];
    expect(steps.map((s) => within(s).getByTestId(/^delivery-milestone-/).dataset.testid)).toEqual([
      "delivery-milestone-m0",
      "delivery-milestone-m1",
      "delivery-milestone-m2",
      "delivery-milestone-m3",
    ]);
  });

  it("DSH-FR-HVOQ, DSH-FR-DFDW: a milestone of the track opens it in the Map", async () => {
    const { onShow } = renderWidget(DATELESS);
    await userEvent.click(screen.getByTestId("delivery-milestone-m2"));
    expect(onShow).toHaveBeenCalledWith("m2");
  });

  it("DSH-FR-HVOQ: the first scroll of the track shows the current milestone", () => {
    // The current card sits 400px into the track on the screen; its own
    // offset parent is its step, so only the screen rectangles tell.
    const rect = vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const left = (this as HTMLElement).dataset?.current === "true" ? 450 : 50;
      return { left, x: left, top: 0, y: 0, right: left, bottom: 0, width: 0, height: 0, toJSON: () => ({}) };
    });
    const client = vi.spyOn(Element.prototype, "clientWidth", "get").mockReturnValue(300);
    const scroll = vi.spyOn(Element.prototype, "scrollWidth", "get").mockReturnValue(900);
    try {
      renderWidget(DATELESS);
      expect(screen.getByTestId("delivery-no-date-scroller").scrollLeft).toBe(300);
    } finally {
      rect.mockRestore();
      client.mockRestore();
      scroll.mockRestore();
    }
  });

  it("DSH-FR-HVOQ: under an axis the track carries the No date label", () => {
    renderWidget([milestone("ma", "2026-12-01"), milestone("mb", null)]);
    expect(screen.getByTestId("delivery-scroller")).toBeInTheDocument();
    const track = screen.getByTestId("delivery-no-date");
    expect(within(track).getByText("No date")).toBeInTheDocument();
    expect(within(track).getByTestId("delivery-milestone-mb")).toBeInTheDocument();
  });
});

describe("the map control of a card (DSH-FR-XEPT, DSH-FR-MFWR, DSH-FR-LYQP)", () => {
  const CONTROL = "Open in delivery map";

  it("DSH-FR-XEPT, DSH-FR-MFWR: each card, on the axis and in the No date track, has one control named Open in delivery map", () => {
    renderSelecting(MIXED);
    expect(screen.getAllByRole("button", { name: CONTROL })).toHaveLength(MIXED.length);
    for (const m of MIXED) {
      const control = screen.getByTestId(`delivery-map-${m.itemId}`);
      expect(control).toHaveAccessibleName(CONTROL);
      const card = screen.getByTestId(`delivery-milestone-${m.itemId}`);
      // DSH-FR-XEPT: the card button and the control are siblings, and one wrapper holds both.
      expect(card.contains(control)).toBe(false);
      expect(control.parentElement?.parentElement).toBe(card.parentElement);
      expect(within(card.parentElement as HTMLElement).getAllByRole("button")).toHaveLength(2);
    }
    expect(within(screen.getByTestId("delivery-scroller")).getAllByRole("button", { name: CONTROL })).toHaveLength(2);
    expect(within(screen.getByTestId("delivery-no-date")).getAllByRole("button", { name: CONTROL })).toHaveLength(2);
  });

  it("DSH-FR-XEPT, DSH-FR-LYQP: the card button keeps its name, state, and test id, and the control adds no text to it", () => {
    renderSelecting(MIXED);
    const card = screen.getByTestId("delivery-milestone-mc");
    expect(card).toHaveClass("dash-delivery__milestone");
    expect(card).toHaveAttribute("aria-pressed", "false");
    expect(card).toHaveTextContent("MC");
    expect(card).not.toHaveTextContent(CONTROL);
  });

  it.each([
    ["on the axis", "ma"],
    ["in the No date track", "mc"],
  ])("DSH-FR-MFWR, DSH-FR-DFDW: the control of a card %s opens that milestone in the map and does not select it", async (_where, id) => {
    const { onShow, onSelect } = renderSelecting(MIXED);
    await userEvent.click(screen.getByTestId(`delivery-map-${id}`));
    expect(onShow).toHaveBeenCalledTimes(1);
    expect(onShow).toHaveBeenCalledWith(id);
    expect(onSelect).not.toHaveBeenCalled();
  });

  it.each([
    ["on the axis", "mb"],
    ["in the No date track", "md"],
  ])("DSH-FR-DFDW, DSH-FR-MFWR: the card %s still selects its milestone and does not open the map", async (_where, id) => {
    const { onShow, onSelect } = renderSelecting(MIXED);
    await userEvent.click(screen.getByTestId(`delivery-milestone-${id}`));
    expect(onSelect).toHaveBeenCalledTimes(1);
    expect(onSelect).toHaveBeenCalledWith(id);
    expect(onShow).not.toHaveBeenCalled();
  });

  it("DSH-FR-XEPT: the keyboard reaches each control right after its card, in the tab order", async () => {
    renderSelecting([milestone("ma", "2026-12-01"), milestone("mc", null)]);
    const order: string[] = [];
    for (let i = 0; i < 5; i += 1) {
      await userEvent.tab();
      order.push((document.activeElement as HTMLElement).dataset.testid ?? (document.activeElement?.textContent ?? ""));
    }
    expect(order).toEqual([
      "Open in Map",
      "delivery-milestone-ma",
      "delivery-map-ma",
      "delivery-milestone-mc",
      "delivery-map-mc",
    ]);
  });

  it("DSH-FR-MFWR: the control keeps no tabindex of -1, so it stays in the tab order", () => {
    renderSelecting(MIXED);
    for (const m of MIXED) {
      expect(screen.getByTestId(`delivery-map-${m.itemId}`)).not.toHaveAttribute("tabindex");
      expect(screen.getByTestId(`delivery-map-${m.itemId}`)).toHaveAttribute("type", "button");
    }
  });

  it("DSH-FR-MFWR: the control carries the tooltip with the same words as its accessible name", () => {
    renderSelecting(MIXED);
    for (const m of MIXED) {
      const control = screen.getByTestId(`delivery-map-${m.itemId}`);
      expect(control).toHaveAttribute("title", CONTROL);
      expect(control).toHaveAccessibleName(CONTROL);
    }
  });

  it("DSH-FR-MFWR: Enter on the focused control opens the map and does not select", async () => {
    const { onShow, onSelect } = renderSelecting(MIXED);
    act(() => screen.getByTestId("delivery-map-mc").focus());
    await userEvent.keyboard("{Enter}");
    expect(onShow).toHaveBeenCalledWith("mc");
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("DSH-FR-MFWR: with no select handler the control still opens its own milestone and the card opens it too", async () => {
    const { onShow } = renderWidget(MIXED);
    await userEvent.click(screen.getByTestId("delivery-map-mb"));
    expect(onShow).toHaveBeenCalledTimes(1);
    expect(onShow).toHaveBeenLastCalledWith("mb");
  });
});

describe("blocked work items (DSH-FR-NNWM, DSH-FR-OUPX)", () => {
  it("DSH-FR-NNWM: a dated milestone on the axis also shows its blocked mark", () => {
    renderWidget([milestone("ma", "2026-12-01", { blockedLeaves: 1 })]);
    expect(within(screen.getByTestId("delivery-scroller")).getByTestId("delivery-blocked-ma")).toBeInTheDocument();
  });

  it("DSH-FR-NNWM, DSH-FR-BBRC: the current milestone says its blocked work once, in its counts line", () => {
    renderWidget(DATELESS);
    expect(screen.queryByTestId("delivery-blocked-m1")).toBeNull();
    expect(within(screen.getByTestId("delivery-milestone-m1")).getByText(/0\sin\sprogress · 3\sblocked/)).toBeInTheDocument();
  });

  it("DSH-FR-NNWM: a milestone with a blocked work item shows ⊘ N blocked; one without shows no mark", () => {
    renderWidget([
      milestone("m1", null, { blockedLeaves: 2 }),
      milestone("m2", null),
    ]);
    expect(screen.getByTestId("delivery-blocked-m1")).toHaveTextContent(/^⊘\s2\sblocked$/);
    expect(screen.queryByTestId("delivery-blocked-m2")).toBeNull();
  });

  it("DSH-FR-OUPX: the count line ends in the sum of the blocked work items", () => {
    renderWidget(DATELESS);
    expect(screen.getByText("1 of 4 milestones done · 3 blocked")).toBeInTheDocument();
  });
});

describe("the track in the stylesheet (DSH-FR-HVOQ)", () => {
  const css = sheet("kit.css");
  it("DSH-FR-HVOQ: the track is one horizontal row that scrolls, not a column", () => {
    const [steps] = blocksFor(css, ".dash-delivery__steps");
    expect(decl(steps, "display")).toBe("flex");
    expect(decl(steps, "flex-direction")).toBeNull();
    const [scroller] = blocksFor(css, ".dash-delivery__track-scroller");
    expect(decl(scroller, "overflow-x")).toBe("auto");
  });

  it("DSH-FR-HVOQ: the widget's row grows to hold the axis and the track; its body never shrinks under them", () => {
    const [widget] = blocksFor(css, ".dash-delivery");
    expect(decl(widget, "min-height")).toBe("max-content");
    const [body] = blocksFor(css, ".dash-delivery__body");
    expect(decl(body, "flex")).toBe("none");
  });
});
