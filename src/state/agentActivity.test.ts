import { describe, expect, it } from "vitest";
import {
  activityStatus,
  THINKING,
  WAITING_FOR_SPEECH,
  toolActivityStatus,
  TOOL_ACTIVITY_STATUS,
  USING_MCP_TOOL,
  WORKING,
} from "./agentActivity";
import type { ActiveToolCall } from "../types";

function call(tool: string, activationSeq: number): ActiveToolCall {
  return { id: `call-${activationSeq}`, tool, activationSeq };
}

/** PVC-FR-JBPC: each legacy name of a conversation tool, and its current name. */
const LEGACY_NAMES: Array<[string, string]> = [
  ["search_drafts", "search_tasks"],
  ["read_draft", "read_task"],
  ["propose_draft_changes", "propose_task_edits"],
  ["decide_draft_changes", "decide_task_edits"],
  ["search_changes", "search_tasks"],
  ["read_change", "read_task"],
];

describe("CTA-FR-HEYB: the activity vocabulary", () => {
  it("reads Thinking… while the turn waits on a model response", () => {
    // CTA-FR-FBJR, CTA-FR-IHOB's first clause: a turn with no tool call active in it.
    expect(activityStatus({ activeToolCalls: [] })).toBe("Thinking…");
    expect(THINKING).toBe("Thinking…");
  });

  it("gives every tool a conversation turn is lent its own fixed wording", () => {
    // CTA-FR-FBJR, CTA-FR-IHOB: the whole of the vocabulary, and never an empty line.
    const vocabulary: Array<[string, string]> = [
      ["search_specifications", "Searching related specifications…"],
      ["read_file", "Reading a project file…"],
      ["search_tasks", "Searching tasks…"],
      ["read_task", "Reading a task…"],
      ["search_notes", "Searching notes…"],
      ["search_documents", "Searching documents…"],
      ["search_tickets", "Searching tickets…"],
      ["get_document", "Reading a document…"],
      ["view_image", "Looking at an image…"],
      ["search_skills", "Searching available skills…"],
      ["list_skills", "Listing available skills…"],
      ["load_skill", "Loading skill instructions…"],
      ["ask_user_comment", "Asking a clarifying question…"],
      ["ask_advisors", "Asking the advisors…"],
      ["delegate_tasks", "Waiting for the agents…"],
      ["ask_discussion_questions", "Preparing questions for you…"],
      ["propose_task_edits", "Preparing task edits…"],
      ["propose_prompt_changes", "Preparing prompt changes…"],
      ["propose_diagram_changes", "Preparing diagram changes…"],
      ["decide_task_edits", "Deciding task edits…"],
      ["decide_prompt_changes", "Deciding prompt changes…"],
      ["openrouter:web_search", "Searching the web…"],
      ["web_search", "Searching the web…"],
      ["openrouter:web_fetch", "Fetching from the web…"],
    ];
    for (const [tool, status] of vocabulary) {
      expect(activityStatus({ activeToolCalls: [call(tool, 1)] })).toBe(status);
      expect(status).not.toBe("");
    }
    // Exactly this and no more: a tool no conversation turn carries has no
    // status here, the graduation loop's own tools among them. The legacy
    // names of PVC-FR-JBPC are the only other keys.
    expect(Object.keys(TOOL_ACTIVITY_STATUS).sort()).toEqual(
      [...vocabulary.map(([tool]) => tool), ...LEGACY_NAMES.map(([legacy]) => legacy)].sort(),
    );
  });

  it("PVC-FR-JBPC, CTA-FR-HEYB: a call with a legacy name reads the status of its current name", () => {
    for (const [legacy, current] of LEGACY_NAMES) {
      expect(toolActivityStatus(legacy)).toBe(toolActivityStatus(current));
      expect(toolActivityStatus(legacy)).not.toBe(WORKING);
      expect(activityStatus({ activeToolCalls: [call(legacy, 1)] })).toBe(
        activityStatus({ activeToolCalls: [call(current, 1)] }),
      );
    }
    expect(toolActivityStatus("search_drafts")).toBe("Searching tasks…");
    expect(toolActivityStatus("read_draft")).toBe("Reading a task…");
    expect(toolActivityStatus("propose_draft_changes")).toBe("Preparing task edits…");
    expect(toolActivityStatus("decide_draft_changes")).toBe("Deciding task edits…");
  });

  it("PVC-FR-JBPC, CTA-FR-HEYB: an advisor's call with a legacy name names the advisor and the current status", () => {
    const legacy: ActiveToolCall = { ...call("read_draft", 1), advisor: "sec" };
    expect(activityStatus({ activeToolCalls: [legacy] })).toBe("@sec: Reading a task…");
  });

  it("PVC-FR-JBPC, CTA-FR-HEYB: the OpenSpec tools, which no conversation vocabulary names, read Working…", () => {
    for (const tool of [
      "propose_openspec_change_edits",
      "decide_openspec_change_edits",
      "propose_new_openspec_change",
      "request_openspec_change_action",
    ]) {
      expect(toolActivityStatus(tool)).toBe(WORKING);
    }
  });

  it("CTA-FR-HEYB, CTA-FR-HPXE: the advisors tool waits for the end of an open speech", () => {
    expect(activityStatus({ activeToolCalls: [call("ask_advisors", 1)], speechId: "c1" })).toBe(
      WAITING_FOR_SPEECH,
    );
    expect(activityStatus({ activeToolCalls: [call("ask_advisors", 1)], speechId: null })).toBe(
      "Asking the advisors…",
    );
  });

  it("CTA-FR-HPXE, CVP-FR-RNYK: a turn bound to an open speech waits for the author", () => {
    expect(activityStatus({ activeToolCalls: [], speechId: "c1" })).toBe(WAITING_FOR_SPEECH);
    expect(WAITING_FOR_SPEECH).toBe("Waiting for you to finish speaking…");
    expect(activityStatus({ activeToolCalls: [call("read_file", 1)], speechId: "c1" })).toBe(
      "Reading a project file…",
    );
    expect(activityStatus({ activeToolCalls: [], speechId: null })).toBe("Thinking…");
  });

  it("reads Working… for a tool the vocabulary does not name", () => {
    // CTA-FR-FBJR, CTA-FR-IHOB's last clause / TLC-FR-27, CTA-FR-VSIM: non-empty, and it names neither the
    // tool nor any argument of the call.
    const status = activityStatus({
      activeToolCalls: [call("a_tool_this_surface_was_never_taught", 1)],
    });
    expect(status).toBe("Working…");
    expect(status).toBe(WORKING);
    expect(status).not.toContain("a_tool_this_surface_was_never_taught");
    expect(toolActivityStatus("a_tool_nobody_has_written_yet")).toBe("Working…");
  });

  it("CTA-FR-NIHS: an MCP tool reads Using an MCP tool…", () => {
    // MCT-FR-TZMA: every MCP tool name starts with mcp__. The status names
    // neither the server nor the tool (CTA-FR-VRJU).
    const status = activityStatus({
      activeToolCalls: [call("mcp__tracker__create_issue", 1)],
    });
    expect(status).toBe("Using an MCP tool…");
    expect(status).toBe(USING_MCP_TOOL);
    expect(status).not.toContain("tracker");
    expect(toolActivityStatus("mcp__docs__search")).toBe("Using an MCP tool…");
    // An advisor's MCP call names the advisor, as any other call does.
    expect(
      activityStatus({
        activeToolCalls: [{ ...call("mcp__docs__search", 2), advisor: "Ana" }],
      }),
    ).toBe("@Ana: Using an MCP tool…");
  });

  it("CTA-FR-VSIM: a name that only holds mcp later, or a single underscore, reads Working…", () => {
    expect(toolActivityStatus("read_mcp__file")).toBe("Working…");
    expect(toolActivityStatus("mcp_tracker")).toBe("Working…");
    expect(toolActivityStatus("MCP__tracker__x")).toBe("Working…");
  });

  it("takes its wording from this surface rather than from the tool", () => {
    // TLC-FR-27, CTA-FR-VSIM: the status a call reads is fixed here — nothing about the call
    // itself can compose one, the table being keyed by the tool's name alone.
    expect(toolActivityStatus("read_file")).toBe("Reading a project file…");
    expect(
      activityStatus({
        activeToolCalls: [
          // A call carrying nothing but a name, an id, and an order — which is
          // all a turn ever carries (AGC-FR-33).
          { id: "call-9", tool: "read_file", activationSeq: 9 },
        ],
      }),
    ).toBe("Reading a project file…");
  });
});

