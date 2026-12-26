// The Project Agents section of the project settings
// (`specifications/ui/AGT-agents.md` AGT-FR-22, AGT-FR-23).
//
// The backend is mocked at `invoke`, so every assertion is about what a surface
// renders and which operation it invokes. Whether an agent is *serviceable* (its
// provider verified, its model offered, its reasoning honoured) belongs to
// `AGR-agent-registry.md` and is covered by its own Rust tests.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetLogBufferForTest } from "../logging";
import { resetAgentRegistry } from "../state/agentRegistry";
import { agent, agentsBackend, calls, enrolled, type Backend } from "../test/agentsSettingsHarness";
import { ProjectAgents } from "./Agents";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

const backend = (over: Partial<Backend> = {}) => agentsBackend(invokeMock, over);

beforeEach(() => {
  invokeMock.mockReset();
  // The write signal is module-level, so one test's writes must not be served
  // to the next.
  resetAgentRegistry();
  resetLogBufferForTest();
});
afterEach(cleanup);

// ---------------------------------------------------------------------------
// AGT-FR-22, AGT-FR-23: the Project Agents section
// ---------------------------------------------------------------------------

describe("AGT-FR-22 / AGT-FR-23: the Project Agents section", () => {
  it("AGT-FR-22: lists only the Project agents of the roster, with an edit and a delete action each", async () => {
    const b = backend({
      agents: [agent({ id: "p1", nickname: "mine" })],
      projectAgents: [
        enrolled(agent({ id: "a2", nickname: "sec" })),
        enrolled(agent({ id: "a1", nickname: "arch" })),
        enrolled(agent({ id: "p1", nickname: "mine" }), "ready", "personal"),
      ],
    });
    render(<ProjectAgents />);
    await waitFor(() => expect(screen.getAllByTestId("agent-row")).toHaveLength(2));
    expect(calls(b, "list_project_agents")).toHaveLength(1);
    expect(calls(b, "list_personal_agents")).toHaveLength(0);
    expect(screen.getAllByTestId("agent-edit")).toHaveLength(2);
    expect(screen.getAllByTestId("agent-delete")).toHaveLength(2);
    expect(screen.getByTestId("agents-section")).toHaveAttribute("data-scope", "project");
    // AGT-FR-23: it says where its agents are saved and how they are shared.
    expect(screen.getByTestId("agents-section")).toHaveTextContent(/\.synthesis/);
  });

  it("AGT-FR-23, AGT-FR-19: creates a Project agent through the editor with the project scope", async () => {
    const b = backend({ projectAgents: [] });
    render(<ProjectAgents />);
    await screen.findByTestId("agents-empty");
    await userEvent.click(await screen.findByTestId("agent-create"));
    const editor = await screen.findByTestId("agent-editor");
    expect(editor).toHaveAccessibleName("New Project agent");
    await userEvent.type(within(editor).getByTestId("agent-nickname"), "arch");
    await userEvent.click(within(editor).getByTestId("agent-model"));
    await userEvent.click(await screen.findByRole("option", { name: /Claude Opus 5/ }));
    await userEvent.click(within(editor).getByTestId("agent-editor-confirm"));
    await waitFor(() => expect(calls(b, "create_agent")).toHaveLength(1));
    expect(calls(b, "create_agent")[0].args).toMatchObject({
      scope: "project",
      draft: { nickname: "arch" },
    });
  });

  it("AGT-FR-20: states what deleting a Project agent costs and deletes with the project scope", async () => {
    const b = backend({
      projectAgents: [enrolled(agent({ id: "a1", nickname: "arch" }))],
    });
    render(<ProjectAgents />);
    await userEvent.click(await screen.findByTestId("agent-delete"));
    const confirm = await screen.findByTestId("agent-delete-confirm");
    expect(confirm).toHaveTextContent(/removed from this project/);
    expect(confirm).toHaveTextContent(/every contributor/);
    await userEvent.click(within(confirm).getByTestId("agent-delete-confirm-ok"));
    await waitFor(() => expect(calls(b, "delete_agent")).toHaveLength(1));
    expect(calls(b, "delete_agent")[0].args).toEqual({ scope: "project", id: "a1" });
    await waitFor(() =>
      expect(screen.queryByTestId("agent-row")).not.toBeInTheDocument(),
    );
  });

  it("AGT-FR-23, AGT-FR-31: renders a first-class empty state for a project with no agent of its own", async () => {
    backend({ projectAgents: [] });
    render(<ProjectAgents />);
    expect(await screen.findByTestId("agents-empty")).toHaveTextContent(
      /no agents of its own/,
    );
    expect(screen.queryByTestId("agents-error")).not.toBeInTheDocument();
  });

  it("does not claim the project has no agent when the read failed", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "list_project_agents") throw "no_project_open";
      if (cmd === "list_agent_turns") return [];
      return [];
    });
    render(<ProjectAgents />);

    await screen.findByTestId("agents-error");
    expect(screen.queryByTestId("agents-empty")).not.toBeInTheDocument();
  });

  it("AGT-FR-22: states a degraded agent's reason and still offers to edit and delete it", async () => {
    // AGT-FR-PRVQ: availability is derived from the active provider's catalog,
    // and here none is configured.
    backend({
      integrations: [],
      projectAgents: [enrolled(agent({ id: "a1", nickname: "arch" }))],
    });
    render(<ProjectAgents />);
    expect(await screen.findByTestId("agent-row-warning")).toHaveTextContent(
      /No AI API provider is configured/,
    );
    expect(screen.getByTestId("agent-edit")).toBeInTheDocument();
    expect(screen.getByTestId("agent-delete")).toBeInTheDocument();
  });
});
