/**
 * The review of a pass, as the timeline shows it
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-UUFI through
 * RTL-FR-MHOG).
 */
import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";

import { passViews, type TurnSteps } from "../../state/graduation";
import {
  makeEscalation,
  makeObservability,
  makePass,
  makeRun,
  type RunOverrides,
} from "../../test/graduationFixtures";
import { SINCE, entry, finding, item, milestone, revised, steps } from "../../test/timelineFixtures";
import type { GraduationRun, GraduationRunState } from "../../types";
import type { PassRecord } from "../../types/graduationObservability";
import { ReviewBody, type ReviewBodyProps } from "./timelineReview";

afterEach(cleanup);

function runAt(
  state: GraduationRunState,
  pass: PassRecord = makePass(),
  over: RunOverrides = {},
): GraduationRun {
  const { checkpoint, ...rest } = over;
  return makeRun("r1", state, {
    observability: makeObservability({
      currentStage: state === "working" ? "working" : "review",
      passes: [pass],
    }),
    checkpoint: { pass: pass.pass, passFloor: 1, passLimit: 3, ...checkpoint },
    ...rest,
  });
}

function review(run: GraduationRun, read: TurnSteps | null = null, over: Partial<ReviewBodyProps> = {}) {
  const views = passViews(run);
  return render(
    <ReviewBody
      run={run}
      view={views[views.length - 1]}
      steps={read}
      nowMs={Date.parse(SINCE)}
      {...over}
    />,
  );
}

const open = { checkpoint: { findings: [entry("R1.1"), entry("R1.2"), entry("R1.10")] } };
const rows = () =>
  screen.queryAllByTestId("run-timeline-recheck").map((row) => [
    row.querySelector(".t-meta")?.textContent,
    row.querySelector(".run-tl__step-meta")?.textContent ?? null,
  ]);

describe("a review that has not started, or gave no verdict", () => {
  it("RTL-FR-UUFI: it states how many open findings it re-checks, and then the rest", () => {
    const words = (findings: ReturnType<typeof entry>[]) => {
      const { container, unmount } = review(runAt("working", makePass(), { checkpoint: { findings } }));
      const text = container.textContent;
      unmount();
      return text;
    };
    expect(words([])).toBe("Reads all of the work.");
    expect(words([entry("R1.1"), entry("R1.2", "resolved")])).toBe(
      "Re-checks 1 open finding, then the rest of the work.",
    );
    expect(words([entry("R1.1"), entry("R1.2")])).toBe(
      "Re-checks 2 open findings, then the rest of the work.",
    );
  });

  it("RTL-FR-UUFI: one that stopped says that it gave no verdict, and one that asks says nothing of a verdict", () => {
    const { container, unmount } = review(runAt("interrupted"));
    expect(container).toHaveTextContent(/^The review gave no verdict\.$/);
    unmount();
    const asks = runAt("awaiting_author", makePass(), {
      escalation: makeEscalation({ origin: "review" }),
    });
    expect(review(asks).container).toHaveTextContent(/^$/);
  });
});

describe("a review that works", () => {
  const read = steps([
    milestone(
      "Re-check",
      "in_progress",
      item("Look at R1.1", "done", "R1.1"),
      item("Look at R1.2", "in_progress", "R1.2"),
      item("Look at R1.10", "pending", "R1.10"),
    ),
    milestone("Read the rest", "pending"),
  ]);

  it("RTL-FR-OSCH: each open finding has one row with how far the reviewer is, and no result", () => {
    const { container } = review(runAt("reviewing", makePass(), open), read);
    expect(rows()).toEqual([
      ["R1.1", "checked"],
      ["R1.2", "checking"],
      ["R1.10", "waiting"],
    ]);
    expect(screen.getByRole("list", { name: "Re-check of the open findings" })).toBeInTheDocument();
    expect(container).not.toHaveTextContent(/resolved|verified/);
  });

  it("RTL-FR-OSCH: before the first steps each row waits", () => {
    review(runAt("reviewing", makePass(), open));
    expect(rows().map(([, state]) => state)).toEqual(["waiting", "waiting", "waiting"]);
  });

  it("RTL-FR-HPTU: the other steps of the turn stand under the rows, each once", () => {
    const mixed = steps([
      milestone("Re-check", "in_progress", item("Look at R1.1", "done", "R1.1"), item("Read the log", "pending")),
      // A conflict and a finding that is not open have no row of their own.
      milestone("Look at the merge", "pending", item("Compare both sides", "pending", "C1")),
      milestone("Only rows", "pending", item("Look at R1.2", "pending", "R1.2")),
      milestone("Read the rest", "pending"),
    ]);
    review(runAt("reviewing", makePass(), open), mixed);
    const list = screen.getByRole("list", { name: "Steps of the review of pass 1" });
    expect(
      within(list).getAllByTestId("run-timeline-milestone").map((row) => row.querySelector(".run-tl__step-title")?.textContent),
    ).toEqual(["Re-check", "Look at the merge", "Read the rest"]);
    expect(within(list).getAllByTestId("run-timeline-item")).toHaveLength(2);
    expect(list).not.toHaveTextContent("Look at R1.1");
  });

  it("RTL-FR-HPTU: a box says that the verdict is pending, and what each verdict leads to", () => {
    const pending = (over: RunOverrides) => {
      const { unmount } = review(runAt("reviewing", makePass(), over));
      const text = screen.getByTestId("run-timeline-verdict-pending").textContent;
      unmount();
      return text;
    };
    expect(pending({})).toBe(
      "Verdict pendingIf the review finds the work ready, the run ends. If it asks for a revision, the open findings go to pass 2. New findings show when the verdict is recorded.",
    );
    expect(pending({ checkpoint: { passLimit: 1 } })).toContain("If it asks again, the run comes to you.");
    expect(pending({ proof: { state: "pending" } as never })).toContain("the proof of delivery is next.");
  });

  it("RTL-FR-HPTU: a finding of a verdict that is not recorded does not show", () => {
    review(runAt("reviewing", makePass({ findings: [finding("R1.1")] })));
    expect(screen.queryByTestId("graduation-finding")).toBeNull();
  });

  it("RTL-FR-ZMDL: a protocol agent reports no live steps, so its rows have no state", () => {
    const run = runAt("reviewing", makePass(), {
      ...open,
      liveTurn: { backend: { kind: "protocol" } } as never,
    });
    const { container } = review(run);
    expect(rows().map(([, state]) => state)).toEqual([null, null, null]);
    expect(container).toHaveTextContent("This agent reports no live steps.");
  });

  it("RTL-FR-BEPU: the now line stands once: at the re-check, else at the active step, else under the phase", () => {
    const line = <p data-testid="now">Reading</p>;
    const host = (held: TurnSteps | null) => {
      const { unmount } = review(runAt("reviewing", makePass(), open), held, { nowLine: line });
      const now = screen.getAllByTestId("now");
      const place = now[0].closest("li")?.textContent ?? "phase";
      unmount();
      return [now.length, place];
    };
    expect(host(read)).toEqual([1, "R1.2Finding R1.2checkingReading"]);
    expect(host(steps([milestone("Read the rest", "in_progress")]))[1]).toMatch(/^active: Read the rest/);
    expect(host(null)).toEqual([1, "phase"]);
  });
});

