// The images row of the Custom tab - `specifications/ui/AII-ai-integrations.md`
// AII-FR-05, AII-FR-GBTN, AII-FR-RYPC, AII-FR-NHZD and AII-FR-QJTA, against
// `AAP-ai-api-integrations.md` AAP-FR-PWSH, AAP-FR-ZCOB and AAP-FR-HNRT.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetAgentRegistry } from "../state/agentRegistry";
import { resetLogBufferForTest } from "../logging";
import { AI_ERRORS, type ModelImageCheck, type ModelOption } from "../types";
import { imagesStatusText } from "./AiApiCustomRows";
import { aiErrorMessage } from "./aiErrorMessage";
import {
  BothLevels,
  apiLevel,
  argsOfFor,
  backendFor,
  commandsFor,
  customWith,
  openApiTab,
  openRouterWith,
  pick,
} from "../test/aiIntegrationsFixtures";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));

const backend = backendFor(invokeMock);
const commands = commandsFor(invokeMock);
const argsOf = argsOfFor(invokeMock);

const LIST = "list_ai_api_model_image_checks";
const CHECK = "check_ai_api_model_images";
const SET = "set_ai_api_model_images_enabled";
const GATEWAY = "https://llm-gateway.example.com";

const MODELS: ModelOption[] = [
  {
    id: "gw-a",
    label: "gw-a",
    detectedContextSize: 8192,
    detectedCapabilities: null,
  },
  { id: "gw-seen", label: "gw-seen", acceptsImageInput: true, imageInputDeclared: true },
  { id: "gw-text", label: "gw-text", acceptsImageInput: false, imageInputDeclared: true },
];

/** An hour and a half before now, which every renderer shows as "1h ago". */
function earlier(): string {
  return new Date(Date.now() - 90 * 60 * 1000).toISOString();
}

function stored(
  modelId: string,
  result: ModelImageCheck["result"],
  imagesEnabled = result === "supported",
): ModelImageCheck {
  return { provider: "custom", baseUrl: GATEWAY, modelId, result, checkedAt: earlier(), imagesEnabled };
}

/** A promise that the test settles itself. */
function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  resetAgentRegistry();
});

afterEach(cleanup);

async function openCustom() {
  const user = userEvent.setup();
  await openApiTab(user, apiLevel(), /Custom/);
  await apiLevel().findByRole("combobox", { name: "Model" });
  return user;
}

const status = () => apiLevel().findByTestId("ai-api-images-status");
const statusNow = () => apiLevel().getByTestId("ai-api-images-status");
const send = () => apiLevel().getByTestId("ai-api-images-send") as HTMLInputElement;
const checkButton = () => apiLevel().getByTestId("ai-api-images-check");

describe("imagesStatusText (AII-FR-GBTN)", () => {
  it("AII-FR-GBTN: names the result with the check time, else the declaration", () => {
    const now = new Date("2026-12-01T12:00:00Z");
    const at = "2026-12-01T11:58:00Z";
    const check = (result: ModelImageCheck["result"]) => ({ ...stored("m", result), checkedAt: at });
    const [silent, seen, text] = MODELS;
    expect(imagesStatusText(check("supported"), text, now)).toBe("supported · checked 2m ago");
    expect(imagesStatusText(check("unsupported"), seen, now)).toBe("not supported · checked 2m ago");
    expect(imagesStatusText(undefined, seen, now)).toBe("declared by gateway");
    expect(imagesStatusText(undefined, text, now)).toBe("text only, declared by gateway");
    expect(imagesStatusText(undefined, silent, now)).toBe("not checked");
    expect(imagesStatusText(check("not_checked"), silent, now)).toBe("not checked");
  });
});

