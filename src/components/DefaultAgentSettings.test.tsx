/** The default agent in the Settings window (`AGT-agents.md`). */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}));

import { resetLogBufferForTest } from "../logging";
import { resetAgentRegistry } from "../state/agentRegistry";
import { otherCommand } from "../test/invokeMocks";
import { GlobalSettings, Settings } from "../test/settingsHarness";
import type { DefaultAgent } from "../types";

let found: DefaultAgent;
let calls: [string, Record<string, unknown>][] = [];

beforeEach(() => {
  resetLogBufferForTest();
  resetAgentRegistry();
  calls = [];
  found = {
    agent: {
      id: "gerald",
      nickname: "Gerald",
      title: "Lead",
      modelId: "m1",
      instructions: "Be brief.",
      createdAt: "",
      updatedAt: "",
      reasoning: null,
    },
    projectModel: null,
  };
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    calls.push([cmd, args]);
    switch (cmd) {
      case "load_default_agent":
        return Promise.resolve(found);
      case "get_active_ai_api_catalog":
        return Promise.resolve({
          resolution: "inherited",
          catalog: {
            provider: "openrouter",
            displayName: "OpenRouter",
            state: "verified",
            models: [
              { id: "m1", label: "Model one" },
              { id: "m2", label: "Model two" },
            ],
          },
        });
      case "list_voice_ai_integrations":
        return Promise.resolve({ active: null, integrations: [] });
      case "list_voice_ai_voices":
        return Promise.resolve([]);
      case "list_project_skills":
        return Promise.resolve([
          { path: ".synthesis/skills/a/SKILL.md", ecosystem: "synthesis", name: "a", description: "" },
          { path: ".claude/skills/b/SKILL.md", ecosystem: "claude", name: "b", description: "" },
        ]);
      case "update_agent":
        return Promise.resolve(found.agent);
      case "save_project_default_model":
        return Promise.resolve(found);
      case "list_project_agents":
        return Promise.resolve([]);
      default:
        return otherCommand(cmd);
    }
  });
});
afterEach(cleanup);

const called = (cmd: string) => calls.filter(([name]) => name === cmd).map(([, args]) => args);

describe("the default agent in Settings", () => {
  it("AGT-FR-HKEO, AGT-FR-ONKO, AGT-FR-XVNH: the section edits Gerald in place, with each skill on until it is turned off", async () => {
    render(<GlobalSettings sectionRequest={{ section: "global/gerald", nonce: 1 }} />);
    const form = await screen.findByTestId("default-agent-form");
    expect(within(form).queryByTestId("agent-nickname")).toBeNull();
    expect(screen.queryByTestId("agent-delete")).toBeNull();
    const title = within(form).getByTestId("agent-title");
    expect(title).toHaveValue("Lead");
    await userEvent.type(title, "er");
    const skills = await within(form).findAllByTestId("agent-skill-option");
    expect(skills.map((s) => within(s).getByRole("checkbox"))).toHaveLength(2);
    const project = within(skills[1]).getByRole("checkbox");
    expect(project).toBeChecked();
    await userEvent.click(project);
    await userEvent.click(within(form).getByRole("button", { name: "Save" }));
    expect(await within(form).findByText("Saved")).toBeInTheDocument();
    expect(called("update_agent")).toEqual([
      {
        scope: "builtin",
        id: "gerald",
        draft: expect.objectContaining({
          nickname: "Gerald",
          title: "Leader",
          modelId: "m1",
          skills: [],
          disabledSkills: [".claude/skills/b/SKILL.md"],
        }),
      },
    ]);
  });

  it("AGT-FR-VKLU: a model that the provider does not offer is named with what corrects it", async () => {
    found.agent.modelId = "gone";
    render(<GlobalSettings sectionRequest={{ section: "global/gerald", nonce: 1 }} />);
    expect(await screen.findByTestId("default-agent-missing")).toHaveTextContent(
      "Choose another model",
    );
  });

  it("AGT-FR-UEVE: a project chooses another model, or the same as everywhere", async () => {
    render(
      <Settings
        contentRoot="/p"
        lineEndings="lf"
        onSelectLineEndings={() => {}}
        sectionRequest={{ section: "project/agents", nonce: 1 }}
      />,
    );
    const line = await screen.findByTestId("default-agent-project");
    await waitFor(() => expect(line).toHaveTextContent("Same as everywhere (Model one)"));
    await userEvent.click(within(line).getByTestId("default-agent-model"));
    await userEvent.click(await screen.findByRole("option", { name: /Model two/ }));
    await waitFor(() =>
      expect(called("save_project_default_model")).toEqual([
        { choice: { modelId: "m2", reasoning: null } },
      ]),
    );
  });
});