describe("a review with a verdict", () => {
  it("RTL-FR-QPWG: the reason is closed at first, and each re-check has its result and its note", () => {
    const pass = revised(2, ["R2.1"], {
      rationale: "The lock is <b>slow</b>.",
      priorFindings: [
        { id: "R1.1", status: "unresolved", note: "It <i>still</i> sleeps." },
        { id: "R1.2", status: "resolved", note: "Not shown." },
      ],
    });
    const { container } = review(
      runAt("awaiting_author", pass, {
        checkpoint: { findings: [entry("R1.1"), entry("R1.2", "resolved"), entry("R2.1")] },
      }),
    );
    const reason = screen.getByTestId("run-timeline-rationale") as HTMLDetailsElement;
    expect(reason.open).toBe(false);
    expect(reason).toHaveTextContent("Why the review asked for a revisionThe lock is <b>slow</b>.");
    expect(container.querySelector("b, i")).toBeNull();
    expect(rows()).toEqual([
      ["R1.1", "still open"],
      ["R1.2", "resolved"],
    ]);
    expect(container).toHaveTextContent("It <i>still</i> sleeps.");
    expect(container).not.toHaveTextContent("Not shown.");
    expect(screen.getAllByTestId("graduation-finding")).toHaveLength(1);
  });

  it("RTL-FR-QPWG: a ready review and an advisory one say why the work is ready", () => {
    for (const over of [{ verdict: "ready" }, { verdict: "revise", advisory: true }] as const) {
      const { unmount } = review(
        runAt("completed", makePass({ status: "passed", rationale: "Good.", ...over })),
      );
      expect(screen.getByText("Why the review found the work ready")).toBeInTheDocument();
      unmount();
    }
  });

  it("RTL-FR-OZRE, RTL-FR-BJWX: a card has the ID, the text, the severity, the first path and the correction", () => {
    const pass = revised(1, [], {
      findings: [
        finding("R1.1", {
          severity: "critical",
          kind: "plan",
          description: "The plan names <i>no</i> lock.",
          affectedFiles: ["src/a.ts", "src/b.ts", "src/c.ts"],
          correction: "Add <i>it</i>.\nThen test.",
        }),
        finding("R1.2", { affectedFiles: [] }),
      ],
    });
    const { container } = review(runAt("awaiting_author", pass));
    const [first, second] = screen.getAllByTestId("graduation-finding");
    expect(first).toHaveTextContent("R1.1The plan names <i>no</i> lock.Criticalabout the plansrc/a.ts +2");
    expect(first).toHaveTextContent("Correction: Add <i>it</i>. Then test.");
    const path = first.querySelector(".run-tl__card-path")!;
    expect(path.querySelector(".sr-only")).toHaveTextContent("src/a.ts, src/b.ts, src/c.ts");
    expect(container.querySelector("i")).toBeNull();
    expect(second.querySelector(".run-tl__card-path")).toBeNull();
    expect(second).toHaveTextContent("Major");
  });

  it("RTL-FR-MHOG: the review profile shows where the host names one", () => {
    const { unmount } = review(runAt("working"), null, { profile: "Claude Code" });
    expect(screen.getByTestId("run-timeline-review-profile")).toHaveTextContent("Review profile: Claude Code");
    unmount();
    review(runAt("working"));
    expect(screen.queryByTestId("run-timeline-review-profile")).toBeNull();
  });
});
