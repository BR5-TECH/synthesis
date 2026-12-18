import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetLogBufferForTest } from "../logging";
import type { ProtocolBackend } from "../types";
import {
  AGENT,
  CARD,
  a2aBackend,
  acpBackend,
  protocolCommands,
  wireProtocolBackends,
} from "../test/protocolBackendFixtures";
import { ProtocolBackendDialog } from "./ProtocolBackendDialog";
import { ProtocolBackends } from "./ProtocolBackends";

// PAS-FR-UXBN through PAS-FR-LJOF: the groups of the backend dialog below
// the Connection group.
const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

const commands = () => protocolCommands(invokeMock);
const argsOf = (cmd: string) => {
  const calls = invokeMock.mock.calls.filter((c) => c[0] === cmd);
  return calls[calls.length - 1]?.[1] as Record<string, unknown>;
};
const group = (id: string) => within(screen.getByTestId(`protocol-dialog-${id}`));

function draw(backend: ProtocolBackend | null) {
  const props = { onSaved: vi.fn(), onRemoved: vi.fn(), onClose: vi.fn() };
  render(<ProtocolBackendDialog backend={backend} {...props} />);
  return props;
}

beforeEach(() => {
  invokeMock.mockReset();
  resetLogBufferForTest();
});
afterEach(cleanup);

describe("the Capabilities group", () => {
  it("PAS-FR-UXBN: A2A shows the card's name, version, protocol version, streaming, and each skill with its tags", () => {
    wireProtocolBackends(invokeMock);
    draw(a2aBackend());
    const caps = group("capabilities");
    expect(caps.getByTestId("protocol-dialog-card")).toHaveTextContent("Acme reviewer 2.3 · A2A 1.0 · streams");
    const skill = within(caps.getByTestId("protocol-dialog-skill-review-change"));
    expect(skill.getByText("Review a change")).toBeInTheDocument();
    expect(skill.getByText("Reads a diff and returns findings.")).toBeInTheDocument();
    expect(skill.getByLabelText("tag code-review")).toBeInTheDocument();
    expect(caps.queryByTestId("protocol-dialog-scheme-warning")).toBeNull();
  });

  it("PAS-FR-UXBN: ACP shows the agent's name, version, protocol version, resume, and its sign-in methods as not used", () => {
    wireProtocolBackends(invokeMock);
    draw(acpBackend());
    const caps = group("capabilities");
    expect(caps.getByTestId("protocol-dialog-agent")).toHaveTextContent(
      "Gemini coder 0.9.1 · ACP 1 · can resume a session",
    );
    expect(caps.getByTestId("protocol-dialog-auth-methods")).toHaveTextContent(
      "Sign-in methods, not used by Synthesis: Google sign-in",
    );
    cleanup();
    draw(acpBackend({ agent: { ...AGENT, resumeSession: false, authMethods: [] } }));
    expect(group("capabilities").getByTestId("protocol-dialog-agent")).toHaveTextContent("cannot resume a session");
    expect(screen.queryByTestId("protocol-dialog-auth-methods")).toBeNull();
  });

  it("PAS-FR-UXBN: a backend with no verification shows no Capabilities group", () => {
    wireProtocolBackends(invokeMock);
    draw(a2aBackend({ card: null, state: "unverified" }));
    expect(screen.queryByTestId("protocol-dialog-capabilities")).toBeNull();
  });

  it("PAS-FR-GPCJ: an auth_scheme_mismatch warning names the scheme types of the card", () => {
    wireProtocolBackends(invokeMock);
    draw(a2aBackend({ warnings: ["auth_scheme_mismatch"] }));
    expect(screen.getByTestId("protocol-dialog-scheme-warning")).toHaveTextContent(
      "The card asks for a sign-in that this backend does not send: http, oauth2.",
    );
  });
});

