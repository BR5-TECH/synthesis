/**
 * The decomposition facts on Tasks panel rows (`DRP-tasks-panel.md`
 * DRP-FR-KAWD, DRP-FR-IAWQ, DRP-FR-AOLJ, DRP-FR-RUVR, DRP-FR-IGCP,
 * DRP-FR-TCRW).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor, within } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async () => () => {},
}));

import { taskRow, flat, renderPanel } from "../test/tasksPanelFixtures";
import { resetPanelReveals } from "../state/panelReveal";
import { resetLogBufferForTest } from "../logging";
import type { TaskSummary } from "../types";

let tasks: TaskSummary[];

const row = (id: string, name: string, over: Partial<TaskSummary> = {}): TaskSummary => ({
  id,
  name,
  status: "active",
  folder: "",
  updatedAt: "2026-07-31T08:00:00Z",
  ...over,
});

beforeEach(() => {
  resetPanelReveals();
  resetLogBufferForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) => {
    if (cmd === "list_tasks") return flat(tasks);
    if (cmd === "append_log_records") return undefined;
    if (cmd === "search_tasks") return [];
    throw new Error(`unexpected command: ${cmd}`);
  });
});
afterEach(cleanup);

const sequence = (position: number) => ({
  setId: "s",
  position,
  total: 3,
  originalDraftId: "orig",
  originalName: "relay-old",
});

describe("Decomposition badges", () => {
  it("DRP-FR-KAWD, DRP-FR-IAWQ, DRP-FR-AOLJ, DRP-FR-RUVR, DRP-FR-IGCP: rows carry the badges and the order stays", async () => {
    tasks = [
      row("p1", "relay-auth", { sequence: sequence(1), updatedAt: "2026-07-31T09:00:00Z" }),
      row("orig", "relay", {
        status: "archived",
        updatedAt: "2026-07-31T08:30:00Z",
        superseded: { setId: "s", confirmedAt: "x", tasks: [{ id: "p1", name: "relay-auth" }] },
      }),
      row("p3", "relay-sync", { sequence: sequence(3), status: "archived" }),
    ];
    renderPanel({ filter: "all" });
    await waitFor(() => taskRow("relay-auth"));

    const auth = within(taskRow("relay-auth")).getByTestId("task-sequence-marker");
    expect(auth).toHaveTextContent("Part 1 of 3");
    expect(auth).toHaveAccessibleName("Part 1 of 3 of “relay”");
    expect(within(taskRow("relay-sync")).getByTestId("task-sequence-marker")).toHaveTextContent(
      "Part 3 of 3",
    );
    const original = taskRow("relay");
    expect(within(original).getByTestId("task-superseded-marker")).toHaveAccessibleName(
      "Superseded by relay-auth",
    );
    expect(original).toHaveAccessibleName("Change relay, archived, superseded");
    expect(taskRow("relay-auth")).toHaveAccessibleName("Change relay-auth, part 1 of 3");
    const names = screen
      .getAllByRole("treeitem")
      .map((r) => r.getAttribute("aria-label") ?? "")
      .filter((n) => n.startsWith("Change"));
    expect(names.map((n) => n.split(",")[0])).toEqual([
      "Change relay-auth",
      "Change relay",
      "Change relay-sync",
    ]);
  });

  it("DRP-FR-IGCP: a superseded task is admitted where an archived one is", async () => {
    tasks = [
      row("orig", "relay", {
        status: "archived",
        superseded: { setId: "s", confirmedAt: "x", tasks: [] },
      }),
      row("other", "other"),
    ];
    renderPanel({ filter: "active" });
    await waitFor(() => taskRow("other"));
    expect(screen.queryByRole("treeitem", { name: /^Change relay/ })).toBeNull();
  });

  it("DRP-FR-TCRW: a pending new-task proposal shows the pending-proposal marker from the row", async () => {
    tasks = [row("orig", "relay", { hasPendingProposal: true })];
    renderPanel({ filter: "all" });
    const r = await waitFor(() => taskRow("relay"));
    expect(r.querySelector(".task-row__proposal")).not.toBeNull();
  });
});
