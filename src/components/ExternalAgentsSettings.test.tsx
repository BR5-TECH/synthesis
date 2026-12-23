import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { ExternalAgentsSettings } from "./ExternalAgentsSettings";
import { freeName } from "./externalAgentsText";
import type { ExternalConnections } from "../types";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
let changed: (() => void) | null = null;
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: (event: { payload: unknown }) => void) => {
    if (name === "external-connections-changed") changed = () => handler({ payload: {} });
    return Promise.resolve(() => {});
  },
}));

const TOKEN = "ab".repeat(32);
const URL = "http://127.0.0.1:52110/mcp";
let state: ExternalConnections;
/** What a command answers in place of its normal answer. */
let refusals: Record<string, string>;
const calls = (command: string) =>
  invokeMock.mock.calls.filter(([name]) => name === command).map(([, args]) => args);

const connection = (name: string, lastUsedAt: string | null = null) => ({
  id: `id-${name}`,
  name,
  createdAt: "2026-12-01T10:00:00Z",
  lastUsedAt,
});

beforeEach(() => {
  changed = null;
  refusals = {};
  state = { url: URL, portState: "ok", savedPort: 52110, connections: [] };
  invokeMock.mockReset();
  invokeMock.mockImplementation((command: string, args: Record<string, string>) => {
    if (refusals[command]) return Promise.reject(refusals[command]);
    switch (command) {
      case "append_log_records":
        return Promise.resolve(undefined);
      case "list_external_connections":
        return Promise.resolve(state);
      case "create_external_connection": {
        const made = connection(args.name);
        state = { ...state, connections: [...state.connections, made] };
        return Promise.resolve({ connection: made, token: TOKEN, url: URL });
      }
      case "remove_external_connection":
        state = { ...state, connections: state.connections.filter((c) => c.id !== args.id) };
        return Promise.resolve(null);
      case "save_current_external_port":
        state = { ...state, portState: "ok" };
        return Promise.resolve(state);
      default:
        return Promise.reject(new Error(`unexpected command ${command}`));
    }
  });
});

afterEach(cleanup);

const logged = () => JSON.stringify(calls("append_log_records"));

describe("External agents section", () => {
  it("EXU-FR-JAJW, EXU-FR-UQTF, EXU-FR-FOSH, EXU-FR-CTXY, EXU-FR-PMYY, EXU-FR-ATLD, EXU-FR-ODPT: connects an agent and shows its token one time", async () => {
    const user = userEvent.setup();
    const copied = vi.spyOn(navigator.clipboard, "writeText");
    render(<ExternalAgentsSettings />);
    expect(await screen.findByText("No external agent is connected.")).toBeVisible();
    expect(screen.getByText(/Agents on this computer only/)).toBeVisible();

    const opener = screen.getByRole("button", { name: "Connect an agent" });
    await user.click(opener);
    const dialog = screen.getByRole("dialog", { name: "Connect an agent" });
    expect(within(dialog).getByLabelText("Name")).toHaveValue("synthesis");
    await user.click(within(dialog).getByRole("button", { name: "Create" }));

    const command = `claude mcp add --transport http synthesis ${URL} --header "Authorization: Bearer ${TOKEN}"`;
    expect(await within(dialog).findByText(command)).toBeVisible();
    expect(within(dialog).getByText(/does not show the token again/)).toBeVisible();
    for (const [label, value] of [
      ["Claude Code", command],
      ["URL", URL],
      ["Token", TOKEN],
    ]) {
      await user.click(within(dialog).getByRole("button", { name: `Copy ${label}` }));
      await waitFor(() => expect(copied).toHaveBeenLastCalledWith(value));
    }
    // A click outside keeps the token on the screen.
    await user.click(dialog.parentElement as HTMLElement);
    expect(dialog).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Done" }));
    expect(screen.queryByText(command)).toBeNull();
    expect(opener).toHaveFocus();
    expect(screen.getByRole("listitem", { name: "synthesis" })).toHaveTextContent("Not used yet");
    expect(logged()).not.toContain(TOKEN);
  });

  it("EXU-FR-RAGG: a refused name keeps the dialog open and says why", async () => {
    const user = userEvent.setup();
    render(<ExternalAgentsSettings />);
    await user.click(await screen.findByRole("button", { name: "Connect an agent" }));
    for (const [code, text] of [
      ["invalid_name", "Use 1 to 40 letters, digits, hyphens, or underscores."],
      ["duplicate_name", "Another connection or an agent has this name."],
    ]) {
      refusals = { create_external_connection: code };
      await user.click(screen.getByRole("button", { name: "Create" }));
      expect(await screen.findByText(text)).toBeVisible();
    }
    expect(freeName(["Synthesis", "synthesis-2"])).toBe("synthesis-3");
  });

  it("EXU-FR-IRRN, EXU-FR-APBT, EXU-FR-SKKU: lists each connection, follows its use, and removes it", async () => {
    const user = userEvent.setup();
    state = { ...state, connections: [connection("claude"), connection("codex")] };
    render(<ExternalAgentsSettings />);
    const row = await screen.findByRole("listitem", { name: "claude" });
    expect(row).toHaveTextContent("Created 1 Dec 2026");
    expect(row).toHaveTextContent("Not used yet");

    const used = new Date(Date.now() - 3 * 60_000).toISOString();
    state = { ...state, connections: [connection("claude", used), connection("codex")] };
    changed?.();
    expect(await screen.findByText(/Last used 3m ago/)).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Remove claude" }));
    const dialog = screen.getByRole("dialog", { name: "Remove external agent" });
    expect(dialog).toHaveTextContent(
      "Remove claude? The agent that uses it loses its access at once.",
    );
    await user.click(within(dialog).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(screen.queryByRole("listitem", { name: "claude" })).toBeNull());
    expect(calls("remove_external_connection")).toEqual([
      expect.objectContaining({ id: "id-claude" }),
    ]);
    expect(screen.getByRole("listitem", { name: "codex" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Connect an agent" })).toHaveFocus();
  });

  it("EXU-FR-SBLD: offers a new port while another program has the saved one", async () => {
    const user = userEvent.setup();
    state = { ...state, portState: "in_use", connections: [connection("claude")] };
    render(<ExternalAgentsSettings />);
    expect(await screen.findByText(/Another program uses port 52110/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Use a new port" }));
    await waitFor(() => expect(screen.queryByText(/Another program uses port/)).toBeNull());
  });

  it("EXU-FR-BCHN, EXU-FR-ANUS: says that the service did not start, and shows a failure over the list", async () => {
    const user = userEvent.setup();
    state = { ...state, url: null, portState: "unavailable", connections: [connection("claude")] };
    refusals = { remove_external_connection: "store_failed" };
    render(<ExternalAgentsSettings />);
    expect(await screen.findByText(/The connection service did not start/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Remove claude" }));
    await user.click(
      within(screen.getByRole("dialog")).getByRole("button", { name: "Remove" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent("The settings could not be saved.");
    expect(screen.getByRole("listitem", { name: "claude" })).toBeVisible();
  });
});
