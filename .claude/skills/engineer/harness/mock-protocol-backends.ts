/*
 * Protocol agent backends stand-in (PAB-protocol-agent-backends.md), for UI
 * auditing only.
 *
 * The Protocol backends part of Global settings → Agentic AI
 * (PAS-protocol-agent-settings.md) and the Work agent and Review agent rows of
 * Project settings → Implementation (SET-FR-EHKP). The seeded list holds one
 * verified A2A backend that serves Review, and one verified ACP WebSocket
 * backend that serves Work. `?protocol=empty` starts with no backend.
 * `?protocol=loadFail` refuses each list. A URL with `unreachable` in it fails
 * the verification with `unreachable`.
 */

import { NOT_HANDLED } from "./mock-github-polling";

const query = new URLSearchParams(location.search);
const mode = query.get("protocol");

const SERVES = { serves: true, cause: null };
const NOT_BOUND = { serves: false, cause: "stage_not_bound" };
const NOT_VERIFIED = { serves: false, cause: "not_verified" };

const reviewerCard = {
  name: "Acme reviewer",
  description: "Reviews a change against its specification.",
  version: "2.3",
  interface: { url: "https://agents.acme.dev/a2a", protocolVersion: "1.0", tenant: null },
  streaming: true,
  defaultInputModes: ["text/plain"],
  defaultOutputModes: ["text/plain"],
  securitySchemeTypes: ["http"],
  skills: [
    {
      id: "review-change",
      name: "Review a change",
      description: "Reads a diff and returns findings.",
      tags: ["review", "code-review"],
      inputModes: ["text/plain"],
      outputModes: ["text/plain"],
    },
    {
      id: "summarize",
      name: "Summarize",
      description: "Writes a short summary of a document.",
      tags: ["docs"],
      inputModes: ["text/plain"],
      outputModes: ["text/plain"],
    },
  ],
};

let backends: any[] =
  mode === "empty"
    ? []
    : [
        {
          id: "pab-18c2f-0",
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
          suitability: { work: NOT_BOUND, review: SERVES },
          state: "verified",
          warnings: [],
          verifiedAt: "2026-12-18T14:02:00Z",
          card: reviewerCard,
          agent: null,
        },
        {
          id: "pab-18c30-1",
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
          suitability: { work: SERVES, review: NOT_BOUND },
          state: "verified",
          warnings: [],
          verifiedAt: "2026-12-17T09:30:00Z",
          card: null,
          agent: {
            name: "gemini-cli",
            title: "Gemini coder",
            version: "0.9.1",
            protocolVersion: 1,
            loadSession: true,
            resumeSession: true,
            closeSession: false,
            authMethods: [{ id: "oauth-personal", name: "Google sign-in" }],
          },
        },
      ];

let next = 2;

/** PAB-FR-FUAV: the suitability of one stage. */
function suits(b: any, stage: "work" | "review") {
  if (b.state !== "verified") return NOT_VERIFIED;
  const binding = b.stages[stage];
  if (!binding) return NOT_BOUND;
  if (b.protocol === "a2a") {
    if (!b.card?.skills.some((s: any) => s.id === binding.skillId)) {
      return { serves: false, cause: "skill_missing" };
    }
    if (!b.card.streaming) return { serves: false, cause: "streaming_unsupported" };
  }
  return SERVES;
}

function refresh(b: any) {
  b.suitability = { work: suits(b, "work"), review: suits(b, "review") };
  return b;
}

/** AIC-FR-TYCZ: the backends as stage choices. */
export function protocolStageChoices() {
  return backends.map((b) => ({
    ref: `protocol:${b.id}`,
    name: b.name,
    protocol: b.protocol,
    transport: b.transport,
    work: b.suitability.work,
    review: b.suitability.review,
  }));
}

/** SET-FR-NCSF: whether a backend reference can be stored for a stage. */
export function checkProtocolStageChoice(ref: string, stage: "work" | "review") {
  const b = backends.find((x) => `protocol:${x.id}` === ref);
  if (!b) throw "unknown_backend";
  if (b.state !== "verified") throw "not_verified";
  if (!b.suitability[stage].serves) throw "stage_not_served";
}