describe("CTA-FR-IWOJ: which of several active calls is spoken for", () => {
  it("reads the most recently activated of them", () => {
    // CTA-FR-IWOJ, CTA-FR-KWOF: one model response activated `read_file` and then
    // `search_skills`, both still active.
    expect(
      activityStatus({
        activeToolCalls: [call("read_file", 1), call("search_skills", 2)],
      }),
    ).toBe("Searching available skills…");
  });

  it("reads the turn's own activation order rather than the arrival order", () => {
    // CTA-FR-IWOJ, CTA-FR-KWOF's second clause: two events announcing those calls reaching
    // the rail in the opposite order settle on the same status either way.
    expect(
      activityStatus({
        activeToolCalls: [call("search_skills", 2), call("read_file", 1)],
      }),
    ).toBe("Searching available skills…");
  });

  it("hands the line to the latest call still active when one finishes", () => {
    // CTA-FR-IVNG, CTA-FR-JQUU: the web search finishes, and the contribution reads the
    // earlier call's status at once rather than being cleared or held.
    const both = [call("read_file", 1), call("openrouter:web_search", 2)];
    expect(activityStatus({ activeToolCalls: both })).toBe("Searching the web…");
    const afterSearch = both.filter((c) => c.tool !== "openrouter:web_search");
    expect(activityStatus({ activeToolCalls: afterSearch })).toBe(
      "Reading a project file…",
    );
    // And when the `read_file` call then refuses, the turn is waiting on its
    // next model response again.
    expect(activityStatus({ activeToolCalls: [] })).toBe("Thinking…");
  });

  it("lands on exactly one non-empty status at every transition", () => {
    // CTA-FR-JQUU: there is no moment at which a pending contribution reads
    // nothing — an unrecognised tool reads Working… rather than an empty line.
    const transitions: ActiveToolCall[][] = [
      [],
      [call("read_file", 1)],
      [call("read_file", 1), call("a_tool_nobody_has_written_yet", 2)],
      [call("a_tool_nobody_has_written_yet", 2)],
      [],
    ];
    for (const activeToolCalls of transitions) {
      const status = activityStatus({ activeToolCalls });
      expect(status).not.toBe("");
      expect(status.trim()).not.toBe("");
    }
    expect(
      transitions.map((activeToolCalls) => activityStatus({ activeToolCalls })),
    ).toEqual([
      "Thinking…",
      "Reading a project file…",
      "Working…",
      "Working…",
      "Thinking…",
    ]);
  });

  it("survives a turn carrying no list at all", () => {
    // A payload from a build that predates AGC-FR-33 reads as a turn with
    // nothing active rather than throwing inside a render.
    expect(
      activityStatus({
        activeToolCalls: undefined as unknown as ActiveToolCall[],
      }),
    ).toBe("Thinking…");
  });
});