describe("the images row (AII-FR-GBTN, AII-FR-05)", () => {
  it("AII-FR-05, AII-FR-GBTN: the row stands below the detected values and above the turn timeout", async () => {
    backend(customWith(MODELS, "gw-a"));
    render(<BothLevels />);
    await openCustom();
    const row = await status();
    const detected = apiLevel().getByTestId("ai-api-detected-values");
    const timeout = apiLevel().getByLabelText(/turn timeout/i);
    expect(detected.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(row.compareDocumentPosition(timeout) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(row).toHaveTextContent("not checked");
    expect(checkButton()).toHaveTextContent("Check images");
  });

  it("AII-FR-GBTN: no row when no model is selected", async () => {
    backend(customWith(MODELS, null));
    render(<BothLevels />);
    await openCustom();
    await waitFor(() => expect(commands()).toContain(LIST));
    expect(apiLevel().queryByTestId("ai-api-images-status")).not.toBeInTheDocument();
    expect(apiLevel().queryByTestId("ai-api-images-no-project")).not.toBeInTheDocument();
  });

  it("AII-FR-GBTN: the row shows the stored result of the selected model only", async () => {
    backend(customWith(MODELS, "gw-a"), {
      [LIST]: () => [stored("gw-seen", "unsupported"), stored("gw-a", "supported")],
    });
    render(<BothLevels />);
    await openCustom();
    await waitFor(() => expect(statusNow()).toHaveTextContent("supported · checked 1h ago"));
    expect(statusNow()).not.toHaveTextContent("not supported");
  });
});

describe("Check images (AII-FR-RYPC)", () => {
  it("AII-FR-RYPC: the list is read for Custom when its tab opens, and not before", async () => {
    backend(customWith(MODELS, "gw-a"));
    render(<BothLevels />);
    await apiLevel().findByRole("tab", { name: /Custom/ });
    expect(commands()).not.toContain(LIST);
    await openCustom();
    await waitFor(() => expect(argsOf(LIST)).toEqual({ provider: "custom" }));
  });

  it("AII-FR-RYPC, AII-FR-QJTA: a check runs for the selected model, the action is disabled while it runs, and the result shows", async () => {
    const pending = deferred<ModelImageCheck>();
    backend(customWith(MODELS, "gw-a"), { [CHECK]: () => pending.promise });
    render(<BothLevels />);
    const user = await openCustom();
    await status();

    await user.click(checkButton());
    expect(argsOf(CHECK)).toEqual({ provider: "custom", modelId: "gw-a" });
    // AII-FR-RYPC: disabled for the assistive technology, and still focused.
    expect(checkButton()).toHaveAttribute("aria-disabled", "true");
    expect(checkButton()).toHaveFocus();
    expect(checkButton()).toHaveTextContent("Checking…");
    await user.click(checkButton());
    expect(commands().filter((c) => c === CHECK)).toHaveLength(1);

    pending.resolve(stored("gw-a", "supported"));
    await waitFor(() => expect(checkButton()).not.toHaveAttribute("aria-disabled"));
    expect(checkButton()).toHaveTextContent("Check images");
    expect(checkButton()).toHaveFocus();
    expect(await status()).toHaveTextContent("supported · checked 1h ago");
    expect(send()).toBeEnabled();
    expect(send()).toBeChecked();
  });

  it("AII-FR-RYPC: a failure renders inline and keeps the earlier status", async () => {
    backend(customWith(MODELS, "gw-a"), {
      [LIST]: () => [stored("gw-a", "supported")],
      [CHECK]: () => Promise.reject(AI_ERRORS.unreachable),
    });
    render(<BothLevels />);
    const user = await openCustom();
    await waitFor(() => expect(statusNow()).toHaveTextContent("supported"));

    await user.click(checkButton());
    expect(await apiLevel().findByTestId("ai-api-images-error")).toHaveTextContent(
      aiErrorMessage(AI_ERRORS.unreachable),
    );
    expect(await status()).toHaveTextContent("supported · checked 1h ago");
    expect(send()).toBeChecked();
    expect(checkButton()).not.toHaveAttribute("aria-disabled");
  });

  it("AII-FR-RYPC: a new verification reads the list again and shows its result", async () => {
    const lists = [[], [stored("gw-a", "supported")]];
    backend(customWith(MODELS, "gw-a"), {
      [LIST]: () => lists.shift() ?? [],
      verify_ai_api_integration: () => customWith(MODELS, "gw-a").api[0],
    });
    render(<BothLevels />);
    const user = await openCustom();
    expect(await status()).toHaveTextContent("not checked");
    await user.click(apiLevel().getByRole("button", { name: "Verify" }));
    await waitFor(() => expect(statusNow()).toHaveTextContent("supported · checked 1h ago"));
    expect(commands().filter((c) => c === LIST)).toHaveLength(2);
  });

  it("AII-FR-RYPC: a list read that ends after a newer one is dropped", async () => {
    const first = deferred<ModelImageCheck[]>();
    const reads = [() => first.promise, () => Promise.resolve([stored("gw-a", "supported")])];
    backend(customWith(MODELS, "gw-a"), {
      [LIST]: () => reads.shift()?.() ?? [],
      verify_ai_api_integration: () => customWith(MODELS, "gw-a").api[0],
    });
    render(<BothLevels />);
    const user = await openCustom();
    await user.click(apiLevel().getByRole("button", { name: "Verify" }));
    await waitFor(() => expect(statusNow()).toHaveTextContent("supported"));
    first.resolve([stored("gw-a", "unsupported")]);
    await first.promise;
    await waitFor(() => expect(statusNow()).toHaveTextContent(/^supported/));
  });

  it("AII-FR-RYPC, AII-FR-QJTA: a new check replaces the earlier result", async () => {
    backend(customWith(MODELS, "gw-a"), {
      [LIST]: () => [stored("gw-a", "supported")],
      [CHECK]: () => stored("gw-a", "unsupported"),
    });
    render(<BothLevels />);
    const user = await openCustom();
    await waitFor(() => expect(send()).toBeChecked());
    await user.click(checkButton());
    await waitFor(() => expect(statusNow()).toHaveTextContent(/^not supported/));
    expect(send()).toBeDisabled();
    expect(send()).not.toBeChecked();
  });

  it("AII-FR-GBTN: a result of another base URL does not apply", async () => {
    backend(customWith(MODELS, "gw-a"), {
      [LIST]: () => [{ ...stored("gw-a", "unsupported"), baseUrl: "https://old.example.com" }],
    });
    render(<BothLevels />);
    await openCustom();
    await waitFor(() => expect(commands()).toContain(LIST));
    expect(await status()).toHaveTextContent("not checked");
  });

  it("AII-FR-RYPC: an inline failure does not stay when another model is selected", async () => {
    backend(customWith(MODELS, "gw-a"), {
      [CHECK]: () => Promise.reject(AI_ERRORS.timedOut),
      set_ai_api_model: (args) => customWith(MODELS, args?.modelId as string).api[0],
    });
    render(<BothLevels />);
    const user = await openCustom();
    await user.click(checkButton());
    expect(await apiLevel().findByTestId("ai-api-images-error")).toBeInTheDocument();
    await pick(user, apiLevel(), "Model", /^gw-seen/);
    await waitFor(() => expect(statusNow()).toHaveTextContent("declared by gateway"));
    expect(apiLevel().queryByTestId("ai-api-images-error")).not.toBeInTheDocument();
  });
});

describe("no open project (AII-FR-NHZD)", () => {
  it("AII-FR-NHZD: a no_project_open refusal shows the per-project line, with no action and no checkbox", async () => {
    backend(customWith(MODELS, "gw-a"), {
      [LIST]: () => Promise.reject(AI_ERRORS.noProjectOpen),
    });
    render(<BothLevels />);
    await openCustom();
    expect(await apiLevel().findByTestId("ai-api-images-no-project")).toHaveTextContent(
      /checked per project/i,
    );
    expect(apiLevel().queryByTestId("ai-api-images-check")).not.toBeInTheDocument();
    expect(apiLevel().queryByTestId("ai-api-images-send")).not.toBeInTheDocument();
  });

  it("AII-FR-NHZD: a later list read that succeeds brings back the action and the checkbox", async () => {
    const reads = [() => Promise.reject(AI_ERRORS.noProjectOpen), () => Promise.resolve([])];
    backend(customWith(MODELS, "gw-a"), {
      [LIST]: () => reads.shift()?.() ?? [],
      verify_ai_api_integration: () => customWith(MODELS, "gw-a").api[0],
    });
    render(<BothLevels />);
    const user = await openCustom();
    await apiLevel().findByTestId("ai-api-images-no-project");
    await user.click(apiLevel().getByRole("button", { name: "Verify" }));
    expect(await status()).toHaveTextContent("not checked");
    expect(checkButton()).not.toHaveAttribute("aria-disabled");
    expect(send()).toBeEnabled();
  });

  it("AII-FR-NHZD: another refusal keeps the row, with no result", async () => {
    backend(customWith(MODELS, "gw-a"), {
      [LIST]: () => Promise.reject("local_store_unreadable"),
    });
    render(<BothLevels />);
    await openCustom();
    expect(await status()).toHaveTextContent("not checked");
    expect(apiLevel().queryByTestId("ai-api-images-no-project")).not.toBeInTheDocument();
  });
});

describe("other tabs (AII-FR-GBTN)", () => {
  it("AII-FR-GBTN: a tab other than Custom has no images row and reads no image check", async () => {
    backend(openRouterWith(MODELS, "gw-a"));
    render(<BothLevels />);
    const user = userEvent.setup();
    await openApiTab(user, apiLevel(), /OpenRouter/);
    await apiLevel().findByRole("combobox", { name: "Model" });
    expect(apiLevel().queryByTestId("ai-api-images-status")).not.toBeInTheDocument();
    expect(apiLevel().queryByTestId("ai-api-images-no-project")).not.toBeInTheDocument();
    expect(commands()).not.toContain(LIST);
  });
});

describe("error messages (AII-FR-RYPC, AII-FR-QJTA)", () => {
  it("AII-FR-RYPC, AII-FR-QJTA: each new typed error has its own message", () => {
    const codes = [
      AI_ERRORS.imageCheckUnsupported,
      AI_ERRORS.imageCheckMissing,
      AI_ERRORS.checkFailed,
      AI_ERRORS.noProjectOpen,
    ];
    const messages = codes.map((code) => aiErrorMessage(code));
    expect(new Set(messages).size).toBe(codes.length);
    messages.forEach((message, i) => expect(message).not.toBe(codes[i]));
  });
});

describe("Send images (AII-FR-QJTA)", () => {
  it("AII-FR-QJTA: a supported result is enabled, shows imagesEnabled, and a change is stored at once", async () => {
    backend(customWith(MODELS, "gw-a"), {
      [LIST]: () => [stored("gw-a", "supported", false)],
      [SET]: (args) => ({ ...stored("gw-a", "supported"), imagesEnabled: args?.enabled }),
    });
    render(<BothLevels />);
    const user = await openCustom();
    await waitFor(() => expect(send()).toBeEnabled());
    expect(send()).not.toBeChecked();

    await user.click(send());
    expect(argsOf(SET)).toEqual({ provider: "custom", modelId: "gw-a", enabled: true });
    await waitFor(() => expect(send()).toBeChecked());

    await user.click(send());
    expect(argsOf(SET)).toEqual({ provider: "custom", modelId: "gw-a", enabled: false });
    await waitFor(() => expect(send()).not.toBeChecked());
  });

  it.each([
    { name: "not supported", model: "gw-seen", list: [stored("gw-seen", "unsupported", true)] },
    { name: "text only, declared by gateway", model: "gw-text", list: [stored("gw-text", "not_checked", true)] },
  ])(
    "AII-FR-QJTA: Send images is off and disabled for $name",
    async ({ name, model, list }) => {
      backend(customWith(MODELS, model), { [LIST]: () => list });
      render(<BothLevels />);
      const user = await openCustom();
      await waitFor(() => expect(statusNow()).toHaveTextContent(new RegExp(`^${name}`)));
      expect(send()).toBeDisabled();
      expect(send()).not.toBeChecked();
      await user.click(send());
      expect(commands()).not.toContain(SET);
    },
  );

  it.each([
    { name: "not checked", model: "gw-a" },
    { name: "declared by gateway", model: "gw-seen" },
  ])("AII-FR-QJTA: Send images is on for $name, and the author turns it off", async ({ name, model }) => {
    backend(customWith(MODELS, model), {
      [LIST]: () => [],
      [SET]: (args) => ({ ...stored(model, "not_checked"), imagesEnabled: args?.enabled }),
    });
    render(<BothLevels />);
    const user = await openCustom();
    await waitFor(() => expect(statusNow()).toHaveTextContent(new RegExp(`^${name}`)));
    expect(send()).toBeChecked();
    await user.click(send());
    expect(argsOf(SET)).toEqual({ provider: "custom", modelId: model, enabled: false });
    await waitFor(() => expect(send()).not.toBeChecked());
    expect(statusNow()).toHaveTextContent(new RegExp(`^${name}`));
    expect(send()).toBeEnabled();
  });

  it("AII-FR-QJTA: a refused change renders inline and keeps the stored value", async () => {
    backend(customWith(MODELS, "gw-a"), {
      [LIST]: () => [stored("gw-a", "supported", true)],
      [SET]: () => Promise.reject(AI_ERRORS.imageCheckMissing),
    });
    render(<BothLevels />);
    const user = await openCustom();
    await waitFor(() => expect(send()).toBeEnabled());
    await user.click(send());
    expect(await apiLevel().findByTestId("ai-api-images-error")).toHaveTextContent(
      aiErrorMessage(AI_ERRORS.imageCheckMissing),
    );
    expect(send()).toBeChecked();
  });
});
