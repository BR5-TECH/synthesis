/**
 * The records and the invoke stand-in that the Protocol backends tests build
 * from (`PAS-protocol-agent-settings.md`).
 */
import type { Mock } from "vitest";

import type { A2aCardSummary, AcpAgentSummary, ProtocolBackend } from "../types";

export const CARD: A2aCardSummary = {
  name: "Acme reviewer",
  description: "Reviews a change.",
  version: "2.3",
  interface: { url: "https://agents.acme.dev/a2a", protocolVersion: "1.0", tenant: null },
  streaming: true,
  defaultInputModes: ["text/plain"],
  defaultOutputModes: ["text/plain"],
  securitySchemeTypes: ["http", "oauth2"],
  skills: [
    {
      id: "summarize",
      name: "Summarize",
      description: "Writes a summary.",
      tags: ["docs"],
      inputModes: [],
      outputModes: [],
    },
    {
      id: "review-change",
      name: "Review a change",
      description: "Reads a diff and returns findings.",
      tags: ["Review", "code-review"],
      inputModes: [],
      outputModes: [],
    },
  ],
};

export const AGENT: AcpAgentSummary = {
  name: "gemini-cli",
  title: "Gemini coder",
  version: "0.9.1",
  protocolVersion: 1,
  loadSession: true,
  resumeSession: true,
  closeSession: false,
  authMethods: [{ id: "oauth-personal", name: "Google sign-in" }],
};

/** A verified A2A backend that serves Review. */
export function a2aBackend(over: Partial<ProtocolBackend> = {}): ProtocolBackend {
  return {
    id: "pab-a2a",
    name: "Acme reviewer",
    protocol: "a2a",
    transport: "a2a_jsonrpc",
    url: "https://agents.acme.dev",
    image: null,
    command: [],
    envVars: [],
    auth: { kind: "bearer" },
    keyState: "set",
    maskedHint: "a71c",
    codeExchange: "git_branch",
    workspaceImage: null,
    permissionPolicy: "allow_in_scope",
    stages: { work: null, review: { skillId: "review-change" } },
    suitability: {
      work: { serves: false, cause: "stage_not_bound" },
      review: { serves: true, cause: null },
    },
    state: "verified",
    warnings: [],
    verifiedAt: "2026-12-18T14:02:00Z",
    card: CARD,
    agent: null,
    ...over,
  };
}

/** A verified ACP WebSocket backend that serves Work. */
export function acpBackend(over: Partial<ProtocolBackend> = {}): ProtocolBackend {
  return {
    id: "pab-acp",
    name: "Gemini coder",
    protocol: "acp",
    transport: "acp_websocket",
    url: "wss://acp.gemini.example/agent",
    image: null,
    command: [],
    envVars: [],
    auth: { kind: "none" },
    keyState: "unset",
    maskedHint: null,
    codeExchange: "served_workspace",
    workspaceImage: "ghcr.io/acme/terminal:1",
    permissionPolicy: "ask_author",
    stages: { work: { skillId: null }, review: null },
    suitability: {
      work: { serves: true, cause: null },
      review: { serves: false, cause: "stage_not_bound" },
    },
    state: "verified",
    warnings: [],
    verifiedAt: "2026-12-17T09:30:00Z",
    card: null,
    agent: AGENT,
    ...over,
  };
}

/** What a test lets the stand-in answer. */
export interface ProtocolBackendStub {
  list: ProtocolBackend[];
  /** A rejection of "list protocol backends", or `null`. */
  listFails: string | null;
  /** Holds the list read until the test calls `release`. */
  holdList: boolean;
  release: (() => void) | null;
  verify: (args: Record<string, unknown>) => Promise<ProtocolBackend>;
  update: (args: Record<string, unknown>) => Promise<ProtocolBackend>;
  remove: (args: Record<string, unknown>) => Promise<ProtocolBackend[]>;
}

/**
 * Route each command by its name. The log flush is answered, and a command
 * the test does not expect is a rejected promise.
 */
export function wireProtocolBackends(
  invokeMock: Mock,
  over: Partial<ProtocolBackendStub> = {},
): ProtocolBackendStub {
  const stub: ProtocolBackendStub = {
    list: [],
    listFails: null,
    holdList: false,
    release: null,
    verify: () => Promise.reject("unreachable"),
    update: () => Promise.reject("not_found"),
    remove: () => Promise.resolve([]),
    ...over,
  };
  invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve(undefined);
      case "list_protocol_backends":
        if (stub.listFails) return Promise.reject(stub.listFails);
        if (stub.holdList) {
          return new Promise((resolve) => {
            stub.release = () => resolve(stub.list);
          });
        }
        return Promise.resolve(stub.list);
      case "verify_protocol_backend":
        return stub.verify(args ?? {});
      case "update_protocol_backend_settings":
        return stub.update(args ?? {});
      case "remove_protocol_backend":
        return stub.remove(args ?? {});
      default:
        return Promise.reject(new Error(`unexpected command ${cmd}`));
    }
  });
  return stub;
}

/** The commands invoked so far, without the background log flush. */
export const protocolCommands = (invokeMock: Mock) =>
  invokeMock.mock.calls.map((c) => c[0] as string).filter((c) => c !== "append_log_records");
