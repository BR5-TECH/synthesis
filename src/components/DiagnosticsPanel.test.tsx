import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { DiagnosticsPanel, diagnosticsReport } from "./DiagnosticsPanel";
import { resetToasts, visibleToasts } from "../state/toasts";
import type { DiagnosticSection } from "../types";

const runDiagnostics = vi.fn<() => Promise<DiagnosticSection[]>>();
vi.mock("../api", () => ({ runDiagnostics: () => runDiagnostics() }));
const logs = { debug: vi.fn(), warn: vi.fn() };
vi.mock("../logging", () => ({
  logDebug: (...a: unknown[]) => logs.debug(...a),
  logInfo: vi.fn(),
  logWarn: (...a: unknown[]) => logs.warn(...a),
  logError: vi.fn(),
}));

const SECTIONS: DiagnosticSection[] = [
  {
    id: "application",
    title: "Application",
    items: [{ label: "Version", value: "0.1.0", status: "info" }],
  },
  {
    id: "terminals",
    title: "Terminals",
    items: [
      { label: "tmux", value: "~/bin/tmux", status: "ok" },
      { label: "Launch agent status", value: "requires_approval", status: "warn" },
      { label: "Launch agent plist in bundle", value: "no", status: "fail" },
    ],
  },
];

beforeEach(() => {
  runDiagnostics.mockReset();
  logs.debug.mockReset();
  logs.warn.mockReset();
  resetToasts();
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const writeText = vi.fn<(text: string) => Promise<void>>();
function stubClipboard(result: "ok" | "fail") {
  writeText.mockReset();
  writeText.mockImplementation(() =>
    result === "ok" ? Promise.resolve() : Promise.reject(new Error("denied")),
  );
  vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });
}

