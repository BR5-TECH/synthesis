/**
 * A stop of an agent turn that fails, as the discussion column of the editor
 * shows it (`CTA-comment-agent-turns.md` CTA-FR-ESAQ): the pending
 * contribution comes back with its status and its cancel control, an Error
 * toast says that the agent could not be stopped, and the failure is logged.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { Editor } from "./Editor";
import { EditSessionStore } from "../state/editSessions";
import { flushLogs, resetLogBufferForTest } from "../logging";
import { resetToasts, visibleToasts } from "../state/toasts";
import { clearAllDiscussionSessions } from "../state/discussionSession";
import { resetAgentRegistry } from "../state/agentRegistry";
import { AGENT_STOP_FAILED_KEY, AGENT_STOP_FAILED_TEXT } from "../state/agentTurnToasts";
import { otherCommand } from "../test/invokeMocks";
import { BODY, human, makeThread, projectAgent, turn } from "../test/editorAgentsFixtures";
import { openColumn } from "../test/editorCommentsFixtures";
import type { AgentTurn } from "../types";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async () => () => {},
}));

const RUNNING: AgentTurn = turn({
  id: "turn-1",
  nickname: "arch",
  activeToolCalls: [{ id: "call-1", tool: "read_file", activationSeq: 1 }],
  toolCalls: [{ id: "call-1", tool: "read_file", activationSeq: 1, state: "running", keyInput: "notes.md" }],
});

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  resetAgentRegistry();
  clearAllDiscussionSessions();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    switch (cmd) {
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: BODY, checksum: "ck1" });
      case "list_discussions":
        return Promise.resolve([makeThread()]);
      case "resolve_comment_author_identity":
        return Promise.resolve(human("raver119"));
      case "list_project_agents":
        return Promise.resolve([projectAgent("arch", "a1")]);
      case "list_agent_turns":
        return Promise.resolve([RUNNING]);
      case "list_recoverable_agent_turn_failures":
      case "list_agent_turn_image_notices":
      case "list_ai_api_catalogs":
        return Promise.resolve([]);
      case "get_active_ai_api_catalog":
        return Promise.resolve({ resolution: "none_configured", catalog: null });
      case "cancel_agent_turn":
        return Promise.reject(new Error("turn registry unavailable"));
      default:
        return otherCommand(cmd);
    }
  });
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
  resetToasts();
  clearAllDiscussionSessions();
});

function cancelRecords(): Array<{ level: string; fields: Record<string, unknown> }> {
  flushLogs();
  return invokeMock.mock.calls
    .filter((c) => c[0] === "append_log_records")
    .flatMap((c) => (c[1] as { records: Array<Record<string, unknown>> }).records)
    .filter((r) => r.message === "an agent turn could not be cancelled") as never;
}

describe("a failed stop in the editor's discussion column", () => {
  it("CTA-FR-ESAQ: the pending contribution comes back with its status, tool and cancel control, with an Error toast and a WARN record", async () => {
    render(
      <Editor artifactId="a.md" artifactName="a.md" artifactType="skill" sessions={new EditSessionStore()} />,
    );
    await screen.findByLabelText("artifact body");
    await openColumn("t1");
    const pending = await screen.findByTestId("dds-transient");
    expect(pending).toHaveAttribute("data-turn-id", "turn-1");

    await userEvent.click(screen.getByTestId("dds-transient-cancel"));

    await waitFor(() =>
      expect(visibleToasts().find((t) => t.key === AGENT_STOP_FAILED_KEY)).toMatchObject({
        level: "Error",
        body: AGENT_STOP_FAILED_TEXT,
      }),
    );
    expect(AGENT_STOP_FAILED_TEXT).toBe("The agent could not be stopped.");
    const back = await screen.findByTestId("dds-transient");
    expect(back).toHaveAttribute("data-turn-id", "turn-1");
    expect(screen.getByTestId("dds-transient-status")).toHaveTextContent("reading a project file");
    expect(screen.getByTestId("dds-transient-cancel")).toBeInTheDocument();
    // The tool list of the contribution is back too.
    await userEvent.click(screen.getByTestId("dds-transient-toggle"));
    expect(screen.getByTestId("dds-transient-status")).toHaveTextContent("read_file");
    const records = cancelRecords();
    expect(records.map((r) => r.level)).toEqual(["WARN"]);
    expect(records[0].fields).toMatchObject({ turnId: "turn-1" });
  });
});