describe("the Stages group", () => {
  it("PAS-FR-YJTA: an A2A row is a select of the card's skills after Not used for this stage, with its suitability", () => {
    wireProtocolBackends(invokeMock);
    draw(a2aBackend());
    const review = screen.getByTestId("protocol-dialog-stage-review") as HTMLSelectElement;
    expect(review.value).toBe("review-change");
    expect(Array.from(review.options).map((o) => o.textContent)).toEqual([
      "Not used for this stage",
      "Summarize",
      "Review a change",
    ]);
    expect(screen.getByTestId("protocol-dialog-suits-review")).toHaveTextContent("can run this stage");
    expect(screen.getByTestId("protocol-dialog-suits-work")).toHaveTextContent("not bound to this stage");
  });

  it("PAS-FR-SLNQ: an unbound row suggests a skill whose tag names the stage, and binds nothing until it is chosen", () => {
    wireProtocolBackends(invokeMock);
    draw(a2aBackend({ stages: { work: null, review: null } }));
    const review = screen.getByTestId("protocol-dialog-stage-review") as HTMLSelectElement;
    expect(review.value).toBe("");
    expect(Array.from(review.options).map((o) => o.textContent)).toEqual([
      "Not used for this stage",
      "Review a change (suggested)",
      "Summarize",
    ]);
    // No skill has a tag of the Work stage.
    const work = screen.getByTestId("protocol-dialog-stage-work") as HTMLSelectElement;
    expect(Array.from(work.options).some((o) => o.textContent?.includes("suggested"))).toBe(false);
    expect(commands()).toEqual([]);
  });

  it("PAS-FR-YJTA, PAS-FR-NRDH: an ACP row is a check box that updates the stages at once", async () => {
    const stub = wireProtocolBackends(invokeMock);
    stub.update = (args) =>
      Promise.resolve(
        acpBackend({
          stages: (args.settings as { stages: ProtocolBackend["stages"] }).stages,
          suitability: { work: { serves: true, cause: null }, review: { serves: true, cause: null } },
        }),
      );
    const props = draw(acpBackend());
    const review = screen.getByRole("checkbox", { name: "Serve the Review stage" });
    expect(review).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Serve the Work stage" })).toBeChecked();
    await userEvent.click(review);
    await waitFor(() => expect(review).toBeChecked());
    expect(argsOf("update_protocol_backend_settings")).toEqual({
      id: "pab-acp",
      settings: { stages: { work: { skillId: null }, review: { skillId: null } } },
    });
    expect(props.onSaved).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId("protocol-dialog-suits-review")).toHaveTextContent("can run this stage");
  });

  it("PAS-FR-NRDH: a refused change keeps the previous value and renders the refusal inline", async () => {
    const stub = wireProtocolBackends(invokeMock);
    stub.update = () => Promise.reject("unknown_skill");
    draw(a2aBackend());
    const work = screen.getByTestId("protocol-dialog-stage-work") as HTMLSelectElement;
    await userEvent.selectOptions(work, "summarize");
    expect(await group("stages").findByRole("alert")).toHaveTextContent("That skill is not on the agent's card.");
    expect(work.value).toBe("");
    expect(argsOf("update_protocol_backend_settings")).toEqual({
      id: "pab-a2a",
      settings: { stages: { work: { skillId: "summarize" }, review: { skillId: "review-change" } } },
    });
  });

  it("PAS-FR-NRDH: the groups are disabled until the backend exists", () => {
    wireProtocolBackends(invokeMock);
    draw(null);
    for (const id of ["stages", "exchange", "permissions"]) {
      expect(screen.getByTestId(`protocol-dialog-${id}`)).toBeDisabled();
    }
    expect(screen.getByTestId("protocol-dialog-pending")).toBeInTheDocument();
    expect(screen.getByTestId("protocol-dialog-connection")).not.toBeDisabled();
  });
});

