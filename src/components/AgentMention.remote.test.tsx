/** Remote agents in the tag picker and in the chrome roster (`AGT-agents.md`). */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
  emit: () => Promise.resolve(),
}));

import { resetLogBufferForTest } from "../logging";
import { readProjectAgents, resetAgentRegistry } from "../state/agentRegistry";
import { otherCommand } from "../test/invokeMocks";
import type { ProjectAgent } from "../types";
import { matchingEntries, MentionPicker } from "./AgentMention";
import { AgentsChromeControl } from "./Agents";

const local = {
  agent: { id: "g", nickname: "gerald", title: "", modelId: "m", reasoning: null },
  scope: "builtin",
  availability: "ready",
} as unknown as ProjectAgent;

const remote = (nickname: string, reason: "needs_token" | null = null) =>
  ({
    agent: { id: `remote:a1:${nickname}`, nickname, title: "Translator", modelId: "", remote: { level: "talk", reason } },
    scope: "remote",
    availability: reason ? "remote_unavailable" : "ready",
  }) as unknown as ProjectAgent;

const agents = [local, remote("polyglot"), remote("locked", "needs_token")];

beforeEach(() => {
  resetLogBufferForTest();
  resetAgentRegistry();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) =>
    cmd === "list_project_agents" ? Promise.resolve(agents) : otherCommand(cmd),
  );
});

afterEach(cleanup);

it("AGT-FR-TZGQ: the picker and @all reach a remote agent that can answer, and its row says Remote", () => {
  const all = matchingEntries(agents, "")[0];
  expect(all.kind === "all" && all.nicknames).toEqual(["gerald", "polyglot"]);
  render(<MentionPicker agents={agents} query="" highlight={0} onChoose={() => {}} />);
  const option = (name: string) => screen.getByRole("option", { name: new RegExp(`^@${name}`) });
  expect(option("polyglot")).toHaveTextContent("Remote Translator");
  expect(option("polyglot")).toBeEnabled();
  expect(option("locked")).toHaveTextContent("Remote This agent needs a token.");
  expect(option("locked")).toBeDisabled();
  expect(option("gerald")).not.toHaveTextContent("Remote");
});

it("AGT-FR-ELJX: the chrome roster does not list a remote agent, and publishes it for the tags", async () => {
  render(
    <AgentsChromeControl
      open
      onOpenChange={() => {}}
      onOverlayOpening={() => {}}
      onOpenAgentInSettings={() => {}}
      onOpenProjectSettings={() => {}}
    />,
  );
  await userEvent.setup().hover(await screen.findByRole("button", { name: "Agents (1)" }));
  expect(screen.getAllByTestId("agents-roster-row")).toHaveLength(1);
  expect(readProjectAgents()).toHaveLength(3);
});
