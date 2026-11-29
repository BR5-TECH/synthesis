/**
 * The Installed plugins and Installed adapters sections of Global settings
 * (`GLS-global-settings.md` GLS-FR-08, GLS-FR-09, GLS-FR-12, GLS-FR-FAEZ,
 * GLS-FR-LTWF).
 *
 * The browser's own prompt is stubbed to answer as the macOS webview does —
 * with nothing — so a test passes only where the section does not rely on it.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { GlobalSettings } from "../test/settingsHarness";
import { resetAppPreferencesCache } from "../state/appPreferences";
import { resetSettingsSections } from "../state/settingsSweep";
import type { InstalledAdapter, InstalledPlugin } from "../types";

const invokeMock = vi.fn();
const promptMock = vi.fn(() => null);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/window", () => ({
  LogicalSize: class {},
  getCurrentWindow: () => ({
    setResizable: async () => {},
    setMaximizable: async () => {},
    setSize: async () => {},
    isMaximized: async () => false,
    unmaximize: async () => {},
  }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: async () => null }));

const GIT_PR: InstalledPlugin = { id: "git-pr", name: "git-pr", source: "https://x/git-pr" };
const CC: InstalledAdapter = { id: "claude-code", name: "claude-code", source: "https://x/cc" };

interface Backend {
  plugins?: InstalledPlugin[];
  adapters?: InstalledAdapter[];
  overrides?: Record<string, (args?: Record<string, unknown>) => unknown>;
}

function wireBackend(b: Backend) {
  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
    if (b.overrides?.[cmd]) return b.overrides[cmd](args);
    switch (cmd) {
      case "load_app_preferences":
        return { theme: "system" };
      case "list_system_fonts":
      case "list_recent_projects":
        return [];
      case "list_installed_plugins":
        return b.plugins ?? [];
      case "list_agent_adapters":
        return b.adapters ?? [];
      case "install_plugin":
      case "install_adapter":
        return { id: "x", name: "x", source: "s" };
      case "uninstall_plugin":
      case "append_log_records":
        return undefined;
      default:
        return Promise.reject(new Error(`unexpected invoke ${cmd}`));
    }
  });
}

const calls = (cmd: string) => invokeMock.mock.calls.filter(([c]) => c === cmd);

beforeEach(() => {
  invokeMock.mockReset();
  resetAppPreferencesCache();
  resetSettingsSections();
  promptMock.mockClear();
  vi.stubGlobal("prompt", promptMock);
  vi.stubGlobal("matchMedia", vi.fn().mockReturnValue({ matches: true }) as unknown);
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

async function openSection(name: "Installed plugins" | "Installed adapters") {
  render(<GlobalSettings />);
  await userEvent.click(screen.getByText(name));
}

describe("Install dialogs (GLS-FR-FAEZ)", () => {
  it("GLS-FR-08, GLS-FR-FAEZ: Install plugin opens a dialog that installs the trimmed source", async () => {
    wireBackend({ plugins: [GIT_PR] });
    await openSection("Installed plugins");
    expect(await screen.findByTestId("plugin-row")).toBeInTheDocument();

    const opener = screen.getByRole("button", { name: /Install plugin/ });
    await userEvent.click(opener);
    const dialog = screen.getByTestId("install-source-dialog");
    const field = within(dialog).getByLabelText("Source (path or git URL)");
    expect(field).toHaveFocus();
    const install = within(dialog).getByRole("button", { name: "Install" });
    expect(install).toBeDisabled();

    await userEvent.type(field, "  https://x/markdown-toolbar  ");
    expect(install).toBeEnabled();
    await userEvent.click(install);

    expect(calls("install_plugin")[0][1]).toEqual({ source: "https://x/markdown-toolbar" });
    await waitFor(() => expect(screen.queryByTestId("install-source-dialog")).not.toBeInTheDocument());
    // The list is read again after the install.
    expect(calls("list_installed_plugins").length).toBeGreaterThanOrEqual(2);
    expect(promptMock).not.toHaveBeenCalled();
  });

  it("GLS-FR-09, GLS-FR-FAEZ: Install adapter opens the same dialog, and Enter installs", async () => {
    wireBackend({ adapters: [CC] });
    await openSection("Installed adapters");
    expect(await screen.findByTestId("adapter-row")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: /Install adapter/ }));
    const dialog = screen.getByTestId("install-source-dialog");
    expect(dialog).toHaveTextContent("Install adapter");
    await userEvent.type(within(dialog).getByRole("textbox"), "https://x/codex{Enter}");

    expect(calls("install_adapter")[0][1]).toEqual({ source: "https://x/codex" });
    await waitFor(() => expect(screen.queryByTestId("install-source-dialog")).not.toBeInTheDocument());
    expect(promptMock).not.toHaveBeenCalled();
  });

  it("GLS-FR-FAEZ: Escape and Cancel close the dialog without a request, and focus goes back", async () => {
    wireBackend({});
    await openSection("Installed plugins");
    await screen.findByText(/No plugins installed/);

    const opener = screen.getByRole("button", { name: /Install plugin/ });
    await userEvent.click(opener);
    await userEvent.type(screen.getByRole("textbox"), "abc");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByTestId("install-source-dialog")).not.toBeInTheDocument();
    expect(opener).toHaveFocus();

    await userEvent.click(opener);
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByTestId("install-source-dialog")).not.toBeInTheDocument();
    expect(calls("install_plugin")).toHaveLength(0);
  });

  it("GLS-FR-FAEZ: a refusal shows in the dialog, which keeps the typed source", async () => {
    wireBackend({
      overrides: {
        install_plugin: () => Promise.reject("plugin_source_invalid: no manifest at /Users/a/p"),
      },
    });
    await openSection("Installed plugins");
    await screen.findByText(/No plugins installed/);

    await userEvent.click(screen.getByRole("button", { name: /Install plugin/ }));
    const dialog = screen.getByTestId("install-source-dialog");
    await userEvent.type(within(dialog).getByRole("textbox"), "/Users/a/p");
    await userEvent.click(within(dialog).getByRole("button", { name: "Install" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent("plugin_source_invalid");
    expect(screen.getByTestId("install-source-dialog")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox")).toHaveValue("/Users/a/p");
    expect(within(dialog).getByRole("button", { name: "Install" })).toBeEnabled();
  });

  it("GLS-FR-FAEZ: the Install action is disabled while the request runs", async () => {
    let finish!: () => void;
    wireBackend({
      overrides: {
        install_plugin: () => new Promise<void>((resolve) => (finish = resolve)),
      },
    });
    await openSection("Installed plugins");
    await screen.findByText(/No plugins installed/);

    await userEvent.click(screen.getByRole("button", { name: /Install plugin/ }));
    const dialog = screen.getByTestId("install-source-dialog");
    await userEvent.type(within(dialog).getByRole("textbox"), "https://x/p");
    const install = within(dialog).getByRole("button", { name: "Install" });
    await userEvent.click(install);
    expect(install).toBeDisabled();
    await userEvent.click(install);
    expect(calls("install_plugin")).toHaveLength(1);
    finish();
    await waitFor(() => expect(screen.queryByTestId("install-source-dialog")).not.toBeInTheDocument());
  });
});

describe("Plugin uninstall (GLS-FR-LTWF)", () => {
  it("GLS-FR-08, GLS-FR-LTWF: Uninstall asks a confirmation that names the plugin first", async () => {
    wireBackend({ plugins: [GIT_PR] });
    await openSection("Installed plugins");
    await screen.findByTestId("plugin-row");

    await userEvent.click(screen.getByRole("button", { name: "Uninstall git-pr" }));
    expect(calls("uninstall_plugin")).toHaveLength(0);
    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveTextContent("Uninstall git-pr");

    await userEvent.click(within(dialog).getByRole("button", { name: "Uninstall" }));
    expect(calls("uninstall_plugin")[0][1]).toEqual({ id: "git-pr" });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("GLS-FR-LTWF: Cancel uninstalls nothing", async () => {
    wireBackend({ plugins: [GIT_PR] });
    await openSection("Installed plugins");
    await screen.findByTestId("plugin-row");

    await userEvent.click(screen.getByRole("button", { name: "Uninstall git-pr" }));
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(calls("uninstall_plugin")).toHaveLength(0);
  });

  it("GLS-FR-LTWF: a second click while the request runs sends no second request", async () => {
    let finish!: () => void;
    wireBackend({
      plugins: [GIT_PR],
      overrides: {
        uninstall_plugin: () => new Promise<void>((resolve) => (finish = resolve)),
      },
    });
    await openSection("Installed plugins");
    await screen.findByTestId("plugin-row");

    await userEvent.click(screen.getByRole("button", { name: "Uninstall git-pr" }));
    const confirm = within(screen.getByRole("dialog")).getByRole("button", { name: "Uninstall" });
    await userEvent.click(confirm);
    expect(confirm).toBeDisabled();
    await userEvent.click(confirm);
    expect(screen.getByRole("button", { name: "Uninstall git-pr" })).toBeDisabled();
    expect(calls("uninstall_plugin")).toHaveLength(1);
    finish();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Uninstall git-pr" })).toBeEnabled();
  });

  it("GLS-FR-LTWF: a refusal shows in the section's error line", async () => {
    wireBackend({
      plugins: [GIT_PR],
      overrides: { uninstall_plugin: () => Promise.reject("plugin_in_use") },
    });
    await openSection("Installed plugins");
    await screen.findByTestId("plugin-row");

    await userEvent.click(screen.getByRole("button", { name: "Uninstall git-pr" }));
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Uninstall" }));
    expect(await screen.findByText(/plugin_in_use/)).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("GLS-FR-12: shows a first-class empty state for each section", async () => {
    wireBackend({});
    await openSection("Installed plugins");
    expect(await screen.findByText(/No plugins installed/)).toBeInTheDocument();
    await userEvent.click(screen.getByText("Installed adapters"));
    expect(await screen.findByText(/No adapters installed/)).toBeInTheDocument();
  });
});
