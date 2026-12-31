import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { resetLogBufferForTest } from "../../logging";
import { resetAppPreferencesCache } from "../../state/appPreferences";
import {
  resetSettingsSections,
  settingsSectionsPending,
  type SectionRequest,
} from "../../state/settingsSweep";
import { SettingsBody } from "../SettingsBody";

/**
 * The search of the Settings window
 * (`../../../specifications/ui/SES-settings-search.md`), over the real sections
 * with fixed backend answers. What matches is the subject of
 * `src/settingsSearch.test.ts`.
 */

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
  emit: () => Promise.resolve(),
}));

const calls = (name: string) => invokeMock.mock.calls.filter(([cmd]) => cmd === name);

const ANSWERS: Record<string, unknown> = {
  append_log_records: undefined,
  load_app_preferences: { theme: "system" },
  save_app_preferences: undefined,
  list_system_fonts: [],
  list_recent_projects: [],
  list_installed_plugins: [],
  list_agent_adapters: [],
  load_project_config: { lineEndings: "lf" },
  get_project_github_token_binding: { tokenId: null, resolution: "none_stored" },
  list_github_tokens: [],
  load_isolation_settings: {
    settings: {
      mode: "none",
      cpus: null,
      memoryGib: null,
      diskGib: null,
      blockLocalNetwork: true,
      allowedLocalHosts: [],
    },
    host: {
      supported: true,
      unsupportedReason: null,
      logicalCpus: 10,
      totalMemoryGib: 32,
      diskGib: 460,
    },
  },
};

beforeEach(() => {
  resetLogBufferForTest();
  resetAppPreferencesCache();
  resetSettingsSections();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) =>
    cmd in ANSWERS
      ? Promise.resolve(ANSWERS[cmd])
      : Promise.reject(new Error(`unexpected command ${cmd}`)),
  );
});
afterEach(() => {
  cleanup();
  document.querySelectorAll("[data-fake-dialog]").forEach((dialog) => dialog.remove());
  vi.restoreAllMocks();
});

/** The isolation settings with this mode. */
const isolation = (mode: string) => {
  const answer = ANSWERS.load_isolation_settings as { settings: object; host: object };
  return { ...answer, settings: { ...answer.settings, mode } };
};
/** Other fixed answers for one test. */
function answers(more: Record<string, unknown>) {
  const all: Record<string, unknown> = { ...ANSWERS, ...more };
  invokeMock.mockImplementation((cmd: string) => {
    if (!(cmd in all)) return Promise.reject(new Error(`unexpected command ${cmd}`));
    return all[cmd] instanceof Error ? Promise.reject(all[cmd]) : Promise.resolve(all[cmd]);
  });
}

function body(sectionRequest: SectionRequest | null = null) {
  return (
    <SettingsBody
      scopes={["global", "project"]}
      sectionRequest={sectionRequest}
      projectName="acme"
      global={{}}
      project={{ contentRoot: "/p#0", lineEndings: "lf", onSelectLineEndings: vi.fn() }}
    />
  );
}

const field = () => screen.getByRole("textbox", { name: "Search settings" });
const results = () => screen.getByRole("region", { name: "Search results" });
/** The whole query at once: a letter alone would mount half of the window. */
const search = (query: string) => fireEvent.change(field(), { target: { value: query } });
/** The queries go in at once, so a key such as Enter needs the focus first. */
const press = (key: string) => {
  act(() => field().focus());
  return userEvent.keyboard(key);
};

