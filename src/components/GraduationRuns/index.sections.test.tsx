/**
 * The Graduation runs section: what it reads and when, the rail and the run
 * region together, and the boundary between them
 * (`../../../specifications/ui/GRU-graduation-runs.md`,
 * `../../../specifications/ui/GRH-graduation-history.md`). The run region
 * alone is in `index.test.tsx`.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { graduationErrorMessage } from "../../state/graduation";
import { makeEscalation, makeQueue, makeRun } from "../../test/graduationFixtures";
import {
  backend,
  commands,
  fire,
  invoked,
  isListing,
  listened,
  open,
  openAll,
  resetRunsBackend,
} from "../../test/graduationRunsHarness";
import { pickSelector, selectorValue } from "../../test/selectors";
import { GraduationRuns } from ".";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

beforeEach(resetRunsBackend);
afterEach(() => {
  cleanup();
  // The drag test stubs a method on HTMLElement.prototype, which every later
  // test in this file would otherwise inherit.
  vi.restoreAllMocks();
});

describe("what the section reads, and when", () => {
  it("GRU-FR-ZVTC / GRD-FR-EFAU: a burst of events inside one window reads the listing once", async () => {
    vi.useFakeTimers();
    try {
      render(<GraduationRuns />);
      await vi.waitFor(() =>
        expect(commands()).toContain("list_graduation_queue"),
      );
      const before = commands().filter((c) => c === "list_graduation_queue").length;
      await fire("graduation-run-changed");
      await fire("graduation-run-changed");
      await fire("graduation-queue-changed");
      await vi.advanceTimersByTimeAsync(500);
      const after = commands().filter((c) => c === "list_graduation_queue").length;
      expect(after).toBe(before + 1);
    } finally {
      vi.useRealTimers();
    }
  });

  it("GRU-FR-ZVTC: a read that fails renders inline and clears on the next good read", async () => {
    backend.refusals = { list_graduation_queue: "project_not_open" };
    render(<GraduationRuns />);
    const alert = await screen.findByTestId("graduation-error");
    expect(alert).toHaveAttribute("role", "alert");
    backend.refusals = {};
    await fire("graduation-queue-changed");
    await waitFor(() => expect(screen.queryByTestId("graduation-error")).toBeNull());
  });

  it("GRU-FR-XQVG: a refused act renders against the run region, and the run is unchanged", async () => {
    await open();
    backend.refusals = { pause_graduation_run: "run_not_working" };
    await userEvent.click(
      await screen.findByRole("button", { name: "Pause “Run r1”" }),
    );
    const region = screen.getByRole("region", { name: "The selected run" });
    expect(await within(region).findByTestId("graduation-error")).toBeInTheDocument();
    expect(screen.getByTestId("graduation-state")).toHaveTextContent("Working");
  });

  it("GRU-FR-ZVTC: the row renders what the backend reports rather than what was attempted", async () => {
    await open();
    // The pause resolves, and the listing read back after it is what the state
    // is taken from — here a state the surface never attempted.
    backend.queue = makeQueue([
      makeRun("r1", "interrupted", {
        interruption: {
          reason: "author_pause",
          detail: "You paused it.",
          at: "2026-09-06T09:20:00Z",
        },
      }),
    ]);
    await userEvent.click(
      await screen.findByRole("button", { name: "Pause “Run r1”" }),
    );
    await waitFor(() =>
      expect(screen.getByTestId("graduation-state")).toHaveTextContent(
        "Interrupted",
      ),
    );
  });
});

describe("the rail and the region together", () => {
  const listedRows = () =>
    screen.getAllByTestId("graduation-row").map((row) => row.getAttribute("aria-label"));

  it("GRH-FR-WIMY / GRH-FR-KZTP / GRH-FR-DYNU: picking a position changes what the section lists", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "queued"),
      makeRun("r2", "working"),
      makeRun("r3", "completed"),
      makeRun("r4", "failed"),
      makeRun("r5", "completed", { archived: true }),
    ]);
    await open();
    // GRH-FR-KZTP: the resting position lists the queued run beside the
    // working one, and lists neither of the two that ended.
    await waitFor(() => expect(listedRows()).toEqual(["Run r1", "Run r2"]));

    await pickSelector("Run view", "completed");
    await waitFor(() => expect(listedRows()).toEqual(["Run r3"]));

    await pickSelector("Run view", "archived");
    await waitFor(() => expect(listedRows()).toEqual(["Run r5"]));

    await pickSelector("Run view", "all");
    await waitFor(() =>
      expect(listedRows()).toEqual([
        "Run r1",
        "Run r2",
        "Run r3",
        "Run r4",
        "Run r5",
      ]),
    );
  });

  it("GRH-FR-YMIM: a filed-away run holding a stream is in In-flight and in Archived", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "queued"),
      makeRun("r2", "working", { archived: true }),
    ]);
    await open();
    await waitFor(() => expect(listedRows()).toEqual(["Run r1", "Run r2"]));
    await pickSelector("Run view", "archived");
    await waitFor(() => expect(listedRows()).toEqual(["Run r2"]));
  });

  it("GRH-FR-WIMY / GRH-FR-WDSH: a project whose runs have all ended opens on an empty In-flight", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "completed"),
      makeRun("r2", "failed"),
    ]);
    await open();
    // GRH-FR-WDSH: the fallback selects the first row the filters admit, and
    // they admit none. Nothing is relaxed to reveal a run the author did not
    // ask for, so the rail states that the filter matches nothing.
    await waitFor(() =>
      expect(screen.getByText("No run matches this filter.")).toBeInTheDocument(),
    );
    expect(selectorValue("Run view")).toBe("in-flight");
    expect(screen.queryByTestId("graduation-row")).toBeNull();
    expect(document.querySelector('[aria-current="true"]')).toBeNull();
    expect(screen.queryByTestId("graduation-provenance")).toBeNull();
    // The author's own act reaches them.
    await pickSelector("Run view", "all");
    await waitFor(() => expect(listedRows()).toEqual(["Run r1", "Run r2"]));
  });

  it("GRU-FR-QYEE: discarding a run invokes the operation and says what was done", async () => {
    backend.queue = makeQueue([makeRun("r1", "failed")]);
    await openAll();
    const region = await screen.findByRole("region", { name: "The selected run" });
    await userEvent.click(
      within(region).getByRole("button", { name: "Discard run" }),
    );
    const confirm = await within(region).findByTestId("graduation-removal-confirm");
    await userEvent.click(within(confirm).getByRole("button", { name: "Discard run" }));
    await waitFor(() => expect(commands()).toContain("discard_graduation_run"));
    expect(screen.getByTestId("graduation-row-announcement")).toHaveTextContent(
      "Discarded the run.",
    );
  });

  it("GEA-FR-TEMG, GRU-FR-KQPE, GEA-FR-QULY: a refused answer set is one alert, inside the block, and it and the answer survive a switch to another run and back", async () => {
    backend.refusals.answer_graduation_escalation = "run_state_not_permitted";
    backend.queue = makeQueue([
      makeRun("r1", "awaiting_author", { escalation: makeEscalation() }),
      makeRun("r2", "working"),
    ]);
    await open();
    await userEvent.click(await screen.findByRole("radio", { name: "By segment" }));
    await userEvent.type(screen.getByTestId("discussion-questions-note"), "kept");
    await userEvent.click(screen.getByTestId("discussion-questions-submit"));

    const region = () => screen.getByRole("region", { name: "The selected run" });
    const alert = await within(screen.getByTestId("discussion-questions")).findByRole("alert");
    expect(alert).toHaveTextContent(graduationErrorMessage("run_state_not_permitted"));
    expect(within(region()).getAllByRole("alert")).toHaveLength(1);

    await userEvent.click(screen.getByRole("button", { name: "Run r2" }));
    await waitFor(() => expect(region()).toHaveAttribute("data-run", "r2"));
    await userEvent.click(screen.getByRole("button", { name: "Run r1" }));
    await waitFor(() => expect(region()).toHaveAttribute("data-run", "r1"));
    expect(within(screen.getByTestId("discussion-questions")).getByRole("alert")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "By segment" })).toBeChecked();
    expect(screen.getByTestId("discussion-questions-note")).toHaveValue("kept");
  });

  it("GEA-FR-QULY: an unsent answer survives a re-list of the queue", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "awaiting_author", { escalation: makeEscalation() }),
    ]);
    await open();
    await userEvent.click(
      await screen.findByRole("radio", { name: "Something else — I will say" }),
    );
    const field = screen.getByRole("textbox", {
      name: "Your own answer to question 1 of 1",
    });
    await userEvent.type(field, "By record, please");
    await fire("graduation-queue-changed");
    await waitFor(() => expect(commands().filter(isListing).length).toBe(2));
    expect(
      screen.getByRole("textbox", { name: "Your own answer to question 1 of 1" }),
    ).toHaveValue("By record, please");
  });

  it("GRU-FR-WDWB: a restart confirmation belongs to the run it was opened on", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "discarded"),
      makeRun("r2", "discarded"),
    ]);
    await openAll();
    await userEvent.click(await screen.findByTestId("graduation-restart"));
    expect(
      await screen.findByTestId("graduation-restart-confirm"),
    ).toBeInTheDocument();
    // The author moves to another discarded run without confirming. The
    // confirmation is the first run's, and it does not come with them.
    await userEvent.click(screen.getByRole("button", { name: "Run r2" }));
    await waitFor(() =>
      expect(screen.queryByTestId("graduation-restart-confirm")).toBeNull(),
    );
    expect(screen.getByTestId("graduation-restart")).toBeInTheDocument();
  });

  it("GEA-FR-BVMQ: the rest of the queue stays operable while an escalation stands", async () => {
    backend.queue = makeQueue([
      makeRun("r1", "awaiting_author", { escalation: makeEscalation() }),
      makeRun("r2", "working"),
    ]);
    await open();
    expect(await screen.findByTestId("graduation-escalation")).toBeInTheDocument();
    // No focus trap and no modal: the rail's own controls answer as they do in
    // every other state.
    await userEvent.click(screen.getByRole("button", { name: "Run r2" }));
    await waitFor(() =>
      expect(
        document.querySelector('[aria-current="true"]')?.getAttribute("aria-label"),
      ).toBe("Run r2"),
    );
    expect(screen.queryByTestId("graduation-escalation")).toBeNull();
  });
});

describe("the boundary between the two regions", () => {
  const divider = () => screen.getByTestId("graduation-divider");
  const section = () => screen.getByTestId("graduation-section");

  it("GRH-FR-MCHQ: it is a named separator carrying the width it stands at", async () => {
    await open();
    await waitFor(() => expect(divider()).toHaveAttribute("aria-valuenow", "20"));
    expect(divider()).toHaveAttribute("role", "separator");
    expect(divider()).toHaveAttribute("aria-orientation", "vertical");
    expect(divider()).toHaveAttribute("aria-label", "History width");
    expect(divider()).toHaveAttribute("aria-valuemin", "5");
    expect(divider()).toHaveAttribute("aria-valuemax", "30");
    expect(divider()).toHaveAttribute(
      "aria-valuetext",
      "History width 20 percent",
    );
  });

  it("GRH-FR-MCHQ: the rail opens at the stored width, brought inside its bounds", async () => {
    backend.railFraction = 0.9;
    await open();
    await waitFor(() => expect(divider()).toHaveAttribute("aria-valuenow", "30"));
    expect(section().style.getPropertyValue("--graduation-rail")).toBe("30%");
  });

  it("GRH-FR-OFHS: the width is set by keyboard alone, and what the author set is stored", async () => {
    await open();
    await waitFor(() => expect(divider()).toHaveAttribute("aria-valuenow", "20"));
    divider().focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(divider()).toHaveAttribute("aria-valuenow", "21");
    expect(section().style.getPropertyValue("--graduation-rail")).toBe("21%");
    await waitFor(() =>
      expect(invoked).toHaveBeenCalledWith(
        "save_app_preferences",
        expect.objectContaining({
          preferences: expect.objectContaining({
            graduationRailWidthFraction: expect.closeTo(0.21, 5),
          }),
        }),
      ),
    );
    await userEvent.keyboard("{Home}");
    expect(divider()).toHaveAttribute("aria-valuenow", "5");
    await userEvent.keyboard("{End}");
    expect(divider()).toHaveAttribute("aria-valuenow", "30");
  });

  it("GRH-FR-OFHS: a key the boundary does not answer to is left to the surface", async () => {
    await open();
    await waitFor(() => expect(divider()).toHaveAttribute("aria-valuenow", "20"));
    divider().focus();
    await userEvent.keyboard("{ArrowUp}");
    expect(divider()).toHaveAttribute("aria-valuenow", "20");
    expect(commands()).not.toContain("save_app_preferences");
  });

  it("GRH-FR-MCHQ: a drag costs one write rather than one per frame", async () => {
    await open();
    await waitFor(() => expect(divider()).toHaveAttribute("aria-valuenow", "20"));
    // jsdom lays nothing out, so every box is told what it is.
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({
      left: 0,
      width: 1000,
      top: 0,
      right: 1000,
      bottom: 100,
      height: 100,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    } as DOMRect);
    const target = divider();
    const move = (clientX: number) =>
      target.dispatchEvent(
        Object.assign(new Event("pointermove", { bubbles: true }), {
          clientX,
          pointerId: 1,
        }),
      );
    target.dispatchEvent(
      Object.assign(new Event("pointerdown", { bubbles: true }), {
        clientX: 200,
        pointerId: 1,
      }),
    );
    for (const x of [210, 220, 230, 240, 250]) move(x);
    target.dispatchEvent(
      Object.assign(new Event("pointerup", { bubbles: true }), {
        clientX: 250,
        pointerId: 1,
      }),
    );
    await waitFor(() =>
      expect(commands().filter((c) => c === "save_app_preferences")).toHaveLength(1),
    );
    expect(section().style.getPropertyValue("--graduation-rail")).toBe("25%");
  });

  it("GRH-FR-MCHQ: a move with no gesture under way, and a cancelled one, write nothing", async () => {
    await open();
    await waitFor(() => expect(divider()).toHaveAttribute("aria-valuenow", "20"));
    const target = divider();
    target.dispatchEvent(
      Object.assign(new Event("pointermove", { bubbles: true }), {
        clientX: 400,
        pointerId: 1,
      }),
    );
    expect(divider()).toHaveAttribute("aria-valuenow", "20");
    target.dispatchEvent(
      Object.assign(new Event("pointerdown", { bubbles: true }), {
        clientX: 200,
        pointerId: 1,
      }),
    );
    target.dispatchEvent(new Event("pointercancel", { bubbles: true }));
    expect(commands()).not.toContain("save_app_preferences");
  });
});
