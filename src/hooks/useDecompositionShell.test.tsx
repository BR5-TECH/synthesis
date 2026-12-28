/**
 * The route that opens the tab of a task (`DCR-task-change-review.md`
 * DCR-FR-HWLA, `GRU-graduation-runs.md` GRU-FR-WKJD).
 */
import { renderHook } from "@testing-library/react";
import { expect, it, vi } from "vitest";

vi.mock("../events", () => ({ onNewTaskProposalsChanged: () => Promise.resolve(() => {}) }));

import { openTaskTab } from "../state/decompositionRoutes";
import type { TaskSummary } from "../types";
import { useDecompositionShell } from "./useDecompositionShell";

type Args = Parameters<typeof useDecompositionShell>;

it("GRU-FR-WKJD, GRU-FR-QOTB: a listed task opens from its row, and a task that was just made opens through its record", () => {
  const openTask = vi.fn();
  const openTaskById = vi.fn(() => Promise.resolve());
  const shell = { openTask, openTaskById } as unknown as Args[0];
  const listed = [{ id: "d-1", name: "Listed" }] as TaskSummary[];
  const root = { current: null } as unknown as Args[2];
  renderHook(() => useDecompositionShell(shell, listed, root, vi.fn()));
  openTaskTab("d-1");
  expect(openTask.mock.calls).toEqual([[{ id: "d-1", name: "Listed" }]]);
  expect(openTaskById).not.toHaveBeenCalled();
  openTaskTab("d-new");
  expect(openTaskById.mock.calls).toEqual([["d-new"]]);
  expect(openTask).toHaveBeenCalledTimes(1);
});
