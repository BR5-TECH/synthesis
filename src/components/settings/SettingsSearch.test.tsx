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
afterEach(cleanup);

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
const search = (query: string) => userEvent.type(field(), query);

describe("the settings search", () => {
  it("SES-FR-MVSX, SES-FR-AJEA: Ctrl+F gives the field the focus and selects its text, but not over a dialog", async () => {
    render(body());
    await search("theme");
    act(() => screen.getByRole("button", { name: "Runs" }).focus());
    await userEvent.keyboard("{Control>}f{/Control}");
    expect(field()).toHaveFocus();
    await userEvent.keyboard("ram");
    expect(field()).toHaveValue("ram");

    const dialog = document.createElement("div");
    dialog.setAttribute("aria-modal", "true");
    document.body.append(dialog);
    act(() => screen.getByRole("button", { name: "Runs" }).focus());
    await userEvent.keyboard("{Control>}f{/Control}");
    expect(field()).not.toHaveFocus();
    dialog.remove();
  });

  it("SES-FR-RMKC, SES-FR-OXRD, SES-FR-TTKP, SES-FR-TXUQ: a result is the row of the section, and its control saves", async () => {
    render(body());
    await search("app theme");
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

  it("SES-FR-MYIA: a hidden setting says what shows it, and leads to that control", async () => {
    render(body());
    await search("ram");
    expect(await screen.findByText("Shown while Isolation mode is Microsandbox.")).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Show setting RAM" }));
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Global Isolation");
    expect(field()).toHaveValue("");
    await waitFor(() => expect(screen.getByRole("radio", { name: "None" })).toHaveFocus());
  });

  it("SES-FR-KHMW, SES-FR-YVEZ: Enter opens the first setting, focused and marked until the focus leaves", async () => {
    render(body());
    await search("selection follows");
    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Global Navigation");
    const control = screen.getByRole("checkbox", { name: "Selection follows tab" });
    await waitFor(() => expect(control).toHaveFocus());
    const row = control.closest("[data-setting]")!;
    expect(row).toHaveAttribute("data-marked", "true");
    await userEvent.tab();
    expect(row).not.toHaveAttribute("data-marked");
  });

  it("SES-FR-KHMW: an Enter that ends a composition, and an Enter with no result, open nothing", async () => {
    render(body());
    await search("selection follows");
    fireEvent.keyDown(field(), { key: "Enter", isComposing: true });
    expect(results()).toBeInTheDocument();
    await userEvent.clear(field());
    await search("zebra{Enter}");
    expect(field()).toHaveValue("zebra");
  });

  it("SES-FR-JVUT, SES-FR-AYGH, SES-FR-MXBG: the count is announced, and Escape brings the section back", async () => {
    render(body({ section: "global/navigation", nonce: 0 }));
    const status = () => document.querySelector(".set-results__count");
    expect(status()).toHaveAttribute("role", "status");
    await search("zebra");
    expect(status()).toHaveTextContent("No setting matches “zebra”.");
    await userEvent.clear(field());
    await search("page margins");
    expect(status()).toHaveTextContent("1 result for “page margins”");
    await userEvent.keyboard("{Escape}");
    expect(field()).toHaveValue("");
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Global Navigation");

    await search("page margins");
    await userEvent.click(screen.getByRole("button", { name: "Clear search" }));
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Global Navigation");
    expect(field()).toHaveFocus();
  });

  it("SES-FR-IXQY, SES-FR-DXPD: a section with a list shows its sentence, reads nothing, and opens", async () => {
    render(body());
    await search("mcp servers");
    const group = within(results()).getByRole("region", { name: "Project MCP servers" });
    expect(group).toHaveTextContent("The MCP servers whose tools the agents of this project can use.");
    expect(calls("list_mcp_servers")).toHaveLength(0);
    await userEvent.click(within(group).getByRole("button", { name: /^Open section/ }));
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Project MCP servers");
  });

  it("SES-FR-OUDF: a topic and a route clear the query", async () => {
    const view = render(body());
    await search("page margins");
    await userEvent.click(screen.getByRole("button", { name: "Runs" }));
    expect(field()).toHaveValue("");
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Global Isolation");

    await search("page margins");
    view.rerender(body({ section: "global/navigation", nonce: 1 }));
    expect(field()).toHaveValue("");
    expect(screen.getByRole("tabpanel")).toHaveAccessibleName("Global Navigation");
  });

  it("SES-FR-RCXJ: a pending change stays with the sweep during a search", async () => {
    render(body({ section: "project/graduation", nonce: 0 }));
    await userEvent.selectOptions(
      await screen.findByLabelText("Concurrent implementation runs"),
      "4",
    );
    expect(settingsSectionsPending()).toEqual(["project/graduation"]);
    await search("page margins");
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
