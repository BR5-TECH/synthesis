// The Mistral Vibe tab of the Agentic AI section —
// `specifications/ui/AII-ai-integrations.md` AII-FR-BZYD, AII-FR-MXZF, AII-FR-OTQY, AII-FR-16,
// AII-FR-20, AII-FR-22, AII-FR-27, AII-FR-30, AII-FR-53.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetLogBufferForTest } from "../logging";
import type { AgenticIntegration } from "../types";
import {
  AGENTIC_ALL,
  BothLevels,
  agenticIntegration,
  agenticLevel,
  argsOfFor,
  backendFor,
  cliVerified,
} from "../test/aiIntegrationsFixtures";

const invokeMock = vi.fn();
const openUrlMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));
vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: (url: string) => openUrlMock(url),
}));

const backend = backendFor(invokeMock);
const argsOf = argsOfFor(invokeMock);

beforeEach(() => {
  invokeMock.mockReset();
  openUrlMock.mockReset();
  openUrlMock.mockResolvedValue(undefined);
  resetLogBufferForTest();
});

afterEach(cleanup);

/** A fake value shaped like an API key. Not a real credential. */
const API_KEY = "mistral-FAKE-TEST-KEY-NOT-REAL-x4Tb";
const VIBE = "/usr/local/bin/vibe";

/** A record with a stored path. `key` says if the vault holds a key. */
function vibe(key: boolean, over: Partial<AgenticIntegration> = {}): AgenticIntegration {
  return cliVerified("mistral_vibe", VIBE, {
    version: "3.2.9",
    keyState: key ? "set" : "unavailable",
    maskedHint: key ? "x4Tb" : null,
    state: key ? "verified" : "key_unavailable",
    ...over,
  });
}

async function openTab(record: AgenticIntegration, verified = vibe(true)) {
  backend(
    { agentic: AGENTIC_ALL.map((v) => (v === "mistral_vibe" ? record : agenticIntegration(v))) },
    { verify_agentic_integration: () => verified },
  );
  render(<BothLevels />);
  const user = userEvent.setup();
  await user.click(await agenticLevel().findByRole("tab", { name: /Mistral Vibe/ }));
  const panel = within(await agenticLevel().findByTestId("agentic-panel-mistral_vibe"));
  const field = panel.getByLabelText("API key");
  const verify = within(field.parentElement as HTMLElement).getByRole("button", { name: "Verify" });
  return { user, panel, field, verify };
}

describe("the Mistral Vibe tab", () => {
  it("AII-FR-BZYD, AII-FR-MXZF, AII-FR-OTQY, AII-FR-16, AII-FR-20, AII-FR-27, AII-FR-30, AII-FR-53: a typed key is checked, sent once with the path, and leaves the page", async () => {
    const { user, panel, field, verify } = await openTab(vibe(false));
    expect(panel.queryByTestId("to-be-implemented")).toBeNull();
    // Its own fields and no field of another vendor.
    expect(panel.getByLabelText("Binary")).toHaveValue(VIBE);
    expect(panel.queryByTestId("agentic-oauth-token")).toBeNull();
    expect(panel.queryByTestId("agentic-env-vars")).toBeNull();
    expect(panel.queryByRole("tablist")).toBeNull();
    expect(panel.getAllByRole("button", { name: "Verify" })).toEqual([verify]);

    expect(panel.getByTestId("agentic-status")).toHaveTextContent(
      "The stored API key can no longer be read.",
    );
    expect(field).toHaveAttribute("type", "password");
    expect(field).toHaveAttribute("placeholder", "required");
    expect(verify).toBeDisabled();

    await user.type(field, "two words");
    expect(panel.getByTestId("agentic-api-key-note")).toHaveTextContent(
      "An API key holds no spaces, line breaks, or control characters.",
    );
    expect(verify).toBeDisabled();

    await user.clear(field);
    await user.click(field);
    await user.paste(`  ${API_KEY}  `);
    expect(panel.getByTestId("agentic-status")).toHaveTextContent(/Not verified/);
    await user.click(verify);
    await waitFor(() =>
      expect(argsOf("verify_agentic_integration")).toEqual({
        vendor: "mistral_vibe",
        config: { path: VIBE, apiKey: API_KEY },
      }),
    );
    await waitFor(() =>
      expect(panel.getByLabelText("API key")).toHaveAttribute("placeholder", "•••• x4Tb"),
    );
    expect(panel.getByLabelText("API key")).toHaveValue("");
    expect(document.body.innerHTML).not.toContain(API_KEY);
  });

  it("AII-FR-MXZF: an empty field with a stored key verifies with the path alone", async () => {
    const { user, panel, verify } = await openTab(vibe(true));
    expect(panel.getByTestId("agentic-api-key-note")).toHaveTextContent(
      "Leave empty to re-verify with the stored key.",
    );
    await user.click(verify);
    await waitFor(() =>
      expect(argsOf("verify_agentic_integration")).toEqual({
        vendor: "mistral_vibe",
        config: { path: VIBE },
      }),
    );
  });

  it("AII-FR-BZYD: the link opens the key page, and a page that does not open is named", async () => {
    openUrlMock.mockRejectedValueOnce(new Error("no browser"));
    const { user, panel } = await openTab(vibe(true));
    const page = "https://chat.mistral.ai/code/extensions";
    await user.click(panel.getByRole("link", { name: /extensions page/ }));
    expect(openUrlMock).toHaveBeenCalledWith(page);
    await waitFor(() => expect(panel.getByRole("status")).toHaveTextContent(`Go to ${page}`));
  });
});
