/** Who has each task of a milestone (`WQU-work-queue.md`). The view **Order** has the tests of `WorkQueue`. */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { dashboardBackend } from "../../../test/dashboardFixtures";
import { factoryState, item, plan } from "../../../test/factoryFixtures";
import type { LineMilestone, TaskMark } from "../line/projectLineModel";
import { MilestoneView, whoGroups } from "./MilestoneView";

const mark = (id: string, kind: TaskMark["kind"], next: string): TaskMark => ({ id, itemId: id, name: `Name ${id}`, kind, next });
const MILESTONE = {
  id: "m1",
  name: "Beta",
  due: null,
  release: null,
  current: true,
  merged: 1,
  total: 5,
  features: [
    { id: "f1", kind: "feature", name: "Card capture", marks: [mark("t1", "you", "merge it"), mark("t2", "waits", "after t1"), mark("t3", "merged", "merged")] },
    { id: "other:m1", kind: "other", name: "Other work", marks: [mark("x1", "failed", "decide"), mark("a1", "none", "")] },
  ],
} as unknown as LineMilestone;

beforeEach(() => void dashboardBackend(invokeMock, {}));
afterEach(cleanup);

const loaded = <T,>(data: T) => ({ data, error: null, loading: false, stale: false });
function show() {
  const onOpen = vi.fn();
  const onAsk = vi.fn();
  const state = factoryState({ items: [item("t1", "task"), item("t2", "task"), item("t3", "task"), item("x1", "defect"), item("a1", "adhoc")] });
  render(
    <MilestoneView
      milestone={MILESTONE}
      view="who"
      onView={vi.fn()}
      state={loaded(state)}
      plan={loaded(plan())}
      spend={{ data: null, error: null, loading: false, stale: false }}
      keep={() => true}
      showDelivered={false}
      onShowDelivered={vi.fn()}
      onState={vi.fn()}
      onReload={vi.fn()}
      onRoute={vi.fn()}
      onOpen={onOpen}
      agent="Gerald"
      onAsk={onAsk}
      onOpenMap={vi.fn()}
    />,
  );
  return { onOpen, onAsk };
}

it("WQU-FR-IQXW, WQU-FR-VRNY: the rows stand in groups by who has them, and failed work is with the author", () => {
  expect(whoGroups(MILESTONE).map((g) => [g.label, g.rows.map((r) => r.mark.id)])).toEqual([
    ["With you", ["t1", "x1"]],
    ["With agents", []],
    ["Waits for other work", ["t2"]],
    ["Not started", ["a1"]],
    ["Merged", ["t3"]],
  ]);
});

it("WQU-FR-VRNY, WQU-FR-IQXW: a row opens its work, and a group with nothing says so", async () => {
  const { onOpen } = show();
  await userEvent.click(within(screen.getByRole("region", { name: "With you" })).getByRole("button", { name: /^Name t1/ }));
  expect(onOpen).toHaveBeenCalledWith(MILESTONE.features[0].marks[0]);
  expect(screen.getByRole("region", { name: "With agents" })).toHaveTextContent("No agent works here now.");
});

it.each([
  ["a task of a feature", "t1", "Feature level"],
  ["a defect with no feature", "x1", "Milestone level"],
  ["an ad-hoc item, which has no level", "a1", null],
])("WQU-FR-WWIC, DSD-FR-NELW: the menu of %s", async (_name, id, level) => {
  const { onAsk } = show();
  await userEvent.click(screen.getByRole("button", { name: `Actions of Name ${id}` }));
  const labels = [...screen.getByRole("menu").querySelectorAll('[role^="menuitem"]')].map((entry) => entry.textContent);
  if (level) expect(labels.some((label) => label?.includes(level))).toBe(true);
  else expect(labels).toEqual(["Ask Gerald"]);
  await userEvent.click(screen.getByRole("menuitem", { name: "Ask Gerald" }));
  expect(onAsk).toHaveBeenCalledWith(expect.objectContaining({ id }));
});
