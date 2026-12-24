/**
 * The route that opens the tab of a draft (`DCR-draft-change-review.md`
 * DCR-FR-HWLA, `GRU-graduation-runs.md` GRU-FR-WKJD).
 */
import { renderHook } from "@testing-library/react";
import { expect, it, vi } from "vitest";

vi.mock("../events", () => ({ onNewDraftProposalsChanged: () => Promise.resolve(() => {}) }));

import { openDraftTab } from "../state/decompositionRoutes";
import type { DraftSummary } from "../types";
import { useDecompositionShell } from "./useDecompositionShell";

type Args = Parameters<typeof useDecompositionShell>;

it("GRU-FR-WKJD, GRU-FR-QOTB: a listed draft opens from its row, and a draft that was just made opens through its record", () => {
  const openDraft = vi.fn();
  const openDraftById = vi.fn(() => Promise.resolve());
  const shell = { openDraft, openDraftById } as unknown as Args[0];
  const listed = [{ id: "d-1", name: "Listed" }] as DraftSummary[];
  const root = { current: null } as unknown as Args[2];
  renderHook(() => useDecompositionShell(shell, listed, root, vi.fn()));
  openDraftTab("d-1");
  expect(openDraft.mock.calls).toEqual([[{ id: "d-1", name: "Listed" }]]);
  expect(openDraftById).not.toHaveBeenCalled();
  openDraftTab("d-new");
  expect(openDraftById.mock.calls).toEqual([["d-new"]]);
  expect(openDraft).toHaveBeenCalledTimes(1);
});
