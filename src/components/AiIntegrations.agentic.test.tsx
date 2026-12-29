import {
  afterEach,
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from "vitest";
import {
  cleanup,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetLogBufferForTest } from "../logging";

import { type AgenticIntegration, type AgenticVendorId, AI_ERRORS } from "../types";
import {
  AGENTIC_ALL,
  AGENTIC_NAMES,
  BothLevels,
  agenticIntegration,
  agenticLevel,
  argsOfFor,
  backendFor,
  cliVerified,
  commandsFor,
} from "../test/aiIntegrationsFixtures";
import { a2aBackend } from "../test/protocolBackendFixtures";

// The section reaches the backend only through `invoke`; mock the bridge so
// jsdom never needs the Tauri runtime — and so no test can spawn a real CLI or
// make a real request.
const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));

const backend = backendFor(invokeMock);
const commands = commandsFor(invokeMock);
const argsOf = argsOfFor(invokeMock);

beforeEach(() => {
  invokeMock.mockReset();
  // AII-FR-OTQY logs when a read-only tab opens. The flush timer must not
  // go to the next test.
  resetLogBufferForTest();
});

afterEach(cleanup);

// ---------------------------------------------------------------------------
// The Agentic level
// ---------------------------------------------------------------------------

describe("the Agentic level", () => {
  it("AII-FR-16 AII-FR-49: renders the CLI fields of each tab in one strip", async () => {
    // AII-FR-16 / AIC-FR-25: every tab is a CLI tab, with a binary field and
    // no endpoint fields.
    backend();
    render(<BothLevels />);
    const user = userEvent.setup();
    await agenticLevel().findByRole("tab", { name: /Claude Code/ });

    for (const vendor of AGENTIC_ALL) {
      await user.click(
        agenticLevel().getByRole("tab", {
          name: new RegExp(AGENTIC_NAMES[vendor]),
        }),
      );
      const panel = await screen.findByTestId(`agentic-panel-${vendor}`);

      expect(within(panel).getByLabelText("Binary")).toBeInTheDocument();
      expect(within(panel).queryByLabelText("Base URL")).not.toBeInTheDocument();
      // Mistral Vibe alone holds an API key.
      expect(within(panel).queryAllByLabelText("API key")).toHaveLength(
        vendor === "mistral_vibe" ? 1 : 0,
      );

      // The common rows are in the same order in every tab.
      const rows = [
        within(panel).getByTestId("agentic-status"),
        within(panel).getByRole("combobox", { name: "Model" }),
        within(panel).getByRole("button", { name: /use this integration/i }),
      ];
      expect(
        within(panel).getByRole("button", { name: "Verify" }),
      ).toBeInTheDocument();
      for (let i = 0; i < rows.length - 1; i++) {
        expect(
          rows[i].compareDocumentPosition(rows[i + 1]) &
            Node.DOCUMENT_POSITION_FOLLOWING,
        ).toBeTruthy();
      }
    }
  });

  it("detects a binary for a CLI tab with no stored path (AII-FR-17)", async () => {
    // AII-FR-17.
    backend(
      {},
      { detect_agentic_cli_binary: () => ({ path: "/opt/homebrew/bin/claude" }) },
    );
    render(<BothLevels />);

    await waitFor(() =>
      expect(agenticLevel().getByLabelText("Binary")).toHaveValue(
        "/opt/homebrew/bin/claude",
      ),
    );
    await waitFor(() =>
      expect(agenticLevel().getByTestId("agentic-status")).toHaveTextContent(
        /Detected — verify this path before use/i,
      ),
    );
  });

  it("says so when detection finds nothing (AII-FR-17)", async () => {
    backend();
    render(<BothLevels />);
    await waitFor(() =>
      expect(agenticLevel().getByTestId("agentic-status")).toHaveTextContent(
        /No binary found/i,
      ),
    );
    expect(agenticLevel().getByLabelText("Binary")).toHaveValue("");
  });

  it("discards an abandoned candidate when the tab is left (AII-FR-18, AII-FR-21, AII-FR-22)", async () => {
    // AII-FR-18 / FR-21 / FR-22.
    backend();
    render(<BothLevels />);
    const user = userEvent.setup();

    await user.type(
      await agenticLevel().findByLabelText("Binary"),
      "/my/own/claude",
    );

    await user.click(agenticLevel().getByRole("tab", { name: /Codex/ }));
    await user.click(agenticLevel().getByRole("tab", { name: /Claude Code/ }));

    expect(await agenticLevel().findByLabelText("Binary")).toHaveValue("");
    expect(commands()).not.toContain("verify_agentic_integration");
  });

  it("commits a CLI path on a successful verification (AII-FR-20, AII-FR-21, AII-FR-49, AII-FR-RNSO)", async () => {
    // AII-FR-20 / FR-21 / FR-49. Codex on its Login folder sub-tab rather than
    // Claude Code, because the payload under test is the credential-free one:
    // a path and the mode, with no token value of any kind riding along.
    backend(
      {},
      {
        verify_agentic_integration: (args) =>
          cliVerified(
            args?.vendor as AgenticVendorId,
            (args?.config as { path: string }).path,
          ),
      },
    );
    render(<BothLevels />);
    const user = userEvent.setup();

    await user.click(await agenticLevel().findByRole("tab", { name: /Codex/ }));
    await user.type(
      await agenticLevel().findByLabelText("Binary"),
      "/usr/bin/codex",
    );
    await user.click(agenticLevel().getByRole("button", { name: "Verify" }));

    await waitFor(() =>
      expect(agenticLevel().getByTestId("agentic-status")).toHaveTextContent(
        /verified · 2\.1\.4/,
      ),
    );
    expect(argsOf("verify_agentic_integration")).toEqual({
      vendor: "codex",
      config: { path: "/usr/bin/codex", authMode: "login_folder" },
    });
  });

  it("names a CLI failure on the status line and leaves the stored path (AII-FR-20, AII-FR-21)", async () => {
    backend(
      {
        agentic: [
          cliVerified("claude_code", "/usr/bin/claude"),
          ...AGENTIC_ALL.slice(1).map((v) => agenticIntegration(v)),
        ],
      },
      {
        verify_agentic_integration: () => {
          throw AI_ERRORS.notTheExpectedCli;
        },
      },
    );
    render(<BothLevels />);
    const user = userEvent.setup();

    const field = await agenticLevel().findByLabelText("Binary");
    await user.clear(field);
    await user.type(field, "/bin/ls");
    await user.click(agenticLevel().getByRole("button", { name: "Verify" }));

    await waitFor(() =>
      expect(agenticLevel().getByTestId("agentic-status")).toHaveTextContent(
        /not this vendor's CLI/i,
      ),
    );
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    // The stored path is exactly what it was: a failed verification commits
    // nothing, so leaving the tab and returning shows it again.
    await user.click(agenticLevel().getByRole("tab", { name: /Codex/ }));
    await user.click(agenticLevel().getByRole("tab", { name: /Claude Code/ }));
    expect(await agenticLevel().findByLabelText("Binary")).toHaveValue(
      "/usr/bin/claude",
    );
  });

  it("clears the displayed version when a verified tab is edited (AII-FR-22)", async () => {
    // AII-FR-22: the version belongs to the configuration that verified. Leaving
    // it on screen beside an edited path would claim something untrue of what is
    // shown — and the edit itself must invoke nothing.
    backend({
      agentic: [
        cliVerified("claude_code", "/usr/bin/claude"),
        ...AGENTIC_ALL.slice(1).map((v) => agenticIntegration(v)),
      ],
    });
    render(<BothLevels />);
    const user = userEvent.setup();

    const status = await agenticLevel().findByTestId("agentic-status");
    expect(status).toHaveTextContent(/verified · 2\.1\.4/);

    const before = commands().length;
    await user.type(agenticLevel().getByLabelText("Binary"), "-x");
    expect(agenticLevel().getByTestId("agentic-status")).toHaveTextContent(
      /Not verified/i,
    );
    expect(agenticLevel().getByTestId("agentic-status")).not.toHaveTextContent(
      "2.1.4",
    );
    expect(commands().length).toBe(before);
  });

});

