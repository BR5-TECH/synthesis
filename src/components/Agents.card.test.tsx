/**
 * The agent card section of the persona editor (`AGT-agents.md` AGT-FR-ULTK …
 * AGT-FR-YDLS), with fixed backend answers.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetLogBufferForTest } from "../logging";
import { notifyAgentRegistryChanged, resetAgentRegistry } from "../state/agentRegistry";
import { otherCommand } from "../test/invokeMocks";
import type { Agent, AgentCard, AgentDraft } from "../types";
import { PersonalAgents } from "./Agents";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

const CARD: AgentCard = {
  name: "arch",
  description: "Reviews structure.",
  edited: false,
  skills: [{ name: "Decomposition", description: "Splits an HLD." }],
};

let stored: Agent;
let drafts: AgentDraft[] = [];
/** What "regenerate agent card" answers: a card, or a refusal. */
let regenerated: AgentCard | string;

beforeEach(() => {
  resetAgentRegistry();
  resetLogBufferForTest();
  drafts = [];
  stored = {
    id: "a1",
    nickname: "arch",
    title: "Architect",
    modelId: "m1",
    instructions: "",
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    reasoning: null,
    card: CARD,
  };
  regenerated = { ...CARD, description: "A new description." };
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args?: { draft?: AgentDraft }) => {
    switch (cmd) {
      case "list_personal_agents":
        return Promise.resolve([{ agent: stored, scope: "personal", availability: "ready" }]);
      case "get_active_ai_api_catalog":
        return Promise.resolve({
          resolution: "inherited",
          catalog: {
            provider: "openrouter",
            displayName: "OpenRouter",
            state: "verified",
            models: [{ id: "m1", label: "Model one" }],
          },
        });
      case "update_agent":
        drafts.push(args?.draft as AgentDraft);
        return Promise.resolve(stored);
      case "regenerate_agent_card":
        return typeof regenerated === "string"
          ? Promise.reject(regenerated)
          : Promise.resolve({ ...stored, card: regenerated });
      default:
        return otherCommand(cmd);
    }
  });
});

afterEach(cleanup);

async function openEditor() {
  const user = userEvent.setup();
  render(<PersonalAgents />);
  await user.click(await screen.findByTestId("agent-edit"));
  const confirm = screen.getByTestId("agent-editor-confirm");
  await waitFor(() => expect(confirm).toBeEnabled());
  return { user, confirm };
}

const description = () => screen.getByTestId("agent-card-description");

describe("the agent card in the persona editor", () => {
  it("AGT-FR-ULTK, AGT-FR-NPWD: shows the stored card, and a save with no card change sends no card", async () => {
    const { user, confirm } = await openEditor();
    expect(screen.getByTestId("agent-card-name")).toHaveValue("arch");
    expect(description()).toHaveValue("Reviews structure.");
    expect(screen.getByLabelText("Skill 1 name")).toHaveValue("Decomposition");
    await user.click(confirm);
    await waitFor(() => expect(drafts).toHaveLength(1));
    expect(drafts[0].card).toBeNull();
  });

  it("AGT-FR-ULTK, AGT-FR-NPWD: a changed card goes with the save", async () => {
    const { user, confirm } = await openEditor();
    await user.click(screen.getByRole("button", { name: "Remove skill 1" }));
    await user.click(screen.getByRole("button", { name: "Add skill" }));
    await user.type(screen.getByLabelText("Skill 1 name"), "Gap analysis");
    await user.click(confirm);
    await waitFor(() => expect(drafts).toHaveLength(1));
    expect(drafts[0].card).toEqual({
      name: "arch",
      description: "Reviews structure.",
      skills: [{ name: "Gap analysis", description: "" }],
    });
  });

  it("AGT-FR-MZQI: an empty skill name disables confirm and states why", async () => {
    const { user, confirm } = await openEditor();
    await user.click(screen.getByRole("button", { name: "Add skill" }));
    expect(confirm).toBeDisabled();
    expect(screen.getByText("Enter a name.")).toBeInTheDocument();
  });

  it("AGT-FR-BEYV: a new agent shows no card fields and states when the card is made", async () => {
    const user = userEvent.setup();
    render(<PersonalAgents />);
    await user.click(await screen.findByTestId("agent-create"));
    expect(screen.getByTestId("agent-card-later")).toHaveTextContent("after you save");
    expect(screen.queryByTestId("agent-card-name")).toBeNull();
  });

  it("AGT-FR-CXWO: Regenerate card replaces the fields with the answer", async () => {
    const { user } = await openEditor();
    await user.type(description(), " My edit.");
    await user.click(screen.getByTestId("agent-card-regenerate"));
    await waitFor(() => expect(description()).toHaveValue("A new description."));
  });

  it("AGT-FR-CXWO: a failed regeneration shows inline and keeps the fields", async () => {
    regenerated = "card_generation_failed";
    const { user } = await openEditor();
    await user.type(description(), " My edit.");
    await user.click(screen.getByTestId("agent-card-regenerate"));
    expect(await screen.findByTestId("agent-card-failure")).toHaveTextContent(
      "The card could not be made. Try again.",
    );
    expect(description()).toHaveValue("Reviews structure. My edit.");
  });

  it.each([
    ["replaces unchanged fields", false, "A generated description."],
    ["keeps changed fields", true, "Reviews structure. My edit."],
  ])("AGT-FR-YDLS: a card made while the editor is open %s", async (_name, edit, shown) => {
    const { user } = await openEditor();
    if (edit) await user.type(description(), " My edit.");
    stored = { ...stored, card: { ...CARD, description: "A generated description." } };
    // The act waits for the read that the write signal starts.
    await act(async () => notifyAgentRegistryChanged());
    await screen.findByTestId("agent-card-name");
    await waitFor(() => expect(description()).toHaveValue(shown));
  });
});
