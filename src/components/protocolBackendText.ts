/**
 * The words the protocol backend surfaces show: chips, causes, refusals, and
 * the one-line summary of a backend (`PAS-protocol-agent-settings.md`,
 * `SET-project-settings.md` SET-FR-BUDZ, `GSD-graduation-start-dialog.md`
 * GSD-FR-YDJG, GSD-FR-RMIL). Pure, so every wording is testable directly.
 */
import type {
  GraduationStage,
  ProtocolBackendState,
  ProtocolKind,
  ProtocolTransport,
  SuitabilityCause,
} from "../types";
import { tlsErrorMessage } from "../tlsError";

/** PAS-FR-FDPK: the protocol chip. */
export function protocolLabel(protocol: ProtocolKind): string {
  return protocol === "a2a" ? "A2A" : "ACP";
}

/** PAS-FR-FDPK: the transport of an ACP backend, or `null` for A2A. */
export function transportLabel(transport: ProtocolTransport): string | null {
  switch (transport) {
    case "acp_websocket":
      return "WebSocket";
    case "acp_http":
      return "HTTP";
    case "acp_stdio":
      return "Container";
    default:
      return null;
  }
}

/**
 * SET-FR-BUDZ / GSD-FR-YDJG: `Gemini coder · ACP · WebSocket`, or
 * `Acme reviewer · A2A` for an A2A backend.
 */
export function backendSummary(backend: {
  name: string;
  protocol: ProtocolKind;
  transport: ProtocolTransport;
}): string {
  const transport = transportLabel(backend.transport);
  return [backend.name, protocolLabel(backend.protocol), transport]
    .filter((part): part is string => part !== null && part !== "")
    .join(" · ");
}

/** PAS-FR-KVMI: the state chip. Only `verified` uses the success colour. */
export function stateLabel(state: ProtocolBackendState): string {
  switch (state) {
    case "verified":
      return "Verified";
    case "key_unavailable":
      return "Token missing";
    case "auth_unsupported":
      return "Unknown sign-in method";
    default:
      return "Not verified";
  }
}

/** PAS-FR-OYCL / SET-FR-BUDZ: a suitability cause in words. */
export function causeWords(cause: SuitabilityCause | null): string {
  switch (cause) {
    case "not_verified":
      return "not verified";
    case "stage_not_bound":
      return "not bound to this stage";
    case "skill_missing":
      return "the skill is missing from the card";
    case "streaming_unsupported":
      return "the agent does not stream";
    default:
      return "can run this stage";
  }
}

/** The display name of a stage. */
export function stageLabel(stage: GraduationStage): string {
  return stage === "work" ? "Work" : "Review";
}

/**
 * PAS-FR-DAPW: a typed failure of "verify protocol backend" or "update
 * protocol backend settings", in words the author can act on. Nothing the
 * author typed is quoted back (PAS-FR-TWHM).
 */
export function protocolErrorMessage(e: unknown): string {
  const raw = typeof e === "string" ? e : e instanceof Error ? e.message : "";
  const tls = tlsErrorMessage(raw);
  if (tls) return tls;
  const colon = raw.indexOf(":");
  const code = colon === -1 ? raw : raw.slice(0, colon);
  const detail = colon === -1 ? "" : raw.slice(colon + 1).trim();
  switch (code) {
    case "url_empty":
      return "Enter the URL before verifying.";
    case "url_invalid":
      return "That URL is not usable. Use http or https, or ws or wss for a WebSocket, with no user name, query, or fragment.";
    case "image_empty":
      return "Enter the container image before verifying.";
    case "command_empty":
      return "Enter the command the container runs before verifying.";
    case "auth_unsupported":
      return "Choose None or Bearer token, then verify again.";
    case "token_malformed":
      return "That is not a valid token. A token holds no spaces or control characters.";
    case "token_missing":
      return "This backend needs a bearer token. Enter one and verify again.";
    case "wrong_config_kind":
      return "That combination of settings does not apply to this protocol.";
    case "unknown_skill":
      return "That skill is not on the agent's card. Verify the backend again.";
    case "not_an_a2a_agent":
      return "That URL answered, but not as an A2A agent with a usable JSON-RPC interface. A card at an https address cannot name an http interface.";
    case "protocol_version_unsupported":
      return "The agent speaks a protocol version Synthesis does not support.";
    case "image_unavailable":
      return detail
        ? `The container could not start: ${detail}`
        : "The container could not start.";
    case "unreachable":
      return "The agent could not be reached. Check the URL and your network.";
    case "rejected":
      return "The agent refused the request. Check the bearer token.";
    case "timed_out":
      return "The agent did not answer in time.";
    case "keychain_unavailable":
      return "The system keychain would not answer, so the token was not stored.";
    case "protocol_error":
      return "The agent answered with a message Synthesis could not read.";
    case "not_found":
      return "This backend no longer exists.";
    case "name_empty":
      return "Enter a name for the backend.";
    case "name_taken":
      return "Another backend already has that name.";
    case "env_var_invalid":
      return `Environment variable entry ${detail} is not written as NAME=value.`;
    case "env_var_reserved":
      return `${detail} is set by Synthesis and cannot be used here.`;
    default:
      return raw || "operation failed";
  }
}

/** GSD-FR-RMIL: the codes of a protocol backend refusal of a graduation start. */
export const BACKEND_START_REFUSALS = [
  "backend_not_verified",
  "stage_not_served",
  "exchange_no_remote",
  "exchange_no_token",
  "image_empty",
] as const;

export type BackendStartRefusalCode = (typeof BACKEND_START_REFUSALS)[number];

/** GSD-FR-RMIL: one refusal, read from its wire text. */
export interface BackendStartRefusal {
  code: BackendStartRefusalCode;
  stage: GraduationStage;
  backendId: string;
}

/**
 * GSD-FR-RMIL: read `<code>:<stage>:<backend id>`, or `null` for a message that
 * is not a protocol backend refusal.
 */
export function parseBackendStartRefusal(raw: unknown): BackendStartRefusal | null {
  const text = typeof raw === "string" ? raw : raw instanceof Error ? raw.message : "";
  const parts = text.split(":");
  if (parts.length < 3) return null;
  const [code, stage, ...rest] = parts;
  if (!(BACKEND_START_REFUSALS as readonly string[]).includes(code)) return null;
  if (stage !== "work" && stage !== "review") return null;
  const backendId = rest.join(":");
  if (backendId === "") return null;
  return { code: code as BackendStartRefusalCode, stage, backendId };
}

/** GSD-FR-RMIL: the correction of each refusal, in words. */
export function backendStartRefusalMessage(refusal: BackendStartRefusal): string {
  switch (refusal.code) {
    case "backend_not_verified":
      return "This backend is not verified. Verify it in Settings → AI providers → Agentic AI.";
    case "stage_not_served":
      return "This backend does not serve this stage. Bind it to the stage in Settings → AI providers → Agentic AI.";
    case "exchange_no_remote":
      return "This backend exchanges code through Git. Add a GitHub origin remote to the project.";
    case "exchange_no_token":
      return "This backend exchanges code through Git. Add a GitHub token for the origin remote in Settings → GitHub and delivery → GitHub.";
    case "image_empty":
      return "This backend has no container image. Set the container image in Settings → AI providers → Agentic AI.";
  }
}