describe("the Agentic level", () => {
  it("hands the single active marker across tabs (AII-FR-25)", async () => {
    // AII-FR-25: one active choice spans every CLI vendor.
    let list: AgenticIntegration[] = [
      cliVerified("claude_code", "/usr/bin/claude", { active: true }),
      cliVerified("codex", "/usr/bin/codex"),
      agenticIntegration("opencode"),
    ];
    backend(
      { agentic: list },
      {
        list_agentic_integrations: () => list,
        detect_agentic_cli_binary: () => ({ path: null }),
        set_active_agentic_integration: (args) => {
          list = list.map((i) => ({ ...i, active: i.vendor === args?.vendor }));
          return list;
        },
      },
    );
    render(<BothLevels />);
    const user = userEvent.setup();

    expect(
      await agenticLevel().findByTestId("agentic-active-marker"),
    ).toBeInTheDocument();

    await user.click(
      agenticLevel().getByRole("tab", { name: /Codex/ }),
    );
    await user.click(
      await agenticLevel().findByRole("button", {
        name: /use this integration/i,
      }),
    );
    await waitFor(() =>
      expect(
        agenticLevel().getByTestId("agentic-active-marker"),
      ).toBeInTheDocument(),
    );

    // The CLI tab offers its activation control again.
    await user.click(agenticLevel().getByRole("tab", { name: /Claude Code/ }));
    expect(
      await agenticLevel().findByRole("button", {
        name: /use this integration/i,
      }),
    ).toBeEnabled();
  });

  it("does not re-detect a path the author just cleared (AII-FR-26, AII-FR-17, AII-FR-29)", async () => {
    // AII-FR-26: re-detecting would immediately refill the field the author just
    // emptied, undoing the action they took.
    let list = [
      cliVerified("claude_code", "/usr/bin/claude"),
      ...AGENTIC_ALL.slice(1).map((v) => agenticIntegration(v)),
    ];
    backend(
      { agentic: list },
      {
        list_agentic_integrations: () => list,
        detect_agentic_cli_binary: () => ({ path: "/usr/bin/claude" }),
        clear_agentic_integration: () => {
          list = AGENTIC_ALL.map((v) => agenticIntegration(v));
          return list;
        },
      },
    );
    render(<BothLevels />);
    const user = userEvent.setup();

    await user.click(
      await agenticLevel().findByRole("button", { name: /clear/i }),
    );
    await waitFor(() =>
      expect(agenticLevel().getByTestId("agentic-empty")).toBeInTheDocument(),
    );
    expect(agenticLevel().getByLabelText("Binary")).toHaveValue("");
    expect(commands()).not.toContain("detect_agentic_cli_binary");
  });

  it("AII-FR-27: reports each degradation while keeping its configuration", async () => {
    // AII-FR-27: a binary that is gone, and a credential that can no longer
    // be read.
    backend({
      agentic: [
        cliVerified("claude_code", "/usr/bin/claude", { state: "missing" }),
        cliVerified("codex", "/usr/bin/codex", {
          state: "key_unavailable",
          keyState: "unavailable",
        }),
        agenticIntegration("opencode"),
      ],
    });
    render(<BothLevels />);
    const user = userEvent.setup();

    expect(await agenticLevel().findByTestId("agentic-status")).toHaveTextContent(
      /no longer at this path/i,
    );
    expect(agenticLevel().getByLabelText("Binary")).toHaveValue(
      "/usr/bin/claude",
    );
    expect(
      agenticLevel().getByRole("button", { name: /use this integration/i }),
    ).toBeDisabled();

    await user.click(
      agenticLevel().getByRole("tab", { name: /Codex/ }),
    );
    expect(await agenticLevel().findByTestId("agentic-status")).toHaveTextContent(
      /can no longer be read/i,
    );
    expect(agenticLevel().getByLabelText("Binary")).toHaveValue("/usr/bin/codex");
    expect(
      agenticLevel().getByRole("button", { name: /use this integration/i }),
    ).toBeDisabled();
  });

  it("fills the binary field from the file picker, and leaves it alone when dismissed (AII-FR-18)", async () => {
    backend(
      {},
      { browse_for_file: () => ({ selected: { path: "/picked/claude" } }) },
    );
    render(<BothLevels />);
    const user = userEvent.setup();

    await user.click(
      await agenticLevel().findByRole("button", { name: /browse/i }),
    );
    await waitFor(() =>
      expect(agenticLevel().getByLabelText("Binary")).toHaveValue(
        "/picked/claude",
      ),
    );

    backend({}, { browse_for_file: () => "cancelled" });
    await user.click(agenticLevel().getByRole("button", { name: /browse/i }));
    expect(agenticLevel().getByLabelText("Binary")).toHaveValue("/picked/claude");
  });
});

