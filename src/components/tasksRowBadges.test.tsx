/**
 * The decomposition badges of a Tasks panel row (`DRP-tasks-panel.md`) and
 * of the New Artifact tab's chrome (`NAW-new-artifact.md`).
 */
import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";

import {
  decompositionSuffix,
  originalNameOf,
  SequenceBadge,
  SupersededBadge,
} from "./tasksRowBadges";
import { DecompositionTags } from "./NewArtifactWorkspace/DecompositionTags";
import { configureDecompositionRoutes } from "../state/decompositionRoutes";
import type { TaskSummary } from "../types";

const sequence = { setId: "s", position: 2, total: 3, originalDraftId: "orig", originalName: "relay" };
const superseded = {
  setId: "s",
  confirmedAt: "x",
  drafts: [
    { id: "a", name: "relay-auth" },
    { id: "b", name: "relay-sync" },
  ],
};

function task(over: Partial<TaskSummary> = {}): TaskSummary {
  return { id: "d", name: "relay-auth", status: "active", updatedAt: "", ...over };
}

afterEach(() => {
  cleanup();
  configureDecompositionRoutes(null);
});

describe("the decomposition badges", () => {
  it("DRP-FR-KAWD, DRP-FR-IAWQ: the sequence badge reads Part N of M and names the original on hover, on any status", () => {
    for (const status of ["active", "archived", "graduated"] as const) {
      render(<SequenceBadge task={task({ status, sequence })} originalName="relay" />);
      const badge = screen.getByTestId("task-sequence-marker");
      expect(badge).toHaveTextContent("Part 2 of 3");
      expect(badge).toHaveAttribute("title", "Part 2 of 3 of “relay”");
      expect(badge).toHaveAccessibleName("Part 2 of 3 of “relay”");
      expect(badge.tagName).toBe("SPAN");
      cleanup();
    }
  });

  it("DRP-FR-IAWQ: the original's current name where the tree holds it, else the stored name", () => {
    const part = task({ sequence });
    const tree = new Map([["", [part, task({ id: "orig", name: "relay v2" })]]]);
    expect(originalNameOf(part, tree)).toBe("relay v2");
    expect(originalNameOf(part, new Map([["", [part]]]))).toBe("relay");
  });

  it("DRP-FR-AOLJ, DRP-FR-NOXB, DRP-FR-PDAA: the superseded marker names the new tasks, on an active row too", () => {
    render(<SupersededBadge task={task({ status: "active", superseded })} />);
    const marker = screen.getByTestId("task-superseded-marker");
    expect(marker).toHaveTextContent("Superseded");
    expect(marker).toHaveAttribute("title", "Superseded by relay-auth, relay-sync");
    expect(marker).toHaveAccessibleName("Superseded by relay-auth, relay-sync");
  });

  it("DRP-FR-RUVR: the row's accessible name says both facts", () => {
    expect(decompositionSuffix(task({ sequence, superseded }))).toBe(", part 2 of 3, superseded");
    expect(decompositionSuffix(task())).toBe("");
  });

  it("NAW-FR-MONI, NAW-FR-IDIJ: the chrome row carries both tags with the same hover text", () => {
    configureDecompositionRoutes({
      openTask: () => {},
      taskOf: (id) => (id === "orig" ? task({ id: "orig", name: "relay now" }) : undefined),
      openPreview: () => {},
      closePreview: () => {},
    });
    render(<DecompositionTags sequence={sequence} superseded={superseded} />);
    expect(screen.getByTestId("task-workspace-sequence")).toHaveAccessibleName("Part 2 of 3 of “relay now”");
    expect(screen.getByTestId("task-workspace-superseded")).toHaveAccessibleName(
      "Superseded by relay-auth, relay-sync",
    );
  });
});
