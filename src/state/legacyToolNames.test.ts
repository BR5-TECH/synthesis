/**
 * The legacy names of the agent tools
 * (`../../specifications/core/PVC-product-vocabulary.md` PVC-FR-LGYT,
 * PVC-FR-PXOE, and its **Legacy names** table).
 */
import { describe, expect, it } from "vitest";

import { TOOL_ACTIVITY_STATUS, toolActivityStatus } from "./agentActivity";
import { currentToolName } from "./legacyToolNames";
import type { DiscussionTarget } from "../types";

const KINDS: DiscussionTarget["kind"][] = ["draft", "artifact", "note", "change", "map"];
const OTHER_KINDS = KINDS.filter((kind) => kind !== "change");

const EVERY_KIND_ROWS: Array<[string, string]> = [
  ["search_drafts", "search_tasks"],
  ["read_draft", "read_task"],
  ["propose_draft_changes", "propose_task_edits"],
  ["decide_draft_changes", "decide_task_edits"],
  ["propose_new_draft", "propose_new_task"],
  ["search_changes", "search_tasks"],
  ["read_change", "read_task"],
];

const NOT_OPENSPEC_ROWS: Array<[string, string]> = [
  ["propose_change_edits", "propose_task_edits"],
  ["decide_change_edits", "decide_task_edits"],
  ["propose_new_change", "propose_new_task"],
];

const OPENSPEC_ROWS: Array<[string, string]> = [
  ["propose_change_edits", "propose_openspec_change_edits"],
  ["decide_change_edits", "decide_openspec_change_edits"],
  ["propose_new_change", "propose_new_openspec_change"],
  ["request_change_action", "request_openspec_change_action"],
];

describe("PVC-FR-LGYT, PVC-FR-PXOE: the current name of a saved call", () => {
  it("PVC-FR-LGYT: each row of a task tool alone maps on every target kind", () => {
    for (const [legacy, current] of EVERY_KIND_ROWS) {
      for (const kind of [...KINDS, undefined]) {
        expect(currentToolName(legacy, kind)).toBe(current);
      }
    }
  });

  it("PVC-FR-PXOE: the target kind tells an OpenSpec tool from a task tool of the same old name", () => {
    for (const [legacy, current] of OPENSPEC_ROWS) {
      expect(currentToolName(legacy, "change")).toBe(current);
      expect(currentToolName(legacy, undefined)).toBe(legacy);
    }
    for (const [legacy, current] of NOT_OPENSPEC_ROWS) {
      for (const kind of OTHER_KINDS) expect(currentToolName(legacy, kind)).toBe(current);
    }
    for (const kind of OTHER_KINDS) {
      expect(currentToolName("request_change_action", kind)).toBe("request_change_action");
    }
  });

  it("PVC-FR-PXOE: any other name keeps its name on every target kind", () => {
    for (const tool of ["read_file", "search_tasks", "propose_openspec_change_edits", "mcp__x__y", ""]) {
      for (const kind of [...KINDS, undefined]) {
        expect(currentToolName(tool, kind)).toBe(tool);
      }
    }
  });

  it("PVC-FR-JBPC: a mapped task-tool name reads a named status", () => {
    for (const [legacy, current] of EVERY_KIND_ROWS) {
      if (TOOL_ACTIVITY_STATUS[current] === undefined) continue;
      expect(toolActivityStatus(currentToolName(legacy, "draft"))).toBe(toolActivityStatus(legacy));
    }
  });
});
