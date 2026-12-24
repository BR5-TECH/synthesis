import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => native);
const api = vi.hoisted(() => ({ listEnvironmentFolder: vi.fn(), appendLogRecords: vi.fn() }));
vi.mock("../api", () => api);

import { setWindowProjectId } from "../api/invoke";
import { HostPickerHost } from "../components/environments/HostPickerHost";
import { pickProjectPath, resetHostPickerForTest } from "./hostPicker";

beforeEach(() => {
  resetHostPickerForTest();
  native.open.mockReset().mockResolvedValue("/work/acme/Dockerfile");
  api.listEnvironmentFolder.mockReset().mockResolvedValue({
    path: "/home/me/acme",
    parent: "/home/me",
    home: "/home/me",
    repository: true,
    folders: [],
    files: ["Dockerfile"],
  });
});
afterEach(() => {
  cleanup();
  setWindowProjectId(null);
  resetHostPickerForTest();
});

describe("the choice of a path of the project", () => {
  it("RNU-FR-PICK: a window of this computer uses its dialog, and a window of an environment the host", async () => {
    setWindowProjectId("/work/acme");
    expect(await pickProjectPath({ title: "Choose a Dockerfile" })).toBe("/work/acme/Dockerfile");

    setWindowProjectId("remote://b01d/home/me/acme");
    render(<HostPickerHost />);
    const file = pickProjectPath({
      title: "Choose a Dockerfile",
      defaultPath: "remote://b01d/home/me/acme",
    });
    await userEvent.click(await screen.findByRole("button", { name: "Dockerfile" }));
    expect(await file).toBe("/home/me/acme/Dockerfile");
    expect(api.listEnvironmentFolder).toHaveBeenCalledWith("b01d", "/home/me/acme", true);

    const folder = pickProjectPath({ title: "Choose a folder", directory: true });
    const choose = await screen.findByRole("button", { name: "Choose this folder" });
    await waitFor(() => expect(choose).toBeEnabled());
    await userEvent.click(choose);
    expect(await folder).toBe("/home/me/acme");

    const cancelled = pickProjectPath({ title: "Choose a folder", directory: true });
    await screen.findByRole("dialog", { name: "Choose a folder" });
    await userEvent.keyboard("{Escape}");
    expect(await cancelled).toBeNull();
    expect(native.open).toHaveBeenCalledTimes(1);
  });
});
