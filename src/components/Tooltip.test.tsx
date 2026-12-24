import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { Tooltip, TOOLTIP_DELAY_MS } from "./Tooltip";

// SNV-shell-navigation.md SNV-FR-49: the activity bar's tooltips. Hover after a
// short delay, keyboard focus immediately, dismissed on leave / blur / Escape /
// activation, and placed on the strip's inner side.

function renderToggle(side: "left" | "right" = "left", label = "Notes") {
  return render(
    <Tooltip label={label} side={side}>
      {(aria) => (
        <button type="button" {...aria}>
          icon
        </button>
      )}
    </Tooltip>,
  );
}

describe("Tooltip (SNV-FR-49)", () => {
  // Real timers for the cases that do not depend on the delay itself.
  afterEach(cleanup);

  it("gives the control its accessible name without any hovering", () => {
    renderToggle();
    expect(screen.getByRole("button", { name: "Notes" })).toBeInTheDocument();
    expect(screen.queryByRole("tooltip")).toBeNull();
  });

  it("appears immediately on keyboard focus and clears on blur", async () => {
    renderToggle();
    const button = screen.getByRole("button", { name: "Notes" });

    button.focus();
    expect(await screen.findByRole("tooltip")).toHaveTextContent("Notes");
    // While it is up the control points at it, so a screen reader reads both.
    expect(button).toHaveAttribute(
      "aria-describedby",
      screen.getByRole("tooltip").id,
    );

    button.blur();
    await waitFor(() => expect(screen.queryByRole("tooltip")).toBeNull());
  });

  it("WSS-FR-LRFG: a floating bubble takes window coordinates under its control, follows a scroll, and goes while the control is scrolled out of its region", () => {
    render(
      <div data-testid="region" style={{ overflowY: "auto" }}>
        <Tooltip label="Update stream" side="below" floating>
          {(aria) => <button type="button" {...aria} />}
        </Tooltip>
      </div>,
    );
    const region = screen.getByTestId("region");
    const button = screen.getByRole("button", { name: "Update stream" });
    let bottom = 40;
    const box = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect");
    box.mockImplementation(function (this: HTMLElement) {
      const edges = this === region ? { top: 0, bottom: 100 } : { top: bottom - 20, bottom };
      return { ...edges, right: -20 } as DOMRect;
    });
    try {
      act(() => button.focus());
      // jsdom gives the document no width, so the trailing offset is `-right`.
      expect(screen.getByRole("tooltip")).toHaveStyle({ top: "46px", right: "20px" });
      for (const [moved, top] of [[30, "36px"], [-20, null], [30, "36px"], [160, null]] as const) {
        bottom = moved;
        fireEvent.scroll(region);
        if (top === null) expect(screen.queryByRole("tooltip")).toBeNull();
        else expect(screen.getByRole("tooltip")).toHaveStyle({ top });
      }
    } finally {
      box.mockRestore();
    }
  });

  it("is dismissed by Escape", async () => {
    renderToggle();
    screen.getByRole("button", { name: "Notes" }).focus();
    await screen.findByRole("tooltip");

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("tooltip")).toBeNull());
  });

  it("is dismissed by activating the control", async () => {
    // The panel the label describes has just moved, so the label is stale.
    renderToggle();
    await userEvent.click(screen.getByRole("button", { name: "Notes" }));
    expect(screen.queryByRole("tooltip")).toBeNull();
  });

  it("faces inward from whichever edge the strip is on (SNV-FR-49 / SNV-FR-06)", async () => {
    // A left-hand strip puts the bubble to its right; a right-hand strip to its
    // left, so it never overhangs the window edge.
    renderToggle("left");
    screen.getByRole("button", { name: "Notes" }).focus();
    expect(await screen.findByRole("tooltip")).toHaveAttribute(
      "data-side",
      "left",
    );

    cleanup();
    renderToggle("right");
    screen.getByRole("button", { name: "Notes" }).focus();
    expect(await screen.findByRole("tooltip")).toHaveAttribute(
      "data-side",
      "right",
    );
  });
});

describe("Tooltip hover delay (SNV-FR-49)", () => {
  // `fireEvent` rather than `userEvent` here: userEvent drives its own timers,
  // which deadlock against fake ones, and the delay is exactly what these two
  // are about.
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("waits out the delay before showing, so a sweep across the strip flashes nothing", () => {
    renderToggle();
    const anchor = document.querySelector(".tooltip-anchor") as HTMLElement;

    fireEvent.pointerEnter(anchor);
    expect(screen.queryByRole("tooltip")).toBeNull();

    // Just short of the delay: still nothing.
    act(() => void vi.advanceTimersByTime(TOOLTIP_DELAY_MS - 1));
    expect(screen.queryByRole("tooltip")).toBeNull();

    act(() => void vi.advanceTimersByTime(1));
    expect(screen.getByRole("tooltip")).toHaveTextContent("Notes");
  });

  it("closes again when the pointer leaves after it has appeared", () => {
    // Distinct from the case below: there the bubble never opened, so the
    // leave handler had nothing to close and could be missing entirely.
    renderToggle();
    const anchor = document.querySelector(".tooltip-anchor") as HTMLElement;

    fireEvent.pointerEnter(anchor);
    act(() => void vi.advanceTimersByTime(TOOLTIP_DELAY_MS));
    expect(screen.getByRole("tooltip")).toBeInTheDocument();

    fireEvent.pointerLeave(anchor);
    expect(screen.queryByRole("tooltip")).toBeNull();
  });

  it("shows nothing when the pointer leaves before the delay elapses", () => {
    renderToggle();
    const anchor = document.querySelector(".tooltip-anchor") as HTMLElement;

    fireEvent.pointerEnter(anchor);
    act(() => void vi.advanceTimersByTime(TOOLTIP_DELAY_MS / 2));
    fireEvent.pointerLeave(anchor);
    act(() => void vi.advanceTimersByTime(5000));

    expect(screen.queryByRole("tooltip")).toBeNull();
  });
});

describe("Tooltip below a header control (DDS-FR-WRNB)", () => {
  afterEach(cleanup);

  it("DDS-FR-WRNB: opens below with rich content, and keeps the label as the name", async () => {
    render(
      <Tooltip label="Context use" side="below" content={<span>Split rows</span>}>
        {(aria) => (
          <span tabIndex={0} role="img" {...aria}>
            42%
          </span>
        )}
      </Tooltip>,
    );
    const control = screen.getByRole("img", { name: "Context use" });
    act(() => control.focus());
    const tip = await screen.findByRole("tooltip");
    expect(tip).toHaveTextContent("Split rows");
    expect(tip).not.toHaveTextContent("Context use");
    expect(tip).toHaveAttribute("data-side", "below");
  });

  it("DDS-FR-WRNB: stays closed while `blocked` answers true, and opens once it answers false", () => {
    let blocked = true;
    const asked = vi.fn((anchor: HTMLElement) => anchor.classList.contains("tooltip-anchor") && blocked);
    render(
      <Tooltip label="Context use" side="below" blocked={asked}>
        {(aria) => (
          <span tabIndex={0} role="img" {...aria}>
            42%
          </span>
        )}
      </Tooltip>,
    );
    const control = screen.getByRole("img", { name: "Context use" });
    act(() => control.focus());
    expect(asked).toHaveBeenCalled();
    expect(screen.queryByRole("tooltip")).toBeNull();
    act(() => control.blur());
    blocked = false;
    act(() => control.focus());
    expect(screen.getByRole("tooltip")).toBeInTheDocument();
  });
});

