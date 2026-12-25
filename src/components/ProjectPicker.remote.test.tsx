/** The way from the Project picker to a remote environment. */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetLogBufferForTest } from "../logging";
import { resetEnvironmentsForTest } from "../state/environments";
import { environment } from "./environments/testEnvironment";
import { ProjectPicker } from "./ProjectPicker";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: async () => null }));

const ANSWERS: Record<string, unknown> = {
  append_log_records: undefined,
  list_recent_projects: [],
  list_environments: [environment()],
};

beforeEach(() => {
  resetLogBufferForTest();
  resetEnvironmentsForTest();
  invokeMock.mockImplementation((command: string) =>
    command in ANSWERS
      ? Promise.resolve(ANSWERS[command])
      : Promise.reject(new Error(`unexpected ${command}`)),
  );
});
afterEach(cleanup);

it("RNU-FR-ENTR: the button opens the dialog with the saved environments, and a close gives the focus back", async () => {
  render(<ProjectPicker onOpen={vi.fn()} />);
  const button = await screen.findByRole("button", { name: "Connect to a remote environment…" });
  await userEvent.click(button);
  const dialog = within(screen.getByRole("dialog", { name: "Remote environments" }));
  expect(await dialog.findByText("Build box")).toBeVisible();
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(button).toHaveFocus();
});
