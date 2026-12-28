import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";

const api = vi.hoisted(() => ({
  listRecentProjects: vi.fn(),
  resolveProjectAtPath: vi.fn(),
  resolveProjectFromGitUrl: vi.fn(),
  openProjectAtPath: vi.fn(),
  centerPicker: vi.fn(),
  appendLogRecords: vi.fn(),
}));
vi.mock("../api", () => api);

const window_ = vi.hoisted(() => ({ setSize: vi.fn(), setResizable: vi.fn() }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => window_,
  LogicalSize: class {},
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn().mockResolvedValue("/tmp") }));

import { ProjectPickerModal } from "./ProjectPickerModal";
import { resetLogBufferForTest } from "../logging";

const handle = {
  name: "design",
  path: "/work/design",
  activeWorktreePath: "/work/design",
  rememberedWorktreeUnavailable: false,
};

beforeEach(() => {
  for (const fn of Object.values(api)) fn.mockReset();
  api.listRecentProjects.mockResolvedValue([
    { name: "design", path: "/work/design", pinned: false, missing: false, lastOpened: "2026-01-01T00:00:00Z" },
  ]);
  api.resolveProjectAtPath.mockResolvedValue(handle);
  api.centerPicker.mockResolvedValue(undefined);
  api.appendLogRecords.mockResolvedValue(undefined);
  resetLogBufferForTest();
  window_.setSize.mockReset();
  window_.setResizable.mockReset();
});

afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

describe("the Project picker modal (PPK-FR-GMYH)", () => {
  it("is a dialog named Project picker over the window", async () => {
    render(<ProjectPickerModal onChoose={vi.fn()} onDismiss={vi.fn()} />);
    expect(screen.getByRole("dialog", { name: "Project picker" })).toBeInTheDocument();
    await screen.findByText("design");
  });

  it("PPK-FR-BNXD: stays open while a clone runs, and gives the clone with the answer", async () => {
    let finish = () => {};
    api.resolveProjectFromGitUrl.mockReturnValue(
      new Promise((resolve) => {
        finish = () => resolve(handle);
      }),
    );
    const onChoose = vi.fn();
    const onDismiss = vi.fn();
    render(
      <ProjectPickerModal
        onChoose={onChoose}
        onBeforeMake={async () => "this-tab"}
        onDismiss={onDismiss}
      />,
    );
    await screen.findByText("design");
    fireEvent.change(screen.getByPlaceholderText(/git@github.com/), {
      target: { value: "git@h.test:org/design.git" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Clone…" }));
    await screen.findByText("Cloning design…");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.getByRole("button", { name: "Close project picker" })).toBeDisabled();
    expect(onDismiss).not.toHaveBeenCalled();
    finish();
    await waitFor(() => expect(onChoose).toHaveBeenCalledWith(handle, "this-tab"));
  });

  it("leaves the size of the window alone", async () => {
    render(<ProjectPickerModal onChoose={vi.fn()} onDismiss={vi.fn()} />);
    await screen.findByText("design");
    expect(window_.setSize).not.toHaveBeenCalled();
    expect(api.centerPicker).not.toHaveBeenCalled();
  });

  it("resolves a chosen project and mounts nothing", async () => {
    const onChoose = vi.fn();
    render(<ProjectPickerModal onChoose={onChoose} onDismiss={vi.fn()} />);
    fireEvent.click(await screen.findByText("design"));
    await waitFor(() => expect(onChoose).toHaveBeenCalledWith(handle));
    expect(api.resolveProjectAtPath).toHaveBeenCalledWith("/work/design");
    expect(api.openProjectAtPath).not.toHaveBeenCalled();
  });

  it("is dismissed by the close control and by Escape, and chooses nothing", async () => {
    const onChoose = vi.fn();
    const onDismiss = vi.fn();
    render(<ProjectPickerModal onChoose={onChoose} onDismiss={onDismiss} />);
    await screen.findByText("design");
    fireEvent.click(screen.getByRole("button", { name: "Close project picker" }));
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onDismiss).toHaveBeenCalledTimes(2);
    expect(onChoose).not.toHaveBeenCalled();
  });

  it("shows the error of a failed choice inline", async () => {
    render(<ProjectPickerModal onChoose={vi.fn()} onDismiss={vi.fn()} error="not a project" />);
    expect(screen.getByRole("alert")).toHaveTextContent("not a project");
    await screen.findByText("design");
  });
});

describe("the modal while a project opens in a new tab (PJT-FR-PNDG)", () => {
  it("PJT-FR-PNDG: names the project, blocks the picker, and ignores Escape and the close control", async () => {
    const onDismiss = vi.fn();
    const onChoose = vi.fn();
    render(<ProjectPickerModal onChoose={onChoose} onDismiss={onDismiss} opening="design" />);
    expect(screen.getByRole("status")).toHaveTextContent("Opening design in a new tab…");
    expect(screen.getByRole("dialog", { name: "Project picker" })).toHaveAttribute("aria-busy", "true");
    expect(screen.getByRole("button", { name: "Close project picker" })).toBeDisabled();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onDismiss).not.toHaveBeenCalled();
    const entry = await screen.findByText("design", { selector: "*:not([role=status])" });
    expect(entry.closest("[inert]")).not.toBeNull();
  });

  it("PJT-FR-PNDG: shows no progress when nothing opens", async () => {
    render(<ProjectPickerModal onChoose={vi.fn()} onDismiss={vi.fn()} />);
    await screen.findByText("design");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });
});
