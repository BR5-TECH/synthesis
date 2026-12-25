/**
 * The Installed plugins and Installed adapters sections of Global settings
 * (`GLS-global-settings.md` GLS-FR-08, GLS-FR-09, GLS-FR-12, GLS-FR-FAEZ,
 * GLS-FR-LTWF).
 *
 * The browser's own prompt is stubbed to answer as the macOS webview does —
 * with nothing — so a test passes only where the section does not rely on it.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { GlobalSettings, openSettingsSection } from "../test/settingsHarness";
import { flushLogs, resetLogBufferForTest } from "../logging";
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

interface LogRecord {
  level: string;
  message: string;
  fields?: Record<string, unknown>;
}

/** The log records with this message, read after a flush. */
function logged(message: string): LogRecord[] {
  flushLogs();
  return calls("append_log_records")
    .flatMap(([, args]) => (args as { records: LogRecord[] }).records)
    .filter((r) => r.message === message);
}

beforeEach(() => {
  resetLogBufferForTest();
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
  await openSettingsSection(name);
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
    const listsBefore = calls("list_installed_plugins").length;
    await userEvent.click(install);

    expect(calls("install_plugin")[0][1]).toEqual({ source: "https://x/markdown-toolbar" });
    await waitFor(() => expect(screen.queryByTestId("install-source-dialog")).not.toBeInTheDocument());
    // The list is read again once after the install.
    await waitFor(() => expect(calls("list_installed_plugins")).toHaveLength(listsBefore + 1));
    expect(promptMock).not.toHaveBeenCalled();
  });

  it("GLS-FR-09, GLS-FR-FAEZ: Install adapter opens the same dialog, and Enter installs", async () => {
    wireBackend({ adapters: [CC] });
    await openSection("Installed adapters");
    expect(await screen.findByTestId("adapter-row")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: /Install adapter/ }));
    const dialog = screen.getByTestId("install-source-dialog");
    expect(dialog).toHaveTextContent("Install adapter");
    const listsBefore = calls("list_agent_adapters").length;
    await userEvent.type(within(dialog).getByRole("textbox"), "https://x/codex{Enter}");

    expect(calls("install_adapter")[0][1]).toEqual({ source: "https://x/codex" });
    await waitFor(() => expect(screen.queryByTestId("install-source-dialog")).not.toBeInTheDocument());
    // The list is read again once after the install.
    await waitFor(() => expect(calls("list_agent_adapters")).toHaveLength(listsBefore + 1));
    expect(promptMock).not.toHaveBeenCalled();
  });

  it("GLS-FR-FAEZ: Escape and Cancel close the dialog without a request, and focus goes back", async () => {
    wireBackend({});
    await openSection("Installed plugins");
    await screen.findByText(/No plugins installed/);

    const opener = screen.getByRole("button", { name: /Install plugin/ });
    await userEvent.click(opener);
    await userEvent.type(within(screen.getByTestId("install-source-dialog")).getByRole("textbox"), "abc");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByTestId("install-source-dialog")).not.toBeInTheDocument();
    expect(opener).toHaveFocus();

    await userEvent.click(opener);
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByTestId("install-source-dialog")).not.toBeInTheDocument();
    expect(calls("install_plugin")).toHaveLength(0);
  });

  it("SNV-FR-PZJJ, GLS-FR-FAEZ: the Enter that ends an IME composition in the source field installs nothing", async () => {
    wireBackend({});
    await openSection("Installed plugins");
    await screen.findByText(/No plugins installed/);

    await userEvent.click(screen.getByRole("button", { name: /Install plugin/ }));
    const field = within(screen.getByTestId("install-source-dialog")).getByRole("textbox");
    await userEvent.type(field, "https://x/p");
    // WebKit gives keyCode 229 to the Enter that confirms a composition.
    fireEvent.keyDown(field, { key: "Enter", keyCode: 229 });

    expect(screen.getByTestId("install-source-dialog")).toBeInTheDocument();
    expect(calls("install_plugin")).toHaveLength(0);
  });

  it("GLS-FR-FAEZ: a refusal shows in the dialog, which keeps the typed source, and is logged without it", async () => {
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
    // The log carries the code of the refusal, and no text of the typed source.
    const records = logged("plugin install refused");
    expect(records.map((r) => r.level)).toEqual(["WARN"]);
    expect(records[0].fields).toEqual({ kind: "plugin_source_invalid" });
    expect(JSON.stringify(records)).not.toContain("/Users/a/p");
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

    const listsBefore = calls("list_installed_plugins").length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Uninstall" }));
    expect(calls("uninstall_plugin")[0][1]).toEqual({ id: "git-pr" });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    // GLS-FR-LTWF: on success the section reads its list again, once.
    await waitFor(() => expect(calls("list_installed_plugins")).toHaveLength(listsBefore + 1));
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

  it("GLS-FR-LTWF: a refusal shows in the section's error line and is logged without its text", async () => {
    wireBackend({
      plugins: [GIT_PR],
      overrides: { uninstall_plugin: () => Promise.reject("plugin_in_use: held by /Users/a/project") },
    });
    await openSection("Installed plugins");
    await screen.findByTestId("plugin-row");

    await userEvent.click(screen.getByRole("button", { name: "Uninstall git-pr" }));
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Uninstall" }));
    expect(await screen.findByText(/plugin_in_use/)).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    // The refusal is logged with its code, and no text of the error.
    const records = logged("plugin uninstall refused");
    expect(records.map((r) => r.level)).toEqual(["WARN"]);
    expect(records[0].fields).toEqual({ plugin: "git-pr", kind: "plugin_in_use" });
    expect(JSON.stringify(records)).not.toContain("/Users/a/project");
  });

  it("GLS-FR-12: shows a first-class empty state for each section", async () => {
    wireBackend({});
    await openSection("Installed plugins");
    expect(await screen.findByText(/No plugins installed/)).toBeInTheDocument();
    await openSettingsSection("Installed adapters");
    expect(await screen.findByText(/No adapters installed/)).toBeInTheDocument();
  });
});
