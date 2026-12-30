/**
 * Project settings → Remote agents (`RAS-remote-agents-settings.md`), against
 * fixed backend answers.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
type Handler = (event: { payload: unknown }) => void;
const listeners = new Map<string, Handler[]>();
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: Handler) => {
    listeners.set(name, [...(listeners.get(name) ?? []), handler]);
    return Promise.resolve(() => {
      listeners.set(name, (listeners.get(name) ?? []).filter((h) => h !== handler));
    });
  },
  emit: () => Promise.resolve(),
}));

import { resetLogBufferForTest } from "../logging";
import { otherCommand } from "../test/invokeMocks";
import type { RemoteAgent, RemoteAgentAddress } from "../types";
import { RemoteAgentsSettings } from "./RemoteAgentsSettings";

const agent = (name: string, over: Partial<RemoteAgent> = {}): RemoteAgent => ({
  key: name,
  name,
  description: `${name} does work`,
  cardName: name,
  skillId: null,
  inputModes: ["text/plain"],
  origin: "https://gateway.example.com",
  binding: "HTTP+JSON",
  streaming: true,
  enabled: true,
  approval: "ask",
  reason: null,
  ...over,
});

const address = (over: Partial<RemoteAgentAddress> = {}): RemoteAgentAddress => ({
  id: "a1",
  url: "https://gateway.example.com/catalog",
  trust: "trusted",
  origin: "https://gateway.example.com",
  hasToken: false,
  error: null,
  readAt: null,
  reading: false,
  agents: [agent("Reporter")],
  ...over,
});

let list: RemoteAgentAddress[];
/** Commands that refuse, by name, with the code they refuse with. */
let refuse: Record<string, string>;

/** The commands that change something, with their arguments. */
const changes = () =>
  invokeMock.mock.calls.filter(
    ([cmd]) => String(cmd).includes("remote_agent") && cmd !== "list_remote_agent_addresses",
  );

beforeEach(() => {
  resetLogBufferForTest();
  listeners.clear();
  invokeMock.mockReset();
  list = [address()];
  refuse = {};
  invokeMock.mockImplementation((cmd: string) => {
    if (refuse[cmd]) return Promise.reject(refuse[cmd]);
    if (cmd.includes("remote_agent")) return Promise.resolve(list);
    return otherCommand(cmd);
  });
});

afterEach(cleanup);

const blocks = () => screen.findAllByTestId("remote-address");

describe("RemoteAgentsSettings", () => {
  it("RAS-FR-KXTE, RAS-FR-OUVM, RAS-FR-FSGN: each agent shows with its settings or the reason that it cannot be used", async () => {
    list = [
      address({
        trust: "untrusted",
        agents: [
          agent("Reporter", { approval: "auto" }),
          agent("Record", { reason: "no_a2a_card", inputModes: [] }),
          agent("Moved", { reason: "untrusted_host", origin: "https://other.example.com" }),
        ],
      }),
    ];
    render(<RemoteAgentsSettings />);
    const [block] = await blocks();
    expect(within(block).getByRole("status")).toHaveTextContent("Not trusted on this computer");
    const [reporter, record, moved] = within(block).getAllByTestId("remote-agent");
    expect(reporter).toHaveTextContent("Reporter does work");
    expect(reporter).toHaveTextContent("Accepts text/plain");
    expect(reporter).toHaveTextContent("has no effect on this computer");
    expect(record).toHaveTextContent("This record has no A2A agent card.");
    expect(within(record).queryByRole("switch")).toBeNull();
    expect(within(record).queryByRole("combobox")).toBeNull();
    expect(
      within(moved).getByRole("button", { name: "Trust https://other.example.com…" }),
    ).toBeInTheDocument();
    // RAS-FR-NPJB: a token is set only for a trusted address.
    expect(within(block).queryByRole("button", { name: "Set token" })).toBeNull();
  });

  it("RAS-FR-KXTE, RAS-FR-IDRM, RAS-FR-NPJB: the switch, the approval, the trust and the token each write at once", async () => {
    const user = userEvent.setup();
    list = [address({ trust: "untrusted" })];
    render(<RemoteAgentsSettings />);
    await user.click(await screen.findByRole("switch", { name: "Use Reporter" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "Approval for Reporter" }), "auto");

    await user.click(screen.getByRole("button", { name: "Trust…" }));
    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveTextContent("https://gateway.example.com/catalog");
    expect(dialog).toHaveTextContent("your token for this address to this host");
    list = [address()];
    await user.click(within(dialog).getByRole("button", { name: "Trust" }));

    await user.click(await screen.findByRole("button", { name: "Set token" }));
    await user.type(screen.getByLabelText(/^Token for/), "secret-1");
    await user.click(screen.getByRole("button", { name: "Save token" }));

    expect(changes()).toEqual([
      ["set_remote_agent_setting", { addressId: "a1", key: "Reporter", enabled: false, approval: "ask" }],
      ["set_remote_agent_setting", { addressId: "a1", key: "Reporter", enabled: true, approval: "auto" }],
      [
        "trust_remote_agent_address",
        { addressId: "a1", url: "https://gateway.example.com/catalog", origin: null },
      ],
      ["set_remote_agent_token", { addressId: "a1", token: "secret-1" }],
    ]);
  });

  it("RAS-FR-QWLC: a refused address shows why and keeps the text, and a change event reads the list again", async () => {
    const user = userEvent.setup();
    refuse = { add_remote_agent_address: "invalid_url" };
    render(<RemoteAgentsSettings />);
    await blocks();
    const field = screen.getByRole("textbox", { name: "Address of an agent or a catalog" });
    await user.type(field, "http://far.example.com");
    await user.click(screen.getByRole("button", { name: "Add address" }));
    expect(await screen.findByTestId("remote-agents-add-error")).toHaveTextContent(
      "Use an https address. http works only for this computer.",
    );
    expect(field).toHaveValue("http://far.example.com");

    list = [];
    await act(async () => {
      for (const handler of listeners.get("remote-agents-changed") ?? []) handler({ payload: null });
    });
    expect(screen.queryByTestId("remote-address")).toBeNull();
    expect(screen.getByText(/^No remote agents yet/)).toBeInTheDocument();
  });

  it("RAS-FR-CYFS, RAS-FR-WGUC: a moved card asks for trust of its host, and a removal asks first", async () => {
    const user = userEvent.setup();
    const origin = "https://other.example.com";
    list = [address({ agents: [agent("Moved", { reason: "untrusted_host", origin })] })];
    render(<RemoteAgentsSettings />);
    await user.click(await screen.findByRole("button", { name: `Trust ${origin}…` }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Trust" }));

    await user.click(screen.getByRole("button", { name: "Remove" }));
    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveTextContent("its token is removed from this computer");
    expect(changes()).toHaveLength(1);
    await user.click(within(dialog).getByRole("button", { name: "Remove" }));

    expect(changes()).toEqual([
      [
        "trust_remote_agent_address",
        { addressId: "a1", url: "https://gateway.example.com/catalog", origin },
      ],
      ["remove_remote_agent_address", { addressId: "a1" }],
    ]);
  });
});