/** The commands of PAB-FR-HRAT, PAB-FR-AXLN, PAB-FR-KXGH, and PAB-FR-LPSA. */
export function protocolBackendsInvoke(cmd: string, a: Record<string, any>): unknown {
  switch (cmd) {
    case "list_protocol_backends":
      if (mode === "loadFail") return Promise.reject("io");
      return backends;
    case "verify_protocol_backend": {
      const config = a.config ?? {};
      const remote = config.transport !== "acp_stdio";
      if (remote && !config.url) return Promise.reject("url_empty");
      if (!remote && !config.image) return Promise.reject("image_empty");
      if (!remote && !(config.command ?? []).length) return Promise.reject("command_empty");
      if (remote && String(config.url).includes("unreachable")) return Promise.reject("unreachable");
      let b = a.id ? backends.find((x) => x.id === a.id) : null;
      if (a.id && !b) return Promise.reject("not_found");
      if (!b) {
        if (!a.name) return Promise.reject("name_empty");
        if (backends.some((x) => x.name === a.name)) return Promise.reject("name_taken");
        b = {
          id: `pab-mock-${next++}`,
          name: a.name,
          codeExchange: config.protocol === "a2a" ? "git_branch" : "served_workspace",
          workspaceImage: null,
          permissionPolicy: config.protocol === "a2a" ? "allow_in_scope" : "ask_author",
          stages: { work: null, review: null },
          keyState: "unset",
          maskedHint: null,
          warnings: [],
        };
        backends.push(b);
      }
      b.protocol = config.protocol;
      b.transport = config.transport;
      b.url = remote ? config.url : null;
      b.image = remote ? null : config.image;
      b.command = remote ? [] : config.command;
      b.envVars = remote ? [] : (config.envVars ?? []);
      b.auth = { kind: config.auth?.kind ?? "none" };
      if (config.auth?.kind === "bearer") {
        if (typeof config.auth.secret === "string") {
          b.keyState = "set";
          b.maskedHint = config.auth.secret.length >= 8 ? config.auth.secret.slice(-4) : null;
        } else if (b.keyState !== "set") {
          return Promise.reject("token_missing");
        }
      } else {
        b.keyState = "unset";
        b.maskedHint = null;
      }
      b.state = "verified";
      b.verifiedAt = new Date().toISOString();
      b.card = b.protocol === "a2a" ? { ...reviewerCard, name: b.name } : null;
      b.agent =
        b.protocol === "acp"
          ? {
              name: "mock-agent",
              title: b.name,
              version: "1.0.0",
              protocolVersion: 1,
              loadSession: true,
              resumeSession: false,
              closeSession: false,
              authMethods: [],
            }
          : null;
      return refresh(b);
    }
    case "update_protocol_backend_settings": {
      const b = backends.find((x) => x.id === a.id);
      if (!b) return Promise.reject("not_found");
      const s = a.settings ?? {};
      if (s.name !== undefined) {
        if (!String(s.name).trim()) return Promise.reject("name_empty");
        if (backends.some((x) => x.id !== b.id && x.name === s.name)) return Promise.reject("name_taken");
        b.name = s.name;
      }
      if (s.stages) {
        for (const stage of ["work", "review"] as const) {
          const binding = s.stages[stage];
          if (b.protocol === "a2a" && binding && !b.card?.skills.some((k: any) => k.id === binding.skillId)) {
            return Promise.reject("unknown_skill");
          }
        }
        b.stages = s.stages;
      }
      if (s.permissionPolicy) b.permissionPolicy = s.permissionPolicy;
      if (s.codeExchange) b.codeExchange = s.codeExchange;
      if (s.workspaceImage !== undefined) b.workspaceImage = s.workspaceImage === "" ? null : s.workspaceImage;
      return refresh(b);
    }
    case "remove_protocol_backend":
      backends = backends.filter((x) => x.id !== a.id);
      return backends;
    default:
      return NOT_HANDLED;
  }
}
