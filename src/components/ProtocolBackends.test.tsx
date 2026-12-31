import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { flushLogs, resetLogBufferForTest } from "../logging";
import { PLAIN_ENDPOINT_WARNING } from "../plainHttp";
import type { LogInput } from "../types";
import {
  a2aBackend,
  acpBackend,
  protocolCommands,
  wireProtocolBackends,
} from "../test/protocolBackendFixtures";
import { ProtocolBackends } from "./ProtocolBackends";

// PAS-FR-QHEN through PAS-FR-TWHM: the Protocol backends part of the Agentic
// AI section, and the Connection group of its backend dialog.
const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

const commands = () => protocolCommands(invokeMock);
const argsOf = (cmd: string) => {
  const calls = invokeMock.mock.calls.filter((c) => c[0] === cmd);
  return calls[calls.length - 1]?.[1] as Record<string, unknown>;
};
const part = () => within(screen.getByTestId("protocol-backends"));
const dialog = () => within(screen.getByTestId("protocol-backend-dialog"));

beforeEach(() => {
  invokeMock.mockReset();
  resetLogBufferForTest();
});
afterEach(cleanup);

describe("the Protocol backends part", () => {
  it("PAS-FR-QHEN: a heading with Add backend, and one line about where a backend is bound", async () => {
    wireProtocolBackends(invokeMock);
    render(<ProtocolBackends />);
    expect(part().getByRole("heading", { name: "Protocol backends" })).toBeInTheDocument();
    expect(part().getByRole("button", { name: "Add backend" })).toBeInTheDocument();
    expect(part().getByText(/Settings → Runs → Implementation/)).toBeInTheDocument();
    await screen.findByTestId("protocol-backends-empty");
  });

  it("PAS-FR-WTCV: one loading line while the read is out", async () => {
    const stub = wireProtocolBackends(invokeMock, { holdList: true, list: [a2aBackend()] });
    render(<ProtocolBackends />);
    expect(await screen.findByTestId("protocol-backends-loading")).toBeInTheDocument();
    await waitFor(() => expect(stub.release).not.toBeNull());
    stub.release?.();
    expect(await screen.findByTestId("protocol-backend-pab-a2a")).toBeInTheDocument();
    expect(screen.queryByTestId("protocol-backends-loading")).toBeNull();
    expect(commands()).toEqual(["list_protocol_backends"]);
  });

  it("PAS-FR-WTCV: a failed read says so, and Try again reads once more", async () => {
    const stub = wireProtocolBackends(invokeMock, { listFails: "io", list: [acpBackend()] });
    render(<ProtocolBackends />);
    expect(await screen.findByTestId("protocol-backends-error")).toHaveTextContent(
      "The protocol backends could not be read.",
    );
    stub.listFails = null;
    await userEvent.click(part().getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("protocol-backend-pab-acp")).toBeInTheDocument();
    expect(commands()).toEqual(["list_protocol_backends", "list_protocol_backends"]);
  });

  it("PAS-FR-BNSI: with no backend, one line says what to add", async () => {
    wireProtocolBackends(invokeMock);
    render(<ProtocolBackends />);
    expect(await screen.findByTestId("protocol-backends-empty")).toHaveTextContent(
      "Add an A2A agent by its URL, or an ACP agent by its endpoint or its container image.",
    );
  });

  it("PAS-FR-FDPK: one row each, in the order of the read, with the protocol chip and the ACP transport", async () => {
    wireProtocolBackends(invokeMock, {
      list: [
        acpBackend(),
        a2aBackend(),
        acpBackend({ id: "pab-box", name: "Goose local", transport: "acp_stdio", url: null, image: "goose:1" }),
        acpBackend({ id: "pab-http", name: "HTTP agent", transport: "acp_http" }),
      ],
    });
    render(<ProtocolBackends />);
    await screen.findByTestId("protocol-backend-pab-acp");
    const rows = part().getAllByRole("listitem");
    expect(rows.map((r) => within(r).getByRole("button").querySelector(".protocol-backend__name")?.textContent)).toEqual([
      "Gemini coder",
      "Acme reviewer",
      "Goose local",
      "HTTP agent",
    ]);
    const facts = (id: string) => {
      const row = within(screen.getByTestId(`protocol-backend-${id}`));
      return [
        row.getByTestId("protocol-backend-protocol").textContent,
        row.queryByTestId("protocol-backend-transport")?.textContent ?? null,
      ];
    };
    expect(facts("pab-acp")).toEqual(["ACP", "WebSocket"]);
    expect(facts("pab-a2a")).toEqual(["A2A", null]);
    expect(facts("pab-box")).toEqual(["ACP", "Container"]);
    expect(facts("pab-http")).toEqual(["ACP", "HTTP"]);
  });

  it("PAS-FR-KVMI: the state chip of each state, and only Verified uses the success colour", async () => {
    wireProtocolBackends(invokeMock, {
      list: [
        a2aBackend({ id: "v", state: "verified" }),
        a2aBackend({ id: "u", state: "unverified" }),
        a2aBackend({ id: "k", state: "key_unavailable" }),
        a2aBackend({ id: "s", state: "auth_unsupported" }),
      ],
    });
    render(<ProtocolBackends />);
    await screen.findByTestId("protocol-backend-v");
    const chip = (id: string) =>
      within(screen.getByTestId(`protocol-backend-${id}`)).getByTestId("protocol-backend-state");
    expect(chip("v")).toHaveTextContent("Verified");
    expect(chip("u")).toHaveTextContent("Not verified");
    expect(chip("k")).toHaveTextContent("Token missing");
    expect(chip("s")).toHaveTextContent("Unknown sign-in method");
    expect(chip("v")).toHaveClass("badge--ok");
    for (const id of ["u", "k", "s"]) expect(chip(id)).not.toHaveClass("badge--ok");
  });

  it("PAS-FR-OYCL: a stage mark shows a check or a dash, and says the cause in words", async () => {
    wireProtocolBackends(invokeMock, {
      list: [
        a2aBackend({
          suitability: {
            work: { serves: false, cause: "skill_missing" },
            review: { serves: true, cause: null },
          },
        }),
        acpBackend({
          suitability: {
            work: { serves: false, cause: "not_verified" },
            review: { serves: false, cause: "streaming_unsupported" },
          },
        }),
      ],
    });
    render(<ProtocolBackends />);
    const a2a = within(await screen.findByTestId("protocol-backend-pab-a2a"));
    expect(a2a.getByRole("img", { name: "Work: the skill is missing from the card" })).toHaveTextContent("W–");
    expect(a2a.getByRole("img", { name: "Review: serves this stage" })).toHaveTextContent("R✓");
    const acp = within(screen.getByTestId("protocol-backend-pab-acp"));
    expect(acp.getByTestId("protocol-backend-mark-work")).toHaveAttribute("title", "Work: not verified");
    expect(acp.getByTestId("protocol-backend-mark-review")).toHaveAttribute(
      "title",
      "Review: the agent does not stream",
    );
    const unbound = a2aBackend({ id: "x", suitability: { work: { serves: false, cause: "stage_not_bound" }, review: { serves: true, cause: null } } });
    cleanup();
    wireProtocolBackends(invokeMock, { list: [unbound] });
    render(<ProtocolBackends />);
    expect(
      within(await screen.findByTestId("protocol-backend-x")).getByRole("img", {
        name: "Work: not bound to this stage",
      }),
    ).toBeInTheDocument();
  });
});