describe("the Protocol backends part of the Agentic level", () => {
  it("AII-FR-RVKD: the part stands below the tab strip and the open panel, and neither changes the other", async () => {
    backend({ protocolBackends: [a2aBackend()] });
    render(<BothLevels />);
    const user = userEvent.setup();
    const part = await agenticLevel().findByTestId("protocol-backends");
    const strip = agenticLevel().getByRole("tablist", { name: "Agentic AI" });
    const panel = await screen.findByTestId("agentic-panel-claude_code");
    const after = Node.DOCUMENT_POSITION_FOLLOWING;
    expect(strip.compareDocumentPosition(part) & after).toBeTruthy();
    expect(panel.compareDocumentPosition(part) & after).toBeTruthy();
    expect(panel.contains(part)).toBe(false);

    // A tab change keeps the part and its rows, and reads the list no more.
    await within(part).findByTestId("protocol-backend-pab-a2a");
    await user.click(agenticLevel().getByRole("tab", { name: /Codex/ }));
    await screen.findByTestId("agentic-panel-codex");
    expect(agenticLevel().getByTestId("protocol-backend-pab-a2a")).toBeInTheDocument();
    expect(commands().filter((c) => c === "list_protocol_backends")).toHaveLength(1);

    // Opening and closing a backend leaves the open tab as it was.
    await user.click(agenticLevel().getByTestId("protocol-backend-pab-a2a"));
    await user.click(screen.getByRole("button", { name: "Done" }));
    expect(agenticLevel().getByRole("tab", { name: /Codex/ })).toHaveAttribute("aria-selected", "true");
  });
});
