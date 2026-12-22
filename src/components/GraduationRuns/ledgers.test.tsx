/**
 * The findings ledger and the conflicts ledger
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-KNAT through
 * RTL-FR-XUCR). The state rules are covered in
 * `../../state/graduation/findings.test.ts`.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { runConflicts, runFindings, type SpeakingSteps } from "../../state/graduation";
import { makeMergeRun, makeObservability, makeRun } from "../../test/graduationFixtures";
import { entry, finding, item, milestone, revised, steps } from "../../test/timelineFixtures";
import type { GraduationRun } from "../../types";
import type { FindingRecord } from "../../types/graduation";
import { ConflictsLedger } from "./conflictsLedger";
import { FindingsLedger } from "./findingsLedger";

afterEach(cleanup);

const silent: SpeakingSteps = { steps: null, live: true };
const withLedger = (findings: FindingRecord[]) => makeRun("r1", "working", { checkpoint: { findings } });

function ledger(run: GraduationRun, speaking = silent, onReveal: (one: unknown) => void = () => {}) {
  return render(<FindingsLedger findings={runFindings(run)} speaking={speaking} onReveal={onReveal} />);
}

describe("the findings ledger", () => {
  it("RTL-FR-KNAT, RTL-FR-UEBR: the newest review stands first, over one bar and one line of counts", () => {
    const { container } = ledger(
      withLedger([entry("R1.1", "resolved"), entry("R1.2"), entry("R2.1"), entry("R2.10")]),
      {
        live: true,
        steps: steps([milestone("M", "in_progress", item("Fix", "in_progress", "R2.1"))]),
      },
    );
    const region = screen.getByRole("region", { name: "Findings" });
    expect(region).toHaveTextContent("4 findings from 2 reviews");
    const lists = within(region).getAllByRole("list");
    expect(lists.map((list) => list.getAttribute("aria-labelledby"))).toHaveLength(2);
    expect(screen.getByRole("list", { name: "Pass 2 review" })).toBe(lists[0]);
    expect(within(lists[0]).getAllByRole("button").map((row) => row.dataset.testid)).toEqual([
      "run-finding-R2.1",
      "run-finding-R2.10",
    ]);
    expect(screen.getByTestId("run-findings-counts")).toHaveTextContent("1 verified · 1 fixing · 2 open");
    const shares = [...container.querySelectorAll<HTMLElement>(".run-ledger__bar > span")];
    expect(shares.map((part) => [part.dataset.state, part.style.flexGrow])).toEqual([
      ["verified", "1"],
      ["fixing", "1"],
      ["open", "2"],
    ]);
  });

  it("RTL-FR-GIHW: a run with no finding shows no ledger", () => {
    const { container } = ledger(withLedger([]));
    expect(container).toBeEmptyDOMElement();
  });

  it("RTL-FR-PVJR: a finding that a review left open says after how many reviews", () => {
    ledger(
      withLedger([
        entry("R1.1", "open", { unresolvedCount: 1 }),
        entry("R1.2", "open", { unresolvedCount: 2 }),
        entry("R1.3", "resolved", { unresolvedCount: 2 }),
        entry("R1.4", "advisory"),
      ]),
    );
    expect(screen.getByTestId("run-finding-R1.1")).toHaveTextContent("still open after 1 review");
    expect(screen.getByTestId("run-finding-R1.2")).toHaveTextContent("still open after 2 reviews");
    expect(screen.getByTestId("run-finding-R1.3")).not.toHaveTextContent("still open");
    expect(screen.getByTestId("run-finding-R1.3")).toHaveTextContent("verified");
    expect(screen.getByTestId("run-finding-R1.4")).toHaveTextContent("advisory");
  });

  it("RTL-FR-LILR: a row is a control whose name holds the whole description and the state", async () => {
    const onReveal = vi.fn();
    const long = "A token with no issue time still opens a session. ".repeat(6).trim();
    ledger(
      withLedger([entry("R1.1", "open", { finding: finding("R1.1", { description: long }), unresolvedCount: 1 })]),
      silent,
      onReveal,
    );
    const row = screen.getByRole("button", {
      name: `R1.1. ${long} open. still open after 1 review`,
    });
    await userEvent.click(row);
    expect(onReveal).toHaveBeenCalledWith(expect.objectContaining({ id: "R1.1", pass: 1 }));
  });

  it("RTL-FR-GHQZ: a run with no findings ledger says where each finding came from, and gives no state", () => {
    const { container } = ledger(
      makeRun("r1", "working", {
        observability: makeObservability({
          passes: [revised(1, [], { findings: [finding("", { id: null, description: "Old" })] })],
        }),
      }),
    );
    expect(screen.getByTestId("run-finding-R1.1")).toHaveTextContent("R1.1Oldraised in pass 1");
    expect(container.querySelector(".run-ledger__bar")).toBeNull();
    expect(screen.queryByTestId("run-findings-counts")).toBeNull();
  });

  it("RTL-FR-BJWX: what a review wrote is plain text", () => {
    const { container } = ledger(
      withLedger([entry("R1.1", "open", { finding: finding("R1.1", { description: "<b>x</b>" }) })]),
    );
    expect(screen.getByText("<b>x</b>")).toBeInTheDocument();
    expect(container.querySelector("b")).toBeNull();
  });
});

describe("the conflicts ledger", () => {
  const conflict = (path: string, baseChange = "updated", streamChange = "updated") => ({
    path,
    baseChange,
    streamChange,
  });
  const show = (run: GraduationRun, speaking = silent, reviewed = false) =>
    render(<ConflictsLedger run={run} conflicts={runConflicts(run, 1, speaking, reviewed)} />);

  it("RTL-FR-BOGV, RTL-FR-XUCR: each path has its ID, what each side did, and a state in words", () => {
    show(
      makeMergeRun("m1", "working", {
        merge: {
          changedPaths: ["a.ts", "b.ts", "c.ts"],
          conflicts: [conflict("a.ts", "deleted"), conflict("b.ts")],
        },
      }),
      { live: true, steps: steps([milestone("M", "in_progress", item("Join", "in_progress", "C1"))]) },
    );
    const region = screen.getByRole("region", { name: "Conflicts" });
    expect(region).toHaveTextContent("2 conflicts · 3 paths changed in all");
    expect(within(region).getAllByRole("listitem")).toHaveLength(2);
    expect(screen.getByTestId("run-conflict-C1")).toHaveTextContent(
      "C1a.tssettlingmain: deleted · stream: updated",
    );
    expect(screen.getByTestId("run-conflict-C2")).toHaveTextContent("unresolved");
    expect(region).toHaveTextContent("The agent reports these states until a review is ready.");
  });

  it("RTL-FR-BOGV: a pull run names its upstream as the other side", () => {
    show(
      makeMergeRun("m1", "working", {
        merge: {
          conflicts: [conflict("a.ts")],
          pull: { branch: "main", upstream: "origin/main", worktreePath: "/w", strategy: "merge" },
        },
      }),
    );
    expect(screen.getByTestId("run-conflict-C1")).toHaveTextContent("main: updated · origin/main: updated");
    expect(screen.getByTestId("run-conflicts-ledger")).toHaveTextContent("1 conflict ·");
  });

  it("RTL-FR-XUCR: after a ready review the states are the review's", () => {
    show(makeMergeRun("m1", "completed", { merge: { conflicts: [conflict("a.ts")] } }), silent, true);
    expect(screen.getByTestId("run-conflict-C1")).toHaveTextContent("reviewed");
    expect(screen.getByTestId("run-conflicts-ledger")).not.toHaveTextContent("The agent reports");
  });

  it("RTL-FR-BOGV: where Git settled every path, one line says so", () => {
    show(makeMergeRun("m1", "working", { merge: { changedPaths: ["a.ts"], conflicts: [] } }));
    expect(screen.queryByTestId("run-conflicts-ledger")).toBeNull();
    expect(screen.getByTestId("graduation-merge-changed")).toHaveTextContent(
      "Git settled every path. 1 path changed in all.",
    );
  });

  it("RTL-FR-BOGV: a run that is no merge run has no such ledger", () => {
    const { container } = show(makeRun("r1"));
    expect(container).toBeEmptyDOMElement();
  });
});
