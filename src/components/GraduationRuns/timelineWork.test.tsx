/**
 * The steps of a turn, as the timeline shows them
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-GJOL through
 * RTL-FR-MMTM). The rules of a snapshot are covered in
 * `../../state/graduation/snapshot.test.ts`.
 */
import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { SINCE, item, milestone, steps } from "../../test/timelineFixtures";
import type { TurnSteps } from "../../state/graduation";
import { StepList, type StepListProps } from "./timelineWork";

afterEach(cleanup);

const NOW = Date.parse(SINCE) + 4 * 60_000;

const list = (held: TurnSteps, over: Partial<StepListProps> = {}) => (
  <StepList steps={held} live nowMs={NOW} pass={1} label="Steps of pass 1" {...over} />
);
const draw = (held: TurnSteps, over: Partial<StepListProps> = {}) => render(list(held, over));

const rows = () => screen.getAllByTestId("run-timeline-milestone");
const row = (title: string) => screen.getByText(title).closest("li")!;

describe("the steps of a turn", () => {
  it("RTL-FR-GJOL, RTL-FR-NTFC: a milestone shows its state, its title, the IDs of its items once in order, and its count", () => {
    draw(
      steps([
        milestone(
          "Settle",
          "in_progress",
          item("A", "done", "R1.10", "R1.9"),
          item("B", "in_progress", "C2", "R1.9"),
          item("C", "skipped"),
        ),
        milestone("Check", "pending"),
      ]),
    );
    expect(rows().map((held) => held.dataset.state)).toEqual(["active", "waiting"]);
    const head = within(rows()[0]).getByRole("button");
    expect([...head.querySelectorAll(".run-tl__tag")].map((tag) => tag.textContent)).toEqual([
      "C2",
      "R1.9",
      "R1.10",
    ]);
    expect(head).toHaveTextContent("1/2 steps done");
    // A milestone with no item has no count and no fold.
    expect(rows()[1].querySelector("button")).toBeNull();
    expect(rows()[1]).toHaveTextContent("waiting: Check");
  });

  it("RTL-FR-GJOL, RTL-FR-UEBR: a settled milestone is folded, and the author opens it", async () => {
    draw(steps([milestone("Settle", "done", item("A", "done"), item("B", "skipped"))]));
    const head = screen.getByRole("button", { name: /Settle/ });
    expect(head).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByText("A")).toBeNull();
    await userEvent.click(head);
    expect(head).toHaveAttribute("aria-expanded", "true");
    expect(row("A")).toHaveAttribute("data-state", "done");
    expect(row("B")).toHaveTextContent("skipped");
  });

  it("RTL-FR-QHCK: an active item shows how long it is active, and its milestone does not", () => {
    draw(
      steps([
        milestone("One", "in_progress", item("A", "in_progress", "R1.1"), item("B", "pending")),
        milestone("Two", "in_progress", item("C", "in_progress")),
        milestone("Three", "in_progress"),
      ]),
    );
    expect(row("A")).toHaveTextContent("AR1.14 min");
    expect(row("B")).not.toHaveTextContent("min");
    const head = (at: number) => rows()[at].querySelector(".run-tl__step-row")!;
    expect(head(0)).not.toHaveTextContent("min");
    expect(head(1)).not.toHaveTextContent("min");
    expect(head(2)).toHaveTextContent("4 min");
  });

  it("RTL-FR-MQEN: once the turn ended, no step is active", () => {
    draw(steps([milestone("One", "in_progress", item("A", "in_progress"), item("B", "pending"))]), {
      live: false,
    });
    expect(row("A")).toHaveAttribute("data-state", "not_finished");
    expect(row("A")).toHaveTextContent("not finished");
    expect(row("A")).not.toHaveTextContent("min");
    // A step that did not start looks as one that waits, so its word shows too.
    expect(row("B")).toHaveTextContent("not started: Bnot started");
    expect(document.querySelector(".dot--live")).toBeNull();
  });

  it("RTL-FR-BJWX: a title is plain text", () => {
    const { container } = draw(steps([milestone("<b>Read</b> [x](y)", "pending")]));
    expect(screen.getByText("<b>Read</b> [x](y)")).toBeInTheDocument();
    expect(container.querySelector("b, a")).toBeNull();
  });
});

