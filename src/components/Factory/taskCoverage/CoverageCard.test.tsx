/** The coverage card and the line of the Dashboard (`TCC-task-coverage-card.md`). */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));

import { resetLogBufferForTest } from "../../../logging";
import { coverageResult } from "../../../test/factoryFixtures";
import type { TaskCoverage } from "../../../types";
import { CoverageCard } from "./CoverageCard";
import { OldCoverageLine } from "./OldCoverageLine";

beforeEach(() => resetLogBufferForTest());
afterEach(cleanup);

const onCheck = vi.fn();
const show = (result: TaskCoverage | null | undefined, hasChangeRequests = true) =>
  render(<CoverageCard featureId="f1" result={result} hasChangeRequests={hasChangeRequests} agent="planner" onCheck={onCheck} />);
const card = () => screen.getByTestId("coverage-card");

describe("coverage card", () => {
  it("TCC-FR-FGIJ, TCC-FR-MCAW, TCC-FR-GLYR: with no result it says so and offers the check; with nothing to compare it does not show", async () => {
    show(null);
    expect(card()).toHaveTextContent("Not checked");
    await userEvent.click(screen.getByRole("button", { name: "Check with @planner…" }));
    expect(onCheck).toHaveBeenCalledTimes(1);
    cleanup();
    show(null, false);
    // TCC-FR-CAHA: before the first answer, nothing is said about the check.
    show(undefined);
    expect(screen.queryByTestId("coverage-card")).toBeNull();
  });

  it("TCC-FR-MXDP, TCC-FR-RBNZ, TCC-FR-VKMZ: the gaps show first; Show all adds the covered ones with their source and evidence", async () => {
    show(coverageResult());
    expect(within(card()).getByText("3 gaps")).toHaveClass("badge--warn");
    expect(card()).toHaveTextContent("1 of 4 requirements covered");
    expect(within(card()).getAllByRole("listitem").map((li) => li.textContent)).toEqual([
      "S1.2 a refund above the limit waitsnot covered",
      "AC1 the decision is recordedpartial: no time",
      " Works offlinenot covered",
    ]);
    expect(card()).toHaveTextContent("Serves no requirement: Rename the panel");
    expect(card()).toHaveTextContent("No change request to check: Tidy up");
    await userEvent.click(screen.getByRole("button", { name: "Show all" }));
    expect(within(card()).getAllByRole("listitem")[0]).toHaveTextContent("S1.1 a refund below the limitcoveredRefund API: “completes at once”");
    await userEvent.click(screen.getByRole("button", { name: "Show gaps only" }));
    expect(within(card()).getAllByRole("listitem")).toHaveLength(3);
  });

  it("TCC-FR-RBNZ: more than five gaps show the first five, and Show all shows each one", async () => {
    const other = Array.from({ length: 7 }, (_, i) => ({ text: `Gap ${i}`, state: "not_covered" as const, sources: [], evidence: "", missing: "" }));
    show(coverageResult({ requirements: [], other }));
    expect(within(card()).getAllByRole("listitem")).toHaveLength(5);
    expect(card()).toHaveTextContent("and 2 more gaps");
    await userEvent.click(screen.getByRole("button", { name: "Show all" }));
    expect(within(card()).getAllByRole("listitem")).toHaveLength(7);
    expect(card()).not.toHaveTextContent("more gaps");
  });

  it.each<[string, Partial<TaskCoverage>, string, string]>([
    ["enough", { status: "enough" }, "tasks are enough", "badge--ok"],
    ["one gap", { status: "gaps", other: [], requirements: coverageResult().requirements.slice(0, 2) }, "1 gap", "badge--warn"],
    ["cut", { status: "cut" }, "ticket is too long", "badge--warn"],
  ])("TCC-FR-MCAW: the badge of a result: %s", (_name, extra, words, tone) => {
    show(coverageResult(extra));
    expect(within(card()).getByText(words)).toHaveClass(tone);
  });

  it("TCC-FR-WGZE, TCC-FR-BSGM: an old result says why, and a ticket in free text is named as a fact and not as a fault", () => {
    const nothing = { id: "P1", kind: "part" as const, title: "Qualities", state: "asks_nothing" as const, sources: [], evidence: "", missing: "" };
    show(coverageResult({ old: true, requirements: [nothing] }));
    expect(within(card()).getByText("old")).toBeInTheDocument();
    expect(card()).toHaveTextContent("The ticket or a change request changed after this check.");
    expect(card()).toHaveTextContent("1 requirement found by the agent in the text.");
    expect(card()).toHaveTextContent("1 entry asks for nothing, as the agent read it.");
    expect(card()).toHaveTextContent("0 of 1 requirements covered");
    expect(within(card()).getAllByRole("listitem")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Check again with @planner…" })).toBeEnabled();
  });
});

describe("the line of the Dashboard", () => {
  const old = (featureId: string) => coverageResult({ featureId, old: true });
  const line = (results: TaskCoverage[], keep: (id: string) => boolean = () => true) => {
    const onOpen = vi.fn();
    render(<OldCoverageLine results={results} nameOf={(id) => `Feature ${id}`} keep={keep} onOpen={onOpen} />);
    return onOpen;
  };

  it("TCC-FR-PNFF: it names at most three features whose check is old, and a name opens its feature", async () => {
    const onOpen = line([coverageResult(), ...["a", "b", "c", "d"].map(old)]);
    expect(screen.getByTestId("coverage-old-line")).toHaveTextContent("Task coverage is old:Feature a,Feature b,Feature cand 1 more");
    await userEvent.click(screen.getByRole("button", { name: "Feature b" }));
    expect(onOpen).toHaveBeenCalledWith("b");
  });

  it("TCC-FR-PNFF, TCC-FR-BDGU: no line while no shown result is old", () => {
    line([coverageResult()]);
    line([old("a")], () => false);
    expect(screen.queryByTestId("coverage-old-line")).toBeNull();
  });
});