describe("the settings search", () => {
  it.each([
    ["macOS", "MacIntel", "⌘F", "{Meta>}f{/Meta}", "{Control>}f{/Control}"],
    ["Linux and Windows", "Linux x86_64", "Ctrl+F", "{Control>}f{/Control}", "{Meta>}f{/Meta}"],
  ])(
    "SES-FR-MVSX, SES-FR-AJEA: the shortcut of %s focuses the field and selects its text, but not over a dialog",
    async (_name, platform, hint, keys, otherKeys) => {
      vi.spyOn(window.navigator, "platform", "get").mockReturnValue(platform);
      render(body());
      const away = () => act(() => screen.getByRole("button", { name: "Runs" }).focus());
      expect(screen.getByRole("search")).toHaveTextContent(hint);
      search("theme");
      expect(screen.getByRole("search")).not.toHaveTextContent(hint);
      away();
      await userEvent.keyboard(otherKeys);
      expect(field()).not.toHaveFocus();
      await userEvent.keyboard(keys);
      expect(field()).toHaveFocus();
      const { selectionStart, selectionEnd } = field() as HTMLInputElement;
      expect([selectionStart, selectionEnd]).toEqual([0, 5]);

      const dialog = document.createElement("div");
      dialog.setAttribute("aria-modal", "true");
      dialog.dataset.fakeDialog = "";
      document.body.append(dialog);
      away();
      await userEvent.keyboard(keys);
      expect(field()).not.toHaveFocus();
    },
  );

  it("SES-FR-RMKC, SES-FR-OXRD, SES-FR-TTKP, SES-FR-TXUQ: a result is the row of the section, and its control saves", async () => {
    render(body());
    search("app theme");
    expect(screen.queryByRole("tablist", { name: "Look and behavior" })).toBeNull();
    expect(screen.getByRole("button", { name: "Look and behavior" })).not.toHaveAttribute(
      "aria-current",
    );
    const group = within(results()).getByRole("region", { name: "Global Appearance" });
    expect(within(group).getByRole("heading", { level: 2 })).toHaveTextContent(
      "Look and behavior / Appearance",
    );
    const theme = group.querySelector('[data-setting="global/appearance:theme"]')!;
    expect([...theme.querySelectorAll("mark")].map((m) => m.textContent)).toEqual(["App", "theme"]);
    // A row that does not match is there for its section, and hidden.
    expect(group.querySelector('[data-setting="global/appearance:font-ui"]')).not.toBeVisible();

    await waitFor(() => expect(within(group).getByRole("radio", { name: "System" })).toBeChecked());
    await userEvent.click(within(group).getByRole("radio", { name: "Dark" }));
    await waitFor(() => expect(calls("save_app_preferences")).toHaveLength(1));
    expect(calls("save_app_preferences")[0][1]).toMatchObject({ preferences: { theme: "dark" } });
  });

  it("SES-FR-MYIA, SES-FR-DXPD: a hidden setting says what shows it, and Show setting leads there", async () => {
    answers({
      load_agent_environment: {
        environment: { source: "devcontainer", devcontainerConfig: null },
        configExists: false,
        agentCli: [],
      },
      get_project_agentic_stage_integrations: {
        work: { vendor: "claude_code", resolution: "inherited", overrideVendor: null },
        review: { vendor: "claude_code", resolution: "inherited", overrideVendor: null },
        choosable: ["claude_code"],
      },
      get_project_agentic_integration: { vendor: "claude_code" },
    });
    render(body());

    // One condition away.
    search("ram");
    expect(await screen.findByText("Shown while Isolation mode is Microsandbox.")).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Show setting RAM" }));
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Global Isolation");
    expect(field()).toHaveValue("");
    await waitFor(() => expect(screen.getByRole("radio", { name: "None" })).toHaveFocus());

    // Two conditions away: the one that is on screen counts.
    search("host gateway");
    expect(
      await screen.findByText("Shown while the agent environment is Vendor images."),
    ).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Show setting Host gateway" }));
    await waitFor(() =>
      expect(screen.getByRole("radio", { name: /^Dev container/ })).toHaveFocus(),
    );

    // Another section decides.
    search("work agent");
    await userEvent.click(await screen.findByRole("button", { name: "Show setting Work agent" }));
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Global Agentic AI");
    expect(screen.getByRole("tab", { name: "Agentic AI Global" })).toHaveFocus();
  });

  it("SES-FR-KHMW, SES-FR-YVEZ: Enter opens the first setting, scrolled to, focused, and marked until the focus leaves", async () => {
    answers({ load_isolation_settings: isolation("microsandbox") });
    const scrolled = vi.fn();
    const proto = Element.prototype as { scrollIntoView?: unknown };
    const before = proto.scrollIntoView;
    proto.scrollIntoView = scrolled;
    try {
      render(body());
      search("ram");
      await press("{Enter}");
      // The condition is met, so the setting itself takes the focus.
      const control = await screen.findByRole("slider", { name: "RAM" });
      await waitFor(() => expect(control).toHaveFocus());
      const row = control.closest("[data-setting]")!;
      expect(scrolled.mock.instances).toEqual([row]);
      expect(row).toHaveAttribute("data-marked", "true");
      await userEvent.tab();
      expect(row).not.toHaveAttribute("data-marked");
    } finally {
      proto.scrollIntoView = before;
    }
  });

  it("SES-FR-YVEZ, SES-FR-KHMW: a row with no enabled control takes the focus, and a held Enter presses nothing", async () => {
    render(body());
    search("test notification");
    await press("{Enter}");
    const row = () => document.querySelector('[data-setting="global/notifications:rehearsal"]');
    await waitFor(() => expect(row()).toHaveFocus());
    expect(row()).toHaveAttribute("data-marked", "true");

    const topic = screen.getByRole("button", { name: "Runs" });
    expect(fireEvent.keyDown(topic, { key: "Enter", repeat: true })).toBe(false);
    expect(fireEvent.keyDown(topic, { key: "Enter" })).toBe(true);
  });

  it("SES-FR-KHMW: an Enter that ends a composition, and an Enter with no result, open nothing", async () => {
    render(body());
    search("selection follows");
    fireEvent.keyDown(field(), { key: "Enter", isComposing: true });
    expect(results()).toBeInTheDocument();
    search("zebra");
    await press("{Enter}");
    expect(field()).toHaveValue("zebra");
  });

  it("SES-FR-JVUT, SES-FR-AYGH, SES-FR-MXBG: the count is announced, and Escape brings the section back", async () => {
    render(body({ section: "global/navigation", nonce: 0 }));
    const status = () => document.querySelector(".set-results__count");
    expect(status()).toHaveAttribute("role", "status");
    search("zebra");
    expect(status()).toHaveTextContent("No setting matches “zebra”.");
    search("page margins");
    expect(status()).toHaveTextContent("1 result for “page margins”");
    await press("{Escape}");
    expect(field()).toHaveValue("");
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Global Navigation");

    search("page margins");
    await userEvent.click(screen.getByRole("button", { name: "Clear search" }));
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Global Navigation");
    expect(field()).toHaveFocus();
  });

  it("SES-FR-IXQY, SES-FR-DXPD, SES-FR-KHMW: a section with a list shows its sentence, reads nothing, and opens", async () => {
    render(body());
    search("mcp servers");
    const group = within(results()).getByRole("region", { name: "Project MCP servers" });
    expect(group).toHaveTextContent("The MCP servers whose tools the agents of this project can use.");
    expect(calls("list_mcp_servers")).toHaveLength(0);
    await userEvent.click(within(group).getByRole("button", { name: /^Open section/ }));
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Project MCP servers");
    expect(screen.getByRole("tab", { name: "MCP servers Project" })).toHaveFocus();

    // SES-FR-KHMW: Enter opens a section in the same way.
    search("external agents");
    await press("{Enter}");
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Project Remote agents");
  });

  it.each([
    ["claude code", "Agents that send requests to Synthesis", "Agents that Synthesis calls"],
    ["oasf", "Agents that Synthesis calls", "Agents that send requests to Synthesis"],
  ])("RAS-FR-AWJB: a search for %s shows the group of its setting alone", (query, shown, hidden) => {
    render(body());
    search(query);
    const group = within(results()).getByRole("region", { name: "Project Remote agents" });
    expect(within(group).getByRole("region", { name: shown })).toBeVisible();
    expect(within(group).queryByRole("region", { name: hidden })).toBeNull();
  });

  it("SES-FR-OUDF: a topic and a route clear the query", async () => {
    const view = render(body());
    search("page margins");
    await userEvent.click(screen.getByRole("button", { name: "Runs" }));
    expect(field()).toHaveValue("");
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Global Isolation");

    search("page margins");
    view.rerender(body({ section: "global/navigation", nonce: 1 }));
    expect(field()).toHaveValue("");
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Global Navigation");
  });

  it("SES-FR-RCXJ: a section that stays in the results keeps what the author typed", async () => {
    render(body({ section: "global/documents", nonce: 0 }));
    const width = await screen.findByLabelText("Page width");
    await waitFor(() => expect(width).toBeEnabled());
    fireEvent.change(width, { target: { value: "90" } });
    search("page width");
    expect(screen.getByLabelText("Page width")).toBe(width);
    expect(width).toHaveValue("90");
  });

  it("SES-FR-RCXJ: a pending change stays with the sweep during a search", async () => {
    render(body({ section: "project/graduation", nonce: 0 }));
    await userEvent.selectOptions(
      await screen.findByLabelText("Concurrent implementation runs"),
      "4",
    );
    expect(settingsSectionsPending()).toEqual(["project/graduation"]);
    search("page margins");
    expect(settingsSectionsPending()).toEqual(["project/graduation"]);
  });

  it("SWN-FR-WNIG: a long explanation is closed until the author opens it", async () => {
    render(body({ section: "global/isolation", nonce: 0 }));
    const text = await screen.findByTestId("isolation-devcontainer-note");
    expect(text).not.toBeVisible();
    await userEvent.click(screen.getByText("Which runs this applies to, and Docker-in-Docker"));
    expect(text).toBeVisible();
  });
});
