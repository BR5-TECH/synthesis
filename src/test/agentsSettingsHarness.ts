/**
 * The records and the backend of the tests of the two Agents sections of the
 * settings (`AGT-agents.md`). Each test file mocks the Tauri modules itself.
 */
import type { Mock } from "vitest";

import type { Agent, AiApiCatalog, ProjectAgent } from "../types";

export function agent(over: Partial<Agent> & { id: string; nickname: string }): Agent {
  return {
    title: "",
    modelId: "anthropic/claude-opus-5",
    instructions: "",
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    reasoning: null,
    ...over,
  };
}

export function enrolled(
  a: Agent,
  availability: ProjectAgent["availability"] = "ready",
  scope: ProjectAgent["scope"] = "project",
): ProjectAgent {
  return { agent: a, scope, availability };
}

// The keychain-free shape these surfaces actually read: no `keyState`, no
// `maskedHint`, nothing that could only be known by opening the keychain.
export function integration(over: Partial<AiApiCatalog> & { provider: AiApiCatalog["provider"] }): AiApiCatalog {
  return {
    displayName: over.provider === "openrouter" ? "OpenRouter" : over.provider,
    state: "verified",
    models: [
      { id: "anthropic/claude-opus-5", label: "Claude Opus 5" },
      {
        id: "reasoner",
        label: "Reasoner",
        reasoning: {
          mandatory: false,
          supportedEfforts: ["high", "medium", "low"],
        },
      },
    ],
    ...over,
  };
}

export interface Backend {
  projectAgents: ProjectAgent[];
  agents: Agent[];
  integrations: AiApiCatalog[];
  calls: { cmd: string; args: unknown }[];
  createError?: string;
}

function wire(invokeMock: Mock, b: Backend) {
  invokeMock.mockImplementation(async (cmd: string, args: unknown) => {
    b.calls.push({ cmd, args });
    switch (cmd) {
      case "list_project_agents":
        return b.projectAgents;
      case "list_personal_agents":
        return b.agents.map((a) => enrolled(a, "ready", "personal"));
      case "get_active_ai_api_catalog": {
        // The provider active for the open project: the first verified record.
        const catalog = b.integrations.find((i) => i.state === "verified") ?? null;
        return {
          resolution: catalog ? "inherited" : "none_configured",
          catalog,
        };
      }
      case "list_agent_turns":
        return [];
      // AGT-FR-KVDA: a Project agent's editor reads the project skills.
      case "list_project_skills":
        return [];
      // The log flush runs in the background of every surface.
      case "append_log_records":
        return undefined;
      case "create_agent": {
        if (b.createError) throw b.createError;
        const { draft } = args as { draft: Agent };
        return agent({ ...draft, id: "new" });
      }
      case "update_agent": {
        const { id, draft } = args as { id: string; draft: Agent };
        return agent({ ...draft, id });
      }
      case "delete_agent": {
        const { scope, id } = args as { scope: "project" | "personal"; id: string };
        if (scope === "personal") {
          b.agents = b.agents.filter((a) => a.id !== id);
          return b.agents.map((a) => enrolled(a, "ready", "personal"));
        }
        b.projectAgents = b.projectAgents.filter((p) => p.agent.id !== id);
        return b.projectAgents.filter((p) => p.scope === "project");
      }
      default:
        throw new Error(`unexpected invoke ${cmd}`);
    }
  });
}

export function agentsBackend(invokeMock: Mock, over: Partial<Backend> = {}): Backend {
  const b: Backend = {
    projectAgents: [],
    agents: [],
    integrations: [integration({ provider: "openrouter" })],
    calls: [],
    ...over,
  };
  wire(invokeMock, b);
  return b;
}

export const calls = (b: Backend, cmd: string) => b.calls.filter((c) => c.cmd === cmd);
