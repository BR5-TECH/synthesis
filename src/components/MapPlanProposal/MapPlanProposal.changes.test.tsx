/**
 * The rows of a plan proposal that shape the tasks of a feature
 * (`MPV-map-proposal-review.md` MPV-FR-HSIW .. MPV-FR-XNOL). The backend is
 * mocked at `invoke`.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("../../logging", () => ({
  logDebug: vi.fn(),
  logInfo: vi.fn(),
  logWarn: vi.fn(),
  logError: vi.fn(),
  flushLogs: vi.fn(),
}));

import { rowOp, rowRef, rowTitle } from "../../state/mapPlan/derive";
import { takeTabView, resetTabViewsForTest } from "../../state/factoryTabRequests";
import { recomputeBlocks } from "../../state/mapPlan/edits";
import { configureFactoryShell, factoryTabId, resetFactoryTabsForTest, type FactoryShellRoutes } from "../../state/factoryTabs";
import { resetToasts } from "../../state/toasts";
import { createRow, taskRow, ticketRef, proposal } from "../../test/mapPlanFixtures";
import { backend, renderReview } from "../../test/mapPlanReviewHarness";
import type { ChangeItem, MapPlanRow, RowChange } from "../../types/mapPlan";
import { errorText, issueCount } from "./words";

const FEATURE: ChangeItem = { id: "f1", name: "Agent profiles", kind: "feature" };
const base = { state: "waiting", blockedBy: null, error: null, result: null } as const;

const modify = (key: string, name: string, changes: RowChange[], over: Partial<MapPlanRow> = {}): MapPlanRow =>
  ({ ...base, key, kind: "modify_draft", fields: { draftId: `d-${key}`, name, item: FEATURE, changes }, ...over }) as MapPlanRow;
const drop = (key: string, name: string, over: Partial<MapPlanRow> = {}): MapPlanRow =>
  ({ ...base, key, kind: "drop_draft", fields: { draftId: `d-${key}`, name, item: FEATURE }, ...over }) as MapPlanRow;
const added = (key: string, name: string, over: Partial<MapPlanRow> = {}, fields = {}): MapPlanRow =>
  ({ ...taskRow(key, name, "The prompt."), fields: { name, body: "The prompt.", item: FEATURE, ...fields }, ...over }) as MapPlanRow;

const openTab = vi.fn();
const detail = () => screen.getByTestId("pp-detail");
async function openSheet() {
  await userEvent.click(await screen.findByTestId("map-plan-entry-toggle"));
  await screen.findByTestId("pp-sheet");
}

beforeEach(() => {
  invokeMock.mockReset();
  openTab.mockReset();
  resetToasts();
  resetTabViewsForTest();
  resetFactoryTabsForTest();
  configureFactoryShell({ openTab } as unknown as FactoryShellRoutes);
});
afterEach(() => {
  cleanup();
  configureFactoryShell(null);
});

describe("the tasks of a feature in a proposal", () => {
  it("MPV-FR-UXHR, MPV-FR-HSIW, MPV-FR-PBAD: the operation, the reference, the title, and the count", () => {
    const rows = [added("n", "New"), modify("m", "Changed", []), drop("d", "Dropped")];
    expect(rows.map(rowOp)).toEqual(["task", "changed", "withdrawn"]);
    expect(rows.map(rowRef)).toEqual([null, "task", "task"]);
    expect(rows.map(rowTitle)).toEqual(["New", "Changed", "Dropped"]);
    expect(issueCount(proposal(rows))).toBe("3 tasks");
    expect(issueCount(proposal([...rows, createRow("i", "I")]))).toBe("4 issues");
  });

  it("MPV-FR-HSIW, MPV-FR-RWED: a changed task shows its feature, its name, its order, and its prompt diff, and no Edit", async () => {
    const changes: RowChange[] = [
      { field: "after", before: [], after: [{ row: "n" }, { draft: "d-9", name: "Other" }] },
      { field: "name", before: "Old name", after: "New name" },
      { field: "body", before: null, after: "The whole new prompt." },
    ];
    await renderReview(backend(invokeMock, proposal([modify("m", "Old name", changes), added("n", "First")])));
    await openSheet();
    expect(within(detail()).getByText("Task of Agent profiles")).toBeInTheDocument();
    const fields = within(detail()).getByTestId("pp-fields");
    const labels = Array.from(fields.querySelectorAll(".pp-fields__k")).map((e) => e.textContent);
    expect(labels).toEqual(["Name", "After"]);
    expect(within(fields).getByText("New name")).toHaveClass("pp-text-new");
    expect(within(fields).getByText("First, Other")).toHaveClass("pp-v--new");
    expect(within(detail()).getByRole("region", { name: "Prompt" })).toHaveTextContent("The whole new prompt.");
    expect(within(detail()).queryByRole("button", { name: /^Edit/ })).toBeNull();
  });

  it("MPV-FR-EWRH: a change of a package names its feature row, and waits for it", async () => {
    const child = added("n", "Show it", { blockedBy: { rowKey: "i", reason: "waiting", on: "parent" } }, { item: undefined, parentRow: "i" });
    await renderReview(backend(invokeMock, proposal([child, createRow("i", "Alerts")])));
    await openSheet();
    expect(within(detail()).getByText("Task of Alerts")).toBeInTheDocument();
    expect(within(detail()).getByRole("button", { name: /^Accept/ })).toBeDisabled();
    expect(recomputeBlocks([child, createRow("i", "Alerts", { state: "accepted" })])[0].blockedBy).toBeNull();
    expect(recomputeBlocks([child, createRow("i", "Alerts")])[0].blockedBy).toEqual(child.blockedBy);
  });

  it("MPV-FR-XUMS: a row that takes a ticket shows the number of it, and its fields and its text against it", async () => {
    const fields = { body: "It must end.", type: "Task", ticket: ticketRef() };
    await renderReview(backend(invokeMock, proposal([createRow("t", "The export must end", {}, fields)])));
    await openSheet();
    expect(within(detail()).getByText("#290")).toBeInTheDocument();
    const grid = within(detail()).getByTestId("pp-fields");
    expect(within(grid).getByText("Export hangs")).toHaveClass("pp-text-old");
    expect(within(grid).getByText("Bug")).toHaveClass("pp-v--old");
    const text = within(detail()).getByTestId("pp-doc");
    expect(text.querySelector("del")).not.toBeNull();
    expect(text).not.toHaveTextContent("new description");
  });

  it("MPV-FR-XUMS: a row that changes nothing in its ticket shows the text with no mark, and stays an added row", async () => {
    await renderReview(backend(invokeMock, proposal([createRow("t", "Export hangs", {}, { body: "It hangs.", type: "Bug", ticket: ticketRef() })])));
    await openSheet();
    const text = within(detail()).getByTestId("pp-doc");
    expect(text).toHaveTextContent("It hangs.");
    expect(text.querySelector("del, ins")).toBeNull();
    expect(within(detail()).getByText("added")).toBeInTheDocument();
  });

  it("MPV-FR-LQLS, MPV-FR-WKWS: a new task of a feature shows its order and says that it is not in the plan yet", async () => {
    const rows = [added("n", "Show it", {}, { after: [{ item: "t1", name: "Tokenize" }] }), taskRow("x", "Alone", "Text.")];
    await renderReview(backend(invokeMock, proposal(rows)));
    await openSheet();
    expect(within(detail()).getByTestId("pp-fields")).toHaveTextContent("AfterTokenize");
    expect(within(detail()).getByTestId("pp-no-task")).toHaveTextContent("Accept creates a task. It does not add it to the plan yet.");
    await userEvent.click(within(screen.getByTestId("pp-sheet")).getByRole("button", { name: "Next" }));
    expect(within(detail()).getByRole("heading", { name: "Alone" })).toBeInTheDocument();
    expect(within(detail()).queryByTestId("pp-no-task")).toBeNull();
  });

  it.each([
    ["new_draft", added("a", "A", { state: "accepted", result: { draftId: "d-a" } }), "Created the task", "task:d-a", true],
    ["modify_draft", modify("a", "A", [], { state: "accepted", result: { draftId: "d-a", appliedChanges: ["body"] } }), "Updated the task", "task:d-a", true],
    ["drop_draft", drop("a", "A", { state: "accepted", result: { draftId: "d-a" } }), "Archived the task", null, false],
  ] as const)("MPV-FR-BRYT: an applied %s row says what it did and opens the tasks of its feature", async (_kind, row, words, selects, opens) => {
    await renderReview(backend(invokeMock, proposal([row as MapPlanRow])));
    await openSheet();
    expect(within(detail()).getByText(words)).toBeInTheDocument();
    expect(within(detail()).queryAllByRole("button", { name: "Open task" })).toHaveLength(opens ? 1 : 0);
    await userEvent.click(within(detail()).getByRole("button", { name: "Open tasks" }));
    const target = { kind: "change_request", itemId: "f1" } as const;
    expect(openTab).toHaveBeenCalledWith(target, "Task");
    expect(takeTabView(factoryTabId(target))).toBe(selects);
    expect(screen.queryByTestId("pp-sheet")).toBeNull();
  });

  it("MPV-FR-XNOL: a failed rework names the edit of the author, and never GitHub", () => {
    const failed = (code: string, field?: string) =>
      errorText(
        modify("m", "A", [], {
          state: "failed",
          error: { code, message: "x", ...(field ? { conflict: { field } } : {}) },
        } as Partial<MapPlanRow>),
      );
    expect(failed("changed_on_tracker", "body")).toBe("The text of the task was edited after the agent read it. Nothing was changed.");
    expect(failed("changed_on_tracker", "name")).toBe("The name of the task was edited after the agent read it. Nothing was changed.");
    expect(failed("change_unavailable")).toBe("This task is in the plan already, or it is gone. Nothing was changed.");
  });
});
