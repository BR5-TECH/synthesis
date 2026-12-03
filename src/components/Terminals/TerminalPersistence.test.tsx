// The persistence status in the Terminals panel and the tab (`TRM-terminals.md`
// TRM-FR-CSFB, TRM-FR-AGHY, TRM-FR-PJXV, TRM-FR-QFYS, TRM-FR-PHTL). The backend
// is mocked at `invoke`.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  ensureTerminalsFollowed,
  refreshPersistence,
  refreshTerminals,
  terminalsSnapshot,
} from "../../state/terminals";
import { resetToasts, visibleToasts } from "../../state/toasts";
import type { PersistenceStatus, TerminalSummary } from "../../types";
import { TerminalsPanel } from "./TerminalsPanel";
import { TerminalTabMark } from "./TerminalTabMark";
import { PERSISTENCE_NOTICE } from "./TerminalPersistenceNotice";
import { commands, listenMock, resetTerminalFixtures, serve, session } from "./terminalFixtures";
import { logWarn } from "../../logging";

vi.mock("@tauri-apps/api/core", async () => {
  const f = await import("./terminalFixtures");
  return { invoke: f.invokeMock, Channel: f.FakeChannel };
});
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./terminalFixtures")).listenMock,
}));
vi.mock("../../logging", () => ({
  logDebug: vi.fn(),
  logInfo: vi.fn(),
  logWarn: vi.fn(),
  logError: vi.fn(),
}));

beforeEach(() => {
  resetTerminalFixtures();
  resetToasts();
  vi.mocked(logWarn).mockClear();
});
afterEach(cleanup);

async function seed(list: TerminalSummary[], status: PersistenceStatus) {
  serve("list_terminals", () => list);
  serve("terminal_persistence_status", status);
  await act(async () => {
    await refreshTerminals();
    await refreshPersistence();
  });
}

function renderPanel() {
  render(
    <TerminalsPanel activeWorktreePath="/repo" onOpenTerminal={vi.fn()} onOverlayOpening={vi.fn()} />,
  );
}

const row = (label: string) => screen.getByRole("option", { name: new RegExp(`^${label},`) });
const persistent = () => session({ id: "a", label: "Host shell 1", persistent: true });

describe("Terminal persistence status", () => {
  it("TRM-FR-CSFB, TRM-FR-QFYS: needs approval shows the line and the button, and no persistent marker", async () => {
    await seed([persistent()], "needs_approval");
    renderPanel();
    const note = screen.getByRole("note");
    expect(note).toHaveTextContent(PERSISTENCE_NOTICE);
    expect(PERSISTENCE_NOTICE).toBe(
      "Terminals end when Synthesis quits. Allow Synthesis in the background to keep them.",
    );
    expect(within(note).getByRole("button", { name: "Open Login Items" })).toBeInTheDocument();
    expect(row("Host shell 1")).toHaveAccessibleName("Host shell 1, running");
    expect(within(row("Host shell 1")).queryByRole("img", { name: "Survives IDE restart" })).toBeNull();
  });

  it("TRM-FR-CSFB, TRM-FR-QFYS: available and unavailable show no line; only available shows the marker", async () => {
    await seed([persistent()], "available");
    renderPanel();
    expect(screen.queryByRole("note")).toBeNull();
    expect(row("Host shell 1")).toHaveAccessibleName("Host shell 1, running, survives IDE restart");
    cleanup();
    await seed([persistent()], "unavailable");
    renderPanel();
    expect(screen.queryByRole("note")).toBeNull();
    expect(row("Host shell 1")).toHaveAccessibleName("Host shell 1, running");
  });

  it("TRM-FR-AGHY: the button opens Login Items; a failure shows an Error toast and a warning", async () => {
    await seed([persistent()], "needs_approval");
    serve("open_login_items", null);
    renderPanel();
    await userEvent.click(screen.getByRole("button", { name: "Open Login Items" }));
    expect(commands("open_login_items")).toHaveLength(1);
    // The call settles before the check, so a toast of a failure would show.
    await act(async () => {});
    expect(visibleToasts()).toHaveLength(0);

    serve("open_login_items", () => {
      throw { code: "open_failed" };
    });
    await userEvent.click(screen.getByRole("button", { name: "Open Login Items" }));
    await waitFor(() =>
      expect(visibleToasts().map((t) => [t.level, t.title])).toEqual([["Error", "Login Items could not be opened."]]),
    );
    expect(logWarn).toHaveBeenCalledWith(["frontend"], "terminal login items could not be opened", {
      code: "open_failed",
    });
  });

  it("TRM-FR-PJXV: the status is read when the store starts to follow, on terminals changed, and on window focus", async () => {
    serve("list_terminals", []);
    serve("terminal_persistence_status", "available");
    ensureTerminalsFollowed();
    await waitFor(() => expect(commands("terminal_persistence_status")).toHaveLength(1));
    const changed = await waitFor(() => {
      const calls = listenMock.mock.calls as unknown as [string, unknown][];
      const call = calls.find((c) => String(c[0]).includes("terminals"));
      expect(call).toBeDefined();
      return (call as unknown as [string, (e: { payload: unknown }) => void])[1];
    });

    serve("terminal_persistence_status", "needs_approval");
    act(() => changed({ payload: { project_id: "p" } }));
    await waitFor(() => expect(terminalsSnapshot().persistence).toBe("needs_approval"));
    expect(commands("terminal_persistence_status")).toHaveLength(2);

    serve("terminal_persistence_status", "available");
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    await waitFor(() => expect(terminalsSnapshot().persistence).toBe("available"));
    expect(commands("terminal_persistence_status")).toHaveLength(3);
  });

  it("TRM-FR-PJXV: a failed read counts as available and logs a warning", async () => {
    await seed([], "needs_approval");
    serve("terminal_persistence_status", () => {
      throw { code: "platform_unsupported" };
    });
    await act(() => refreshPersistence());
    expect(terminalsSnapshot().persistence).toBe("available");
    expect(logWarn).toHaveBeenCalledWith(["frontend"], "terminal persistence status read failed", {
      code: "platform_unsupported",
    });
  });

  it("TRM-FR-PHTL: the tab shows the persistent marker on the terms of the row", async () => {
    await seed([persistent()], "needs_approval");
    const view = render(<TerminalTabMark terminalId="a" />);
    expect(screen.queryByRole("img", { name: "Survives IDE restart" })).toBeNull();
    view.unmount();
    await seed([persistent()], "available");
    render(<TerminalTabMark terminalId="a" />);
    expect(screen.getByRole("img", { name: "Survives IDE restart" })).toBeInTheDocument();
  });
});