describe("DiagnosticsPanel", () => {
  it("DGN-FR-ENCK: the panel runs the checks when it opens and says so until they end", async () => {
    let finish: (s: DiagnosticSection[]) => void = () => {};
    runDiagnostics.mockReturnValue(new Promise((resolve) => (finish = resolve)));
    render(<DiagnosticsPanel onClose={() => {}} />);
    expect(screen.getByRole("status")).toHaveTextContent("Running checks…");
    expect(screen.getByRole("button", { name: "Run again" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Copy report" })).toBeDisabled();
    expect(runDiagnostics).toHaveBeenCalledTimes(1);
    finish(SECTIONS);
    expect(await screen.findByText("0.1.0")).toBeInTheDocument();
    expect(screen.queryByText("Running checks…")).toBeNull();
  });

  it("DGN-FR-IELK, DGN-FR-ZDPN: each section shows in order, and each row shows label, value, and status as a word", async () => {
    runDiagnostics.mockResolvedValue(SECTIONS);
    render(<DiagnosticsPanel onClose={() => {}} />);
    const terminals = await screen.findByRole("region", { name: "Terminals" });
    const titles = screen.getAllByRole("heading").map((h) => h.textContent);
    expect(titles).toEqual(["Application", "Terminals"]);
    const rows = within(terminals).getAllByRole("listitem");
    expect(rows.map((r) => r.getAttribute("aria-label"))).toEqual([
      "tmux, ~/bin/tmux, OK",
      "Launch agent status, requires_approval, Warning",
      "Launch agent plist in bundle, no, Failed",
    ]);
    expect(within(rows[1]).getByText("Warning")).toBeInTheDocument();
    expect(within(rows[1]).getByText("Warning").querySelector("svg")).not.toBeNull();
    expect(screen.getByText("Info")).toBeInTheDocument();
  });

  it("DGN-FR-ASPI: a failed run says so, logs a warning, and Retry runs the checks again", async () => {
    runDiagnostics.mockRejectedValueOnce(new Error("boom")).mockResolvedValueOnce(SECTIONS);
    render(<DiagnosticsPanel onClose={() => {}} />);
    expect(await screen.findByText("The checks could not run.")).toBeInTheDocument();
    expect(logs.warn).toHaveBeenCalledWith(["frontend"], "diagnostics could not run", expect.anything());
    await userEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByText("0.1.0")).toBeInTheDocument();
    expect(runDiagnostics).toHaveBeenCalledTimes(2);
  });

  it("DGN-FR-SZXO: Run again replaces the sections with the new result", async () => {
    runDiagnostics
      .mockResolvedValueOnce(SECTIONS)
      .mockResolvedValueOnce([{ id: "logs", title: "Logs", items: [{ label: "Capacity", value: "20000", status: "info" }] }]);
    render(<DiagnosticsPanel onClose={() => {}} />);
    await screen.findByText("0.1.0");
    await userEvent.click(screen.getByRole("button", { name: "Run again" }));
    expect(await screen.findByText("20000")).toBeInTheDocument();
    expect(screen.queryByText("0.1.0")).toBeNull();
  });

  it("DGN-FR-GVHN, DGN-FR-HSZD: Copy report writes the plain-text report, shows an Info toast, and logs only a count", async () => {
    runDiagnostics.mockResolvedValue(SECTIONS);
    stubClipboard("ok");
    render(<DiagnosticsPanel onClose={() => {}} />);
    await screen.findByText("0.1.0");
    await userEvent.click(screen.getByRole("button", { name: "Copy report" }));
    await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1));
    const text = writeText.mock.calls[0][0];
    const lines = text.split("\n");
    expect(lines[0]).toBe("Synthesis diagnostics");
    expect(lines[1]).toMatch(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}/);
    expect(text).toContain("\nTerminals\ntmux: ~/bin/tmux [OK]\nLaunch agent status: requires_approval [Warning]\n");
    await waitFor(() => expect(visibleToasts().map((t) => [t.level, t.title])).toEqual([["Info", "Report copied."]]));
    expect(logs.debug).toHaveBeenCalledWith(["frontend"], "diagnostics report copied", { rows: 4 });
  });

  it("DGN-FR-HSZD: a copy that fails shows an Error toast and logs a warning with no value", async () => {
    runDiagnostics.mockResolvedValue(SECTIONS);
    stubClipboard("fail");
    render(<DiagnosticsPanel onClose={() => {}} />);
    await screen.findByText("0.1.0");
    await userEvent.click(screen.getByRole("button", { name: "Copy report" }));
    await waitFor(() =>
      expect(visibleToasts().map((t) => [t.level, t.title])).toEqual([["Error", "The report could not be copied."]]),
    );
    const calls = logs.warn.mock.calls;
    const fields = calls[calls.length - 1][2] as Record<string, unknown>;
    expect(Object.keys(fields).sort()).toEqual(["reason", "rows"]);
    expect(fields.rows).toBe(4);
    expect(JSON.stringify(fields)).not.toContain("tmux");
  });

  it("DGN-FR-NYER, DGN-FR-ZDPN: the panel is a named modal dialog; Close and Escape close it; focus starts on Close", async () => {
    runDiagnostics.mockResolvedValue(SECTIONS);
    const onClose = vi.fn();
    render(<DiagnosticsPanel onClose={onClose} />);
    const dialog = screen.getByRole("dialog", { name: "Diagnostics" });
    expect(dialog).toHaveAttribute("aria-modal", "true");
    expect(screen.getByRole("button", { name: "Close" })).toHaveFocus();
    await screen.findByText("0.1.0");
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    await userEvent.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it("DGN-FR-NYER: Tab stays inside the panel", async () => {
    runDiagnostics.mockResolvedValue(SECTIONS);
    render(<DiagnosticsPanel onClose={() => {}} />);
    await screen.findByText("0.1.0");
    const dialog = screen.getByRole("dialog", { name: "Diagnostics" });
    for (let i = 0; i < 5; i++) {
      await userEvent.tab();
      expect(dialog).toContainElement(document.activeElement as HTMLElement);
    }
  });

  it("DGN-FR-NYER: Shift+Tab stays inside the panel, and focus goes back to the opener on close", async () => {
    runDiagnostics.mockResolvedValue(SECTIONS);
    const opener = document.createElement("button");
    opener.textContent = "Opener";
    document.body.appendChild(opener);
    opener.focus();
    const onClose = vi.fn();
    const view = render(<DiagnosticsPanel onClose={onClose} />);
    await screen.findByText("0.1.0");
    const dialog = screen.getByRole("dialog", { name: "Diagnostics" });
    for (let i = 0; i < 5; i++) {
      await userEvent.tab({ shift: true });
      expect(dialog).toContainElement(document.activeElement as HTMLElement);
    }
    view.unmount();
    expect(opener).toHaveFocus();
    opener.remove();
  });

  it("DGN-FR-GVHN: the report lists every section and row in order", () => {
    const text = diagnosticsReport(SECTIONS, new Date("2026-12-03T08:00:00Z"));
    expect(text).toBe(
      [
        "Synthesis diagnostics",
        "2026-12-03T08:00:00.000Z",
        "",
        "Application",
        "Version: 0.1.0 [Info]",
        "",
        "Terminals",
        "tmux: ~/bin/tmux [OK]",
        "Launch agent status: requires_approval [Warning]",
        "Launch agent plist in bundle: no [Failed]",
        "",
      ].join("\n"),
    );
  });
});
