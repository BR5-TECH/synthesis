import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetLogBufferForTest } from "../logging";
import type { TicketSearchState } from "../types";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
type Handler = (event: { payload: unknown }) => void;
const listeners = new Set<Handler>();
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: Handler) => {
    if (name === "ticket-search-changed") listeners.add(handler);
    return Promise.resolve(() => listeners.delete(handler));
  },
  emit: () => Promise.resolve(),
}));

import { ProjectTicketSearch } from "./ProjectTicketSearch";

const OFF: TicketSearchState = {
  enabled: false,
  ticketCount: 0,
  lastSuccessAt: null,
  complete: false,
  lastError: null,
  updating: false,
};

let state: TicketSearchState;
let refusal: string | null;

beforeEach(() => {
  resetLogBufferForTest();
  listeners.clear();
  invokeMock.mockReset();
  state = OFF;
  refusal = null;
  invokeMock.mockImplementation(async (cmd: string, args?: { enabled: boolean }) => {
    if (cmd === "get_ticket_search_state") return state;
    if (cmd === "set_ticket_search_enabled") {
      if (refusal) throw new Error(refusal);
      state = { ...OFF, enabled: args!.enabled, updating: args!.enabled };
      return state;
    }
    if (cmd === "append_log_records") return undefined;
    throw new Error(`unexpected command ${cmd}`);
  });
});
afterEach(cleanup);

/** The switch, after the first read of the state. */
async function ready() {
  const control = screen.getByRole("switch", { name: "Ticket search" });
  await waitFor(() => expect(control).toBeEnabled());
  return control;
}

describe("Ticket search setting", () => {
  it("SET-FR-SJZW, SET-FR-WZPH: off by default, with the statement of the risk and no index state", async () => {
    render(<ProjectTicketSearch />);
    expect(await ready()).not.toBeChecked();
    expect(screen.getByText(/person who can open an issue/)).toHaveTextContent(
      /turns that start by themselves.*this machine only.*Off deletes the stored tickets/,
    );
    expect(screen.queryByTestId("ticket-search-state")).not.toBeInTheDocument();
  });

  it("SET-FR-WZPH: a change persists at once, and a refused write keeps the previous state", async () => {
    const user = userEvent.setup();
    render(<ProjectTicketSearch />);
    const control = await ready();

    await user.click(control);
    await waitFor(() => expect(control).toBeChecked());
    await waitFor(() => expect(control).toBeEnabled());
    expect(invokeMock).toHaveBeenCalledWith("set_ticket_search_enabled", { enabled: true });

    refusal = "store unavailable";
    await user.click(control);
    expect(await screen.findByRole("alert")).toHaveTextContent("store unavailable");
    expect(control).toBeChecked();
  });

  it("SET-FR-TOYV: the state of the index shows and follows the change event", async () => {
    state = { ...OFF, enabled: true, updating: true };
    render(<ProjectTicketSearch />);
    const shown = await screen.findByTestId("ticket-search-state");
    expect(shown).toHaveTextContent("0 tickets. Last successful update: never.");
    expect(shown).toHaveTextContent("The index is not complete. An update is running.");

    const at = "2026-12-30T10:00:00Z";
    state = {
      ...state,
      ticketCount: 1,
      lastSuccessAt: at,
      complete: true,
      updating: false,
      lastError: { code: "github_unreachable", message: "GitHub did not answer." },
    };
    await act(async () => listeners.forEach((changed) => changed({ payload: null })));

    await waitFor(() =>
      expect(shown).toHaveTextContent(
        `1 ticket. Last successful update: ${new Date(at).toLocaleString()}.`,
      ),
    );
    expect(shown).toHaveTextContent("The index is complete.");
    expect(shown).not.toHaveTextContent("An update is running");
    expect(screen.getByRole("alert")).toHaveTextContent(
      "The last update failed: GitHub did not answer.",
    );
  });
});