describe("the Code exchange and Permissions groups", () => {
  it("PAS-FR-CEZW, PAS-FR-PUWK: A2A reads as fixed statements", () => {
    wireProtocolBackends(invokeMock);
    draw(a2aBackend());
    expect(group("exchange").getByTestId("protocol-dialog-exchange-statement")).toHaveTextContent(
      /^Git branch\. The agent pushes to a branch on the project's GitHub remote/,
    );
    expect(group("exchange").queryByRole("radio")).toBeNull();
    expect(group("permissions").getByText("A2A agents send no permission requests.")).toBeInTheDocument();
    expect(group("permissions").queryByRole("radio")).toBeNull();
  });

  it("PAS-FR-CEZW, PAS-FR-PUWK: ACP offers two radios each, with a line that says what each means", () => {
    wireProtocolBackends(invokeMock);
    draw(acpBackend());
    const exchange = group("exchange");
    expect(exchange.getByRole("radio", { name: /Served workspace/ })).toBeChecked();
    expect(exchange.getByText(/gives the agent the run's files and runs its commands in a container/)).toBeInTheDocument();
    expect(exchange.getByRole("radio", { name: /Git branch/ })).not.toBeChecked();
    expect(exchange.getByText(/pushes to the project's GitHub remote with its own access/)).toBeInTheDocument();
    const permissions = group("permissions");
    expect(permissions.getByRole("radio", { name: /Ask me/ })).toBeChecked();
    expect(permissions.getByText("Each request waits in the run for an answer.")).toBeInTheDocument();
    expect(permissions.getByRole("radio", { name: /Allow within the run/ })).not.toBeChecked();
    expect(permissions.getByText(/Each request is approved, and you review the result/)).toBeInTheDocument();
  });

  it("PAS-FR-NRDH: a radio change updates at once", async () => {
    const stub = wireProtocolBackends(invokeMock);
    stub.update = (args) => Promise.resolve(acpBackend(args.settings as Partial<ProtocolBackend>));
    draw(acpBackend());
    await userEvent.click(group("permissions").getByRole("radio", { name: /Allow within the run/ }));
    await waitFor(() =>
      expect(group("permissions").getByRole("radio", { name: /Allow within the run/ })).toBeChecked(),
    );
    expect(argsOf("update_protocol_backend_settings")).toEqual({
      id: "pab-acp",
      settings: { permissionPolicy: "allow_in_scope" },
    });
    await userEvent.click(group("exchange").getByRole("radio", { name: /Git branch/ }));
    await waitFor(() => expect(argsOf("update_protocol_backend_settings")).toEqual({
      id: "pab-acp",
      settings: { codeExchange: "git_branch" },
    }));
  });

  it("PAS-FR-AIRD: a remote ACP backend in Served workspace has a Terminal image field, committed when it leaves focus", async () => {
    const stub = wireProtocolBackends(invokeMock);
    stub.update = (args) => Promise.resolve(acpBackend(args.settings as Partial<ProtocolBackend>));
    draw(acpBackend());
    const field = screen.getByLabelText("Terminal image");
    expect(field).toHaveValue("ghcr.io/acme/terminal:1");
    expect(screen.getByText("An empty field gives the agent no terminal.")).toBeInTheDocument();
    await userEvent.clear(field);
    expect(commands()).toEqual([]);
    await userEvent.tab();
    await waitFor(() =>
      expect(argsOf("update_protocol_backend_settings")).toEqual({
        id: "pab-acp",
        settings: { workspaceImage: "" },
      }),
    );
  });

  it("PAS-FR-AIRD, PAS-FR-NRDH: a refused Terminal image returns to the stored one", async () => {
    const stub = wireProtocolBackends(invokeMock);
    stub.update = () => Promise.reject("wrong_config_kind");
    draw(acpBackend());
    const field = screen.getByLabelText("Terminal image");
    await userEvent.clear(field);
    await userEvent.type(field, "other:2{Enter}");
    expect(await group("exchange").findByRole("alert")).toHaveTextContent(/does not apply/);
    await waitFor(() => expect(field).toHaveValue("ghcr.io/acme/terminal:1"));
  });

  it("PAS-FR-AIRD: the field is absent for a container and for Git branch", () => {
    wireProtocolBackends(invokeMock);
    draw(acpBackend({ transport: "acp_stdio", url: null, image: "goose:1", command: ["goose"] }));
    expect(screen.queryByLabelText("Terminal image")).toBeNull();
    cleanup();
    draw(acpBackend({ codeExchange: "git_branch" }));
    expect(screen.queryByLabelText("Terminal image")).toBeNull();
  });
});

describe("the name and the removal", () => {
  it("PAS-FR-NRDH: a name change of an existing backend updates when the field leaves focus; a refused name returns", async () => {
    const stub = wireProtocolBackends(invokeMock);
    stub.update = () => Promise.reject("name_taken");
    draw(a2aBackend());
    const name = screen.getByLabelText("Name");
    await userEvent.type(name, " 2");
    expect(commands()).toEqual([]);
    await userEvent.tab();
    expect(await screen.findByText("Another backend already has that name.")).toBeInTheDocument();
    expect(argsOf("update_protocol_backend_settings")).toEqual({
      id: "pab-a2a",
      settings: { name: "Acme reviewer 2" },
    });
    await waitFor(() => expect(name).toHaveValue("Acme reviewer"));
  });

  it("PAS-FR-LJOF: Remove backend asks in place, names the backend, then removes it and closes", async () => {
    const remaining = [acpBackend()];
    const stub = wireProtocolBackends(invokeMock);
    stub.remove = () => Promise.resolve(remaining);
    const props = draw(a2aBackend());
    await userEvent.click(screen.getByRole("button", { name: "Remove backend" }));
    const confirm = screen.getByTestId("protocol-dialog-confirm-remove");
    expect(confirm).toHaveTextContent(
      "Remove Acme reviewer? Projects that bind it cannot start runs of that stage until another agent is chosen.",
    );
    expect(commands()).toEqual([]);
    await userEvent.click(within(confirm).getByRole("button", { name: "Keep" }));
    expect(screen.queryByTestId("protocol-dialog-confirm-remove")).toBeNull();

    await userEvent.click(screen.getByRole("button", { name: "Remove backend" }));
    await userEvent.click(within(screen.getByTestId("protocol-dialog-confirm-remove")).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(props.onClose).toHaveBeenCalledTimes(1));
    expect(argsOf("remove_protocol_backend")).toEqual({ id: "pab-a2a" });
    expect(props.onRemoved).toHaveBeenCalledWith(remaining);
  });

  it("PAS-FR-LJOF: the confirmation takes focus on Remove, and Keep gives focus back to Remove backend", async () => {
    wireProtocolBackends(invokeMock);
    draw(a2aBackend());
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Remove backend" }));
    const confirm = screen.getByTestId("protocol-dialog-confirm-remove");
    await waitFor(() => expect(within(confirm).getByRole("button", { name: "Remove" })).toHaveFocus());
    await user.click(within(confirm).getByRole("button", { name: "Keep" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Remove backend" })).toHaveFocus());
    expect(commands()).toEqual([]);
  });

  it("PAS-FR-LJOF: Escape while the confirmation shows cancels the confirmation and keeps the dialog open", async () => {
    wireProtocolBackends(invokeMock);
    const props = draw(a2aBackend());
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Remove backend" }));
    await waitFor(() =>
      expect(
        within(screen.getByTestId("protocol-dialog-confirm-remove")).getByRole("button", { name: "Remove" }),
      ).toHaveFocus(),
    );
    await user.keyboard("{Escape}");
    expect(screen.queryByTestId("protocol-dialog-confirm-remove")).toBeNull();
    expect(props.onClose).not.toHaveBeenCalled();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Remove backend" })).toHaveFocus());
    expect(commands()).toEqual([]);

    // With no confirmation, Escape closes the dialog as before.
    await user.keyboard("{Escape}");
    expect(props.onClose).toHaveBeenCalledTimes(1);
  });

  it("PAS-FR-LJOF: a refused removal keeps the dialog and the confirmation open, with focus on Remove", async () => {
    const stub = wireProtocolBackends(invokeMock);
    stub.remove = () => Promise.reject("protocol_backend_not_found");
    const props = draw(a2aBackend());
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Remove backend" }));
    const confirm = screen.getByTestId("protocol-dialog-confirm-remove");
    const remove = within(confirm).getByRole("button", { name: "Remove" });
    await user.click(remove);
    await waitFor(() => expect(commands()).toContain("remove_protocol_backend"));
    await waitFor(() => expect(screen.getByRole("alert")).toBeInTheDocument());
    expect(props.onClose).not.toHaveBeenCalled();
    expect(screen.getByTestId("protocol-dialog-confirm-remove")).toBeInTheDocument();
    expect(remove).toHaveFocus();
  });

  it("PAS-FR-LJOF: a new backend has no Remove backend action", () => {
    wireProtocolBackends(invokeMock);
    draw(null);
    expect(screen.queryByRole("button", { name: "Remove backend" })).toBeNull();
  });

  it("PAS-FR-LJOF: the part drops the removed row", async () => {
    const stub = wireProtocolBackends(invokeMock, { list: [a2aBackend(), acpBackend()] });
    stub.remove = () => Promise.resolve([acpBackend()]);
    const user = userEvent.setup();
    render(<ProtocolBackends />);
    await user.click(await screen.findByTestId("protocol-backend-pab-a2a"));
    await user.click(screen.getByRole("button", { name: "Remove backend" }));
    await user.click(within(screen.getByTestId("protocol-dialog-confirm-remove")).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.queryByTestId("protocol-backend-pab-a2a")).toBeNull();
    expect(screen.getByTestId("protocol-backend-pab-acp")).toBeInTheDocument();
  });

  it("PAS-FR-UXBN: the card skills come from the stored card", () => {
    wireProtocolBackends(invokeMock);
    draw(a2aBackend({ card: { ...CARD, skills: [] } }));
    expect(group("capabilities").getByText("The card names no skills.")).toBeInTheDocument();
  });
});
