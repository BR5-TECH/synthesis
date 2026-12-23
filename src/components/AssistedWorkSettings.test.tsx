import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { invoke } from "@tauri-apps/api/core";

import { AssistedWorkSettings } from "./AssistedWorkSettings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));

const invoked = vi.mocked(invoke);
let reason: string | null;
let refused: boolean;

/** The config that each save carried. */
function saves(): unknown[] {
  return invoked.mock.calls
    .filter(([command]) => command === "save_project_config")
    .map(([, args]) => (args as { config: unknown }).config);
}

beforeEach(() => {
  reason = null;
  refused = false;
  invoked.mockReset();
  invoked.mockImplementation(async (command: string) => {
    switch (command) {
      case "load_project_config":
        return { lineEndings: "lf", assistedWork: null, assistAttempts: 5 };
      case "get_assisted_work_availability":
        return { reason };
      case "save_project_config":
        if (refused) throw "assist_attempts_invalid";
        return undefined;
      case "append_log_records":
        return undefined;
      default:
        throw new Error(`unexpected command: ${command}`);
    }
  });
});
afterEach(cleanup);

describe("the assisted work settings", () => {
  it("SET-FR-QDJW, SET-FR-LPRA: the toggle and the slider persist at once, and Reset clears the limit", async () => {
    render(<AssistedWorkSettings />);
    const toggle = await screen.findByRole("switch", { name: "Assisted work" });
    await waitFor(() => expect(toggle).toBeEnabled());
    expect(toggle).not.toBeChecked();
    expect(toggle).toHaveAccessibleDescription(
      /updates a branch.*agent to fix a failed check or a merge conflict.*never merges.*comments or reviews/,
    );

    await userEvent.click(toggle);
    await waitFor(() => expect(toggle).toBeChecked());
    const slider = screen.getByTestId("assist-attempts");
    expect(slider).toHaveValue("5");
    fireEvent.change(slider, { target: { value: "8" } });
    fireEvent.pointerUp(slider);
    await userEvent.click(screen.getByRole("button", { name: "Reset Attempts per PR to default" }));

    await waitFor(() => expect(slider).toHaveValue("3"));
    expect(saves()).toEqual([
      { lineEndings: "lf", assistedWork: true },
      { lineEndings: "lf", assistAttempts: 8 },
      { lineEndings: "lf", assistAttempts: null },
    ]);
  });

  it("SET-FR-BZEV, SET-FR-QDJW: the toggle is disabled with its reason, and a refused write keeps the value", async () => {
    reason = "no_github_token";
    refused = true;
    render(<AssistedWorkSettings />);

    expect(await screen.findByTestId("assisted-work-unavailable")).toHaveTextContent(
      "no GitHub token is set",
    );
    const slider = screen.getByTestId("assist-attempts");
    await waitFor(() => expect(slider).toBeEnabled());
    // Checked once the settings are read, so the reason alone disables it.
    expect(screen.getByRole("switch", { name: "Assisted work" })).toBeDisabled();
    fireEvent.change(slider, { target: { value: "8" } });
    fireEvent.pointerUp(slider);
    expect(await screen.findByRole("alert")).toHaveTextContent("The setting was not saved.");
    expect(slider).toHaveValue("5");
  });
});