describe("the backend dialog", () => {
  it("PAS-FR-EAJR: a row opens the dialog as a wide modal, and Escape and Done close it", async () => {
    wireProtocolBackends(invokeMock, { list: [a2aBackend()] });
    const user = userEvent.setup();
    render(<ProtocolBackends />);
    await user.click(await screen.findByTestId("protocol-backend-pab-a2a"));
    const modal = screen.getByRole("dialog", { name: "Acme reviewer" });
    expect(modal).toHaveClass("modal--wide");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    await user.click(screen.getByTestId("protocol-backend-pab-a2a"));
    await user.click(screen.getByRole("button", { name: "Done" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    // Opening and closing invokes nothing.
    expect(commands()).toEqual(["list_protocol_backends"]);
  });

  it("PAS-FR-EAJR: Add backend opens the dialog of a new backend", async () => {
    wireProtocolBackends(invokeMock);
    const user = userEvent.setup();
    render(<ProtocolBackends />);
    await user.click(part().getByRole("button", { name: "Add backend" }));
    expect(screen.getByRole("dialog", { name: "Add backend" })).toBeInTheDocument();
    expect(dialog().getByTestId("protocol-dialog-name")).toHaveValue("");
    expect(dialog().getByRole("radio", { name: "A2A" })).toBeChecked();
  });

  it("PAS-FR-ZRLP, PAS-FR-MGXU: the A2A Connection group, with a protocol control fixed once the backend exists", async () => {
    wireProtocolBackends(invokeMock, { list: [a2aBackend()] });
    const user = userEvent.setup();
    render(<ProtocolBackends />);
    await user.click(await screen.findByTestId("protocol-backend-pab-a2a"));
    expect(dialog().getByLabelText("Name")).toHaveValue("Acme reviewer");
    expect(dialog().getByRole("radio", { name: "A2A" })).toBeChecked();
    expect(dialog().getByRole("radio", { name: "A2A" })).toBeDisabled();
    expect(dialog().getByRole("radio", { name: "ACP" })).toBeDisabled();
    expect(dialog().getByLabelText("Agent URL")).toHaveValue("https://agents.acme.dev");
    expect(dialog().getByText(/\/\.well-known\/agent-card\.json/)).toBeInTheDocument();
  });

  it("PAS-FR-VUPT, PAS-FR-RLAE: ACP shows its transports; a remote one has an Endpoint, a container has Image, Command, and Environment variables", async () => {
    wireProtocolBackends(invokeMock);
    const user = userEvent.setup();
    render(<ProtocolBackends />);
    await user.click(part().getByRole("button", { name: "Add backend" }));
    // PAS-FR-RLAE: an address that is not encrypted has a warning, and Verify stays.
    const plain = () => dialog().queryByTestId("protocol-dialog-plain");
    await user.type(dialog().getByLabelText("Agent URL"), "http://10.0.0.5");
    expect(plain()).toHaveTextContent(PLAIN_ENDPOINT_WARNING);
    await user.clear(dialog().getByLabelText("Agent URL"));
    await user.click(dialog().getByRole("radio", { name: "ACP" }));
    const transports = ["WebSocket", "Streamable HTTP", "Container (stdio)"];
    for (const name of transports) expect(dialog().getByRole("radio", { name })).toBeInTheDocument();
    expect(dialog().getByLabelText("Endpoint")).toBeInTheDocument();
    expect(dialog().queryByLabelText("Agent URL")).toBeNull();

    expect(plain()).toBeNull();
    await user.type(dialog().getByLabelText("Endpoint"), "ws://10.0.0.5/acp");
    expect(plain()).toHaveTextContent(PLAIN_ENDPOINT_WARNING);
    expect(dialog().getByRole("button", { name: "Verify" })).toBeEnabled();

    await user.click(dialog().getByRole("radio", { name: "Streamable HTTP" }));
    expect(dialog().getByLabelText("Endpoint")).toBeInTheDocument();
    expect(plain()).toBeInTheDocument();

    await user.click(dialog().getByRole("radio", { name: "Container (stdio)" }));
    expect(dialog().queryByLabelText("Endpoint")).toBeNull();
    expect(plain()).toBeNull();
    for (const label of ["Image", "Command", "Environment variables"]) {
      expect(dialog().getByLabelText(label)).toBeInTheDocument();
    }
  });

  it("PAS-FR-HSLB: Bearer token shows an empty password field with the masked hint; Container offers None alone", async () => {
    wireProtocolBackends(invokeMock, { list: [a2aBackend()] });
    const user = userEvent.setup();
    render(<ProtocolBackends />);
    await user.click(await screen.findByTestId("protocol-backend-pab-a2a"));
    const auth = dialog().getByLabelText("Authentication") as HTMLSelectElement;
    expect(Array.from(auth.options).map((o) => o.textContent)).toEqual(["None", "Bearer token"]);
    expect(auth.value).toBe("bearer");
    const token = dialog().getByLabelText("Token");
    expect(token).toHaveAttribute("type", "password");
    expect(token).toHaveValue("");
    expect(token).toHaveAttribute("placeholder", "••••a71c");
    expect(dialog().getByText("An empty field keeps the stored token.")).toBeInTheDocument();

    cleanup();
    wireProtocolBackends(invokeMock);
    render(<ProtocolBackends />);
    await user.click(screen.getByRole("button", { name: "Add backend" }));
    await user.selectOptions(dialog().getByLabelText("Authentication"), "bearer");
    await user.click(dialog().getByRole("radio", { name: "ACP" }));
    await user.click(dialog().getByRole("radio", { name: "Container (stdio)" }));
    const boxAuth = dialog().getByLabelText("Authentication") as HTMLSelectElement;
    expect(Array.from(boxAuth.options).map((o) => o.textContent)).toEqual(["None"]);
    expect(boxAuth.value).toBe("none");
    expect(dialog().queryByLabelText("Token")).toBeNull();
  });

  it("PAS-FR-ICOX: an auth kind this build does not know reads as Unknown sign-in method, with what to do", async () => {
    wireProtocolBackends(invokeMock, {
      list: [a2aBackend({ auth: { kind: "mtls" }, state: "auth_unsupported" })],
    });
    const user = userEvent.setup();
    render(<ProtocolBackends />);
    await user.click(await screen.findByTestId("protocol-backend-pab-a2a"));
    const auth = dialog().getByLabelText("Authentication") as HTMLSelectElement;
    expect(auth.selectedOptions[0].textContent).toBe("Unknown sign-in method");
    expect(dialog().getByText(/Choose None or Bearer token, and verify again/)).toBeInTheDocument();
  });

  it("PAS-FR-DAPW, PAS-FR-RTYG: Verify of a new backend sends no id, the name, and the config; the backend exists only after it", async () => {
    const stored = a2aBackend({ id: "pab-new", name: "Scout", url: "https://scout.example" });
    wireProtocolBackends(invokeMock, { verify: () => Promise.resolve(stored) });
    const user = userEvent.setup();
    render(<ProtocolBackends />);
    await screen.findByTestId("protocol-backends-empty");
    await user.click(part().getByRole("button", { name: "Add backend" }));
    await user.type(dialog().getByLabelText("Name"), "Scout");
    await user.type(dialog().getByLabelText("Agent URL"), "https://scout.example");
    expect(dialog().getByTestId("protocol-dialog-status")).toHaveTextContent("Not verified");
    // Editing invokes nothing, and adds no row.
    expect(commands()).toEqual(["list_protocol_backends"]);
    expect(screen.queryByTestId("protocol-backend-pab-new")).toBeNull();

    await user.click(dialog().getByRole("button", { name: "Verify" }));
    await waitFor(() =>
      expect(dialog().getByTestId("protocol-dialog-status")).toHaveTextContent(/^Verified · \d{4}-\d{2}-\d{2} \d{2}:\d{2}$/),
    );
    expect(argsOf("verify_protocol_backend")).toEqual({
      id: null,
      name: "Scout",
      config: { protocol: "a2a", transport: "a2a_jsonrpc", url: "https://scout.example", auth: { kind: "none" } },
    });
    expect(screen.getByTestId("protocol-backend-pab-new")).toBeInTheDocument();
    // The dialog stays open on the stored backend, with its protocol fixed.
    expect(dialog().getByRole("radio", { name: "A2A" })).toBeDisabled();
  });

  it("PAS-FR-DAPW: an existing backend verifies by its id, a container sends its image, command, and entries", async () => {
    const box = acpBackend({
      id: "pab-box",
      name: "Goose local",
      transport: "acp_stdio",
      url: null,
      image: "goose:1",
      command: ["goose", "acp"],
      envVars: ["MODE=fast"],
    });
    wireProtocolBackends(invokeMock, { list: [box], verify: () => Promise.resolve(box) });
    const user = userEvent.setup();
    render(<ProtocolBackends />);
    await user.click(await screen.findByTestId("protocol-backend-pab-box"));
    expect(dialog().getByLabelText("Command")).toHaveValue("goose\nacp");
    await user.type(dialog().getByLabelText("Environment variables"), "\nLEVEL=2");
    await user.click(dialog().getByRole("button", { name: "Verify" }));
    await waitFor(() => expect(commands()).toContain("verify_protocol_backend"));
    expect(argsOf("verify_protocol_backend")).toEqual({
      id: "pab-box",
      name: null,
      config: {
        protocol: "acp",
        transport: "acp_stdio",
        image: "goose:1",
        command: ["goose", "acp"],
        envVars: ["MODE=fast", "LEVEL=2"],
        auth: { kind: "none" },
      },
    });
  });

  it("PAS-FR-DAPW: a failure is named in words the author can act on", async () => {
    wireProtocolBackends(invokeMock, { list: [a2aBackend()], verify: () => Promise.reject("not_an_a2a_agent") });
    const user = userEvent.setup();
    render(<ProtocolBackends />);
    await user.click(await screen.findByTestId("protocol-backend-pab-a2a"));
    await user.click(dialog().getByRole("button", { name: "Verify" }));
    const error = await dialog().findByTestId("protocol-dialog-verify-error");
    expect(error).toHaveTextContent("not as an A2A agent");
    expect(error.textContent).not.toContain("not_an_a2a_agent");
  });

  it("PAS-FR-RTYG: an edit of a stored backend's connection returns it to an unverified presentation, and undoing it restores it", async () => {
    wireProtocolBackends(invokeMock, { list: [a2aBackend()] });
    const user = userEvent.setup();
    render(<ProtocolBackends />);
    await user.click(await screen.findByTestId("protocol-backend-pab-a2a"));
    const status = dialog().getByTestId("protocol-dialog-status");
    expect(status).toHaveTextContent("Verified · ");
    const url = dialog().getByLabelText("Agent URL");
    await user.type(url, "/v2");
    expect(status).toHaveTextContent("Not verified. Verify to store the changes.");
    expect(status).toHaveAttribute("data-edited", "true");
    await user.clear(url);
    await user.type(url, "https://agents.acme.dev");
    expect(status).toHaveTextContent("Verified · ");
    expect(commands()).toEqual(["list_protocol_backends"]);
  });

  it("PAS-FR-TWHM: a typed token goes to Verify and nowhere else: no field, status, error, or log record", async () => {
    const secret = "tok-SECRET-value-9876";
    const stub = wireProtocolBackends(invokeMock, { list: [a2aBackend()] });
    stub.verify = () => Promise.reject("rejected");
    const user = userEvent.setup();
    render(<ProtocolBackends />);
    await user.click(await screen.findByTestId("protocol-backend-pab-a2a"));
    await user.type(dialog().getByLabelText("Token"), secret);
    await user.click(dialog().getByRole("button", { name: "Verify" }));
    await dialog().findByTestId("protocol-dialog-verify-error");
    expect(argsOf("verify_protocol_backend")).toMatchObject({ config: { auth: { kind: "bearer", secret } } });
    expect(dialog().getByTestId("protocol-dialog-verify-error").textContent).not.toContain(secret);
    expect(dialog().getByTestId("protocol-dialog-status").textContent).not.toContain(secret);

    stub.verify = () => Promise.resolve(a2aBackend({ maskedHint: "9876" }));
    await user.click(dialog().getByRole("button", { name: "Verify" }));
    await waitFor(() => expect(dialog().getByLabelText("Token")).toHaveValue(""));
    expect(document.body.innerHTML).not.toContain(secret);
    flushLogs();
    const records = invokeMock.mock.calls
      .filter((c) => c[0] === "append_log_records")
      .flatMap((c) => (c[1] as { records: LogInput[] }).records);
    expect(records.length).toBeGreaterThan(0);
    expect(JSON.stringify(records)).not.toContain(secret);
    expect(JSON.stringify(records)).not.toContain("agents.acme.dev");
  });
});
