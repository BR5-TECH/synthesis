/** The delegation time limit field (`SET-project-settings.md` SET-FR-GHNK). */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetLogBufferForTest } from "../logging";
import { otherCommand } from "../test/invokeMocks";
import type { DelegationSettings } from "../types";
import { ProjectDelegationSettings } from "./ProjectDelegationSettings";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

let saved: DelegationSettings[] = [];
let refuse: string | null;

beforeEach(() => {
  resetLogBufferForTest();
  saved = [];
  refuse = null;
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args?: { settings?: DelegationSettings }) => {
    if (cmd === "load_delegation_settings") return Promise.resolve({ timeLimitSecs: 300 });
    if (cmd === "save_delegation_settings") {
      if (refuse) return Promise.reject(refuse);
      saved.push(args?.settings as DelegationSettings);
      return Promise.resolve(args?.settings);
    }
    return otherCommand(cmd);
  });
});

afterEach(cleanup);

async function enter(value: string) {
  const user = userEvent.setup();
  render(<ProjectDelegationSettings />);
  const field = screen.getByTestId("delegation-time-limit");
  await waitFor(() => expect(field).toHaveValue("300"));
  await user.clear(field);
  await user.type(field, `${value}{Enter}`);
  return field;
}

describe("the delegation time limit field", () => {
  it.each(["30", "3600"])("SET-FR-GHNK: saves %s seconds", async (value) => {
    await enter(value);
    await waitFor(() => expect(saved).toEqual([{ timeLimitSecs: Number(value) }]));
  });

  it.each(["29", "3601", "1.5", ""])(
    "SET-FR-GHNK: refuses “%s” inline and saves nothing",
    async (value) => {
      await enter(value || " ");
      expect(screen.getByTestId("delegation-time-limit-error")).toHaveTextContent(
        "Enter a whole number from 30 to 3600.",
      );
      expect(saved).toEqual([]);
    },
  );

  it("SET-FR-GHNK: a refused save restores the stored value and states why", async () => {
    refuse = "time_limit_out_of_range";
    const field = await enter("100");
    expect(await screen.findByRole("alert")).toHaveTextContent("time_limit_out_of_range");
    expect(field).toHaveValue("300");
  });
});
