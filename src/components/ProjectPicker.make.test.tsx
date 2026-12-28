/**
 * What the Project picker makes: a clone, or a new project
 * (`../../specifications/ui/PPK-project-picker.md` PPK-FR-04, PPK-FR-05,
 * PPK-FR-08, PPK-FR-BNXD).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { ProjectPicker } from "./ProjectPicker";
import type { ProjectHandle, RecentProject } from "../types";
import { resetLogBufferForTest } from "../logging";

const invokeMock = vi.fn();
const openDialogMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: (...args: unknown[]) => openDialogMock(...args),
}));
vi.mock("./pickerWindowChrome", () => ({
  applyPickerWindowChrome: async () => {},
  keepPickerWindowSize: () => () => {},
}));

const RECENTS: RecentProject[] = [
  { name: "acme-platform", path: "~/dev/acme-platform", lastOpenedAt: "2026-05-15T10:00:00Z" },
];

function setupInvoke(impl: (cmd: string, args?: unknown) => unknown) {
  // The background log flush (`append_log_records`) always succeeds. Every
  // other command goes to `impl`; a throw there becomes a rejection.
  invokeMock.mockImplementation(async (cmd: string, args?: unknown) =>
    cmd === "append_log_records" ? undefined : impl(cmd, args),
  );
}

beforeEach(() => {
  invokeMock.mockReset();
  openDialogMock.mockReset();
  resetLogBufferForTest();
});

afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

describe("ProjectPicker — git url (PPK-FR-04, PPK-FR-08)", () => {
  it("rejects unparsable URLs client-side without invoking", async () => {
    setupInvoke((cmd) => {
      if (cmd === "list_recent_projects") return RECENTS;
      throw new Error(`should not reach ${cmd}`);
    });
    render(<ProjectPicker onOpen={vi.fn()} />);
    await waitFor(() => screen.getByText("acme-platform"));

    const input = screen.getByPlaceholderText(/git@github.com/);
    for (const url of ["not-a-url", "https://h.test", "git@h.test"]) {
      await userEvent.clear(input);
      await userEvent.type(input, url);
      await userEvent.click(screen.getByRole("button", { name: "Clone…" }));
      expect(screen.getByText(/✗ Enter a Git URL/)).toBeInTheDocument();
    }
    expect(openDialogMock).not.toHaveBeenCalled();
    expect(
      invokeMock.mock.calls.filter((c) => c[0] === "open_project_from_git_url"),
    ).toHaveLength(0);
  });

  it.each([
    "https://github.com/org/repo.git",
    "ssh://git@github.com:22/org/repo.git",
    "git@github.com:org/repo",
  ])("clones %s into the selected folder and shows that it works", async (url) => {
    const onOpen = vi.fn();
    const handle: ProjectHandle = {
      name: "repo",
      path: "~/dev/repo",
      activeWorktreePath: "~/dev/repo",
    };
    let finish = () => {};
    openDialogMock.mockResolvedValue("/tmp/code");
    setupInvoke((cmd, args) => {
      if (cmd === "list_recent_projects") return RECENTS;
      if (cmd === "open_project_from_git_url") {
        expect(args).toEqual({ url, folder: "/tmp/code" });
        return new Promise((resolve) => {
          finish = () => resolve(handle);
        });
      }
      throw new Error(`unexpected ${cmd}`);
    });
    render(<ProjectPicker onOpen={onOpen} />);
    await waitFor(() => screen.getByText("acme-platform"));

    await userEvent.type(screen.getByPlaceholderText(/git@github.com/), url);
    await userEvent.click(screen.getByRole("button", { name: "Clone…" }));

    expect(await screen.findByRole("status")).toHaveTextContent("Cloning repo…");
    finish();
    await waitFor(() => expect(onOpen).toHaveBeenCalledWith(handle));
  });

  it("PPK-FR-BNXD: clones nothing when the user selects no folder or goes back", async () => {
    setupInvoke((cmd) => {
      if (cmd === "list_recent_projects") return RECENTS;
      throw new Error(`should not reach ${cmd}`);
    });
    const onBeforeMake = vi.fn().mockResolvedValue(null);
    render(<ProjectPicker onOpen={vi.fn()} onBeforeMake={onBeforeMake} resolveOnly />);
    await waitFor(() => screen.getByText("acme-platform"));
    await userEvent.type(screen.getByPlaceholderText(/git@github.com/), "git@h.test:org/repo.git");

    openDialogMock.mockResolvedValue(null);
    await userEvent.click(screen.getByRole("button", { name: "Clone…" }));
    expect(onBeforeMake).not.toHaveBeenCalled();

    openDialogMock.mockResolvedValue("/tmp/code");
    await userEvent.click(screen.getByRole("button", { name: "Clone…" }));
    await waitFor(() => expect(onBeforeMake).toHaveBeenCalledWith("repo"));
    await waitFor(() => expect(screen.getByRole("button", { name: "Clone…" })).toBeEnabled());
    expect(onBeforeMake).toHaveBeenCalledTimes(1);
    expect(
      invokeMock.mock.calls.filter((c) => c[0] === "resolve_project_from_git_url"),
    ).toHaveLength(0);
  });

  it("surfaces backend error inline when git open rejects", async () => {
    setupInvoke((cmd) => {
      if (cmd === "list_recent_projects") return RECENTS;
      if (cmd === "open_project_from_git_url")
        throw "could not derive project name from url";
      throw new Error(`unexpected ${cmd}`);
    });
    openDialogMock.mockResolvedValue("/tmp/code");
    const onOpen = vi.fn();
    render(<ProjectPicker onOpen={onOpen} />);
    await waitFor(() => screen.getByText("acme-platform"));

    await userEvent.type(
      screen.getByPlaceholderText(/git@github.com/),
      "https://x.com/org/repo",
    );
    await userEvent.click(screen.getByRole("button", { name: "Clone…" }));

    await waitFor(() =>
      expect(
        screen.getByText(/could not derive project name from url/),
      ).toBeInTheDocument(),
    );
    expect(onOpen).not.toHaveBeenCalled();
  });
});

describe("ProjectPicker — create (PPK-FR-05)", () => {
  it("requires a target folder before submission", async () => {
    setupInvoke((cmd) => {
      if (cmd === "list_recent_projects") return RECENTS;
      throw new Error(`should not reach ${cmd}`);
    });
    render(<ProjectPicker onOpen={vi.fn()} />);
    await waitFor(() => screen.getByText("acme-platform"));

    await userEvent.type(screen.getByPlaceholderText("my-project"), "new-proj");
    // Without a target folder, Create button is disabled.
    expect(screen.getByRole("button", { name: /create/i })).toBeDisabled();
  });

  it("PPK-FR-05: a co-located project asks for no name", async () => {
    const handle: ProjectHandle = {
      name: "new-proj",
      path: "/tmp/new",
      activeWorktreePath: "/tmp/new",
    };
    setupInvoke((cmd, args) => {
      if (cmd === "list_recent_projects") return RECENTS;
      if (cmd === "create_project") {
        expect(args).toEqual({
          name: "",
          mode: "colocated",
          targetPath: "/tmp/new",
        });
        return handle;
      }
      throw new Error(`unexpected ${cmd}`);
    });
    openDialogMock.mockResolvedValue("/tmp/new");
    const onOpen = vi.fn();
    render(<ProjectPicker onOpen={onOpen} />);
    await waitFor(() => screen.getByText("acme-platform"));

    await userEvent.type(screen.getByPlaceholderText("my-project"), "new-proj");
    await userEvent.click(screen.getByLabelText(/Co-located/));
    expect(screen.queryByPlaceholderText("my-project")).not.toBeInTheDocument();

    // Second "Browse folder…" button (inside Create card)
    const browseButtons = screen.getAllByRole("button", {
      name: /browse folder/i,
    });
    await userEvent.click(browseButtons[1]);

    await waitFor(() =>
      expect(screen.getByText("/tmp/new")).toBeInTheDocument(),
    );

    await userEvent.click(screen.getByRole("button", { name: /create/i }));
    await waitFor(() => expect(onOpen).toHaveBeenCalledWith(handle));
  });

  it("surfaces backend error inline and keeps picker mounted on create failure", async () => {
    setupInvoke((cmd) => {
      if (cmd === "list_recent_projects") return RECENTS;
      if (cmd === "create_project") throw "name is empty";
      throw new Error(`unexpected ${cmd}`);
    });
    openDialogMock.mockResolvedValue("/tmp/new");
    const onOpen = vi.fn();
    render(<ProjectPicker onOpen={onOpen} />);
    await waitFor(() => screen.getByText("acme-platform"));

    await userEvent.type(screen.getByPlaceholderText("my-project"), "x");
    const browseButtons = screen.getAllByRole("button", {
      name: /browse folder/i,
    });
    await userEvent.click(browseButtons[1]);
    // The new folder is in the selected one.
    expect(await screen.findByText("/tmp/new/x")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /create/i }));

    await waitFor(() =>
      expect(screen.getByText(/✗ name is empty/)).toBeInTheDocument(),
    );
    expect(invokeMock).toHaveBeenCalledWith("create_project", { name: "x", mode: "standalone", targetPath: "/tmp/new" });
    expect(onOpen).not.toHaveBeenCalled();
  });
});