describe("a long list", () => {
  const long = (settled: Array<"done" | "skipped">, waiting: number) =>
    steps([
      ...settled.map((status, at) => milestone(`S${at}`, status)),
      ...Array.from({ length: waiting }, (_, at) => milestone(`W${at}`, "pending")),
    ]);

  it("RTL-FR-UHIU: the settled milestones at the start stand in one row that opens and stays open", async () => {
    const { rerender } = draw(long(["done", "done"], 7));
    const fold = screen.getByTestId("run-timeline-fold");
    expect(fold).toHaveTextContent(/^2 done$/);
    expect(rows()).toHaveLength(7);
    await userEvent.click(fold);
    expect(fold).toHaveAttribute("aria-expanded", "true");
    expect(rows()).toHaveLength(9);
    // The next snapshot keeps what the author set.
    rerender(list(long(["done", "done", "skipped"], 6)));
    expect(screen.getByTestId("run-timeline-fold")).toHaveTextContent("3 done or skipped");
    expect(rows()).toHaveLength(9);
  });

  it("RTL-FR-UHIU: 8 milestones have no fold", () => {
    draw(long(["done", "done"], 6));
    expect(screen.queryByTestId("run-timeline-fold")).toBeNull();
    expect(rows()).toHaveLength(8);
  });

  it("RTL-FR-LILR: a step asked for opens what hides it, and the author can fold it again", async () => {
    const held = steps([
      milestone("First", "done", item("A", "done", "R1.1")),
      ...Array.from({ length: 8 }, (_, at) => milestone(`W${at}`, "pending")),
    ]);
    const place = { milestone: 0, item: 0 };
    const { rerender } = draw(held);
    expect(screen.queryByText("A")).toBeNull();
    rerender(list(held, { reveal: place }));
    expect(row("A")).toHaveAttribute("data-reveal", "step-1-0-0");
    await userEvent.click(screen.getByRole("button", { name: /First/ }));
    expect(screen.queryByText("A")).toBeNull();
  });
});

describe("the now line", () => {
  const line = <p data-testid="now">Writing</p>;
  const under = () => screen.getByTestId("now").closest("li");

  it("RTL-FR-BEPU: it stands under the first active item, else under the first active milestone", () => {
    const { rerender } = draw(
      steps([
        milestone("One", "in_progress", item("A", "done"), item("B", "in_progress"), item("C", "in_progress")),
      ]),
      { nowLine: line },
    );
    expect(under()).toBe(row("B"));
    rerender(
      list(steps([milestone("One", "done"), milestone("Two", "in_progress", item("D", "pending"))]), {
        nowLine: line,
      }),
    );
    expect(under()).toBe(rows()[1]);
    // With no active step the list has no place for it. The phase shows it.
    rerender(list(steps([milestone("One", "done")]), { nowLine: line }));
    expect(screen.queryByTestId("now")).toBeNull();
  });
});

describe("the marks of a revision", () => {
  const before = steps([
    milestone("Settle", "in_progress", item("Lock", "pending"), item("Test", "pending")),
    milestone("Document", "pending"),
  ]);
  const now = steps(
    [milestone("Settle", "in_progress", item("Queue", "in_progress"), item("Test", "pending"))],
    { revision: 2 },
  );

  it("RTL-FR-EUKG: a new step has a mark, and a step that is gone shows once, struck", () => {
    draw(now, { before });
    expect(row("Queue")).toHaveTextContent("new in revision 2");
    expect(row("Test")).not.toHaveTextContent("revision");
    for (const title of ["Lock", "Document"]) {
      expect(screen.getAllByText(title)).toHaveLength(1);
      expect(screen.getByText(title).tagName).toBe("S");
      expect(row(title)).toHaveTextContent("dropped in revision 2");
    }
    // The dropped item stands in the milestone that held it.
    expect(rows()[0]).toContainElement(screen.getByText("Lock"));
  });

  it("RTL-FR-MMTM: with no earlier revision no step has a mark", () => {
    const { container } = draw(now, { before: null });
    expect(container).not.toHaveTextContent("revision");
  });
});
