// Agentic integrations (AIC-agentic-integrations.md / AII-ai-integrations.md)
//
// Split out of one `types.ts` that had grown past four thousand lines.
// Every name is re-exported from `./index`, so `from "../types"` still
// resolves to the same set and no import site moved.

import type { CliVendorId } from "../cliVendors";

// --- Agentic integrations (AIC-agentic-integrations.md / AII-ai-integrations.md)

/**
 * The three supported agentic vendors (AIC-FR-01), each a coding-agent CLI.
 * Ids are stable and are what every command below is keyed by; the display
 * name travels on the record so the UI never has to carry its own table.
 */
export type AgenticVendorId = CliVendorId;

/**
 * Claude Code's authentication mode (AIC-FR-WNQR): a subscription's OAuth token,
 * or a Custom Gateway's URL and token. Null on every other vendor's record.
 */
export type ClaudeAuthMode = "subscription" | "custom_gateway";

/**
 * Codex's authentication mode (AIC-FR-UFYH): the login folder that Codex's own
 * `codex login` writes, or a ChatGPT workspace access token. Null on every
 * other vendor's record, and a Codex record with no stored mode reads as
 * `login_folder`.
 */
export type CodexAuthMode = "login_folder" | "access_token";

/** Where a stored binary path came from (AIC-FR-07). */
export type AgenticPathOrigin = "detected" | "user_supplied" | "unset";

/** Whether a record's credential is readable (AIC-FR-15). */
export type KeyState = "set" | "unset" | "unavailable";

/**
 * A record's state (AIC-FR-15), derived by the backend from the filesystem or
 * the keychain rather than stored — a binary deleted, or a keychain wiped, while
 * the app was closed reads as such on the next launch without anything having
 * written that down.
 */
export type AgenticState =
  | "unconfigured"
  | "verified"
  | "missing"
  | "key_unavailable";

/**
 * Whether a model list came from the backend itself or the application's bundled
 * catalog (AIC-FR-08 / AAP-FR-10). Rendered beneath the model selector so the
 * author knows whether they are looking at what their backend actually offers.
 */
export type ModelsOrigin = "probed" | "catalog";

/**
 * What a model declares about the reasoning it can be asked for (AAP-FR-24).
 *
 * Read from the provider, never authored here — it is what keeps the reasoning
 * offered to the author compatible with the model in front of them. The ladder
 * is per *model*, not per provider: the levels one model accepts are routinely
 * not the levels another accepts.
 *
 * `supportedEfforts` is null for a model that reasons but declares no levels of
 * its own, which the selector renders as off/on rather than as a ladder
 * (AII-FR-43).
 */
export interface ModelReasoning {
  /** Reasoning cannot be switched off, so no `off` entry is offered. */
  mandatory: boolean;
  /** Whether the model reasons when nothing is asked of it. */
  defaultEnabled?: boolean | null;
  /** This model's own ladder, in the order it declares (AII-FR-42). */
  supportedEfforts?: string[] | null;
  /** A member of `supportedEfforts` whenever both are present. */
  defaultEffort?: string | null;
}

export interface ModelOption {
  id: string;
  label: string;
  /** Absent where the model declares no reasoning at all (AAP-FR-24). */
  reasoning?: ModelReasoning | null;
  /**
   * AAP-FR-RTMZ: the route a Custom gateway model supports. Absent or null
   * means both routes. Only Custom gateway models carry a value.
   */
  mode?: ModelRoute | null;
  /**
   * AAP-FR-JQIJ: the context size an Ollama host reported for this Custom
   * model at the last verification. Absent or null where nothing was detected.
   */
  detectedContextSize?: number | null;
  /**
   * AAP-FR-JQIJ: the capabilities an Ollama host reported for this Custom
   * model, in the order the host gave them. Shown only (AII-FR-ZIEG).
   */
  detectedCapabilities?: string[] | null;
  /**
   * AAP-FR-35: whether this model takes an image in its input. False only where
   * the provider or the shipped catalog declares that it does not.
   */
  acceptsImageInput?: boolean;
  /** AAP-FR-35: whether the provider declares it. */
  imageInputDeclared?: boolean;
}

/** The routes a Custom gateway model can be called on (AAP-FR-RTMZ). */
export type ModelRoute = "chat" | "responses";

/**
 * What the author asked for (AAP-FR-27). Three shapes rather than a bare
 * string, because "reason at high" and "reason at whatever depth you like" are
 * different requests, and a model offering no ladder can only express the
 * second.
 */
export type ReasoningChoice =
  | { kind: "off" }
  | { kind: "on" }
  | { kind: "effort"; effort: string };

export interface EffortOption {
  id: string;
  label: string;
}

/**
 * AIC-FR-02: the ONLY representation of an agentic integration that crosses the
 * IPC boundary. The only key-derived field is `maskedHint`, the last four
 * characters (AIC-FR-20).
 *
 * Field names must match `AgenticIntegration` in `src-tauri/src/agentic.rs`
 * byte-for-byte: the Rust struct carries `#[serde(default)]` and does not deny
 * unknown fields, so a misspelled key here is not an error — it is silently
 * `undefined` at runtime.
 */
export interface AgenticIntegration {
  vendor: AgenticVendorId;
  displayName: string;
  binaryPath: string | null;
  pathOrigin: AgenticPathOrigin;
  /**
   * AIC-FR-25: the credential fields follow the credential. They describe
   * Claude Code's OAuth token and Codex's access token in `access_token` mode.
   * Codex in `login_folder` mode and OpenCode hold nothing, so they read
   * `unset` with a null hint.
   */
  keyState: KeyState;
  /**
   * The last four characters of the credential, and the only text derived from
   * it. For Claude Code this describes the OAuth token; the gateway token has
   * its own pair below.
   */
  maskedHint: string | null;
  /** Claude Code only (AIC-FR-25); null on every other record. */
  authMode?: ClaudeAuthMode | null;
  /** Claude Code only: the stored gateway base URL (AIC-FR-YXAB). */
  gatewayBaseUrl?: string | null;
  /** Claude Code only: the variable the gateway token is passed under (AIC-FR-CVPW). */
  gatewayTokenVar?: string | null;
  /** Claude Code only: whether the gateway token is readable (AIC-FR-25). */
  gatewayKeyState?: KeyState;
  /** Claude Code only: the last four characters of the gateway token. */
  gatewayMaskedHint?: string | null;
  /** Claude Code only: the author's `NAME=value` entries (AIC-FR-XTEZ). */
  envVars?: string[];
  /** Codex only (AIC-FR-UFYH); null or absent on every other record. */
  codexAuthMode?: CodexAuthMode | null;
  /** Whether this vendor requires a credential at all — true for Claude Code. */
  keyRequired: boolean;
  state: AgenticState;
  version: string | null;
  verifiedAt: string | null;
  models: ModelOption[];
  modelsOrigin: ModelsOrigin;
  /**
   * The model every turn kind uses unless `modelOverrides` names one for it.
   * `null` means the backend's own default, not an unconfigured state.
   */
  selectedModel: string | null;
  /**
   * AIC-FR-10: the turn kinds that use a model other than `selectedModel`,
   * keyed by turn kind. A kind absent from this map follows the default, so an
   * integration configured before any kind was distinguished reads back empty.
   * Independent of `effortOverrides`: a kind may take a model of its own and
   * the default effort, an effort of its own and the default model, both, or
   * neither.
   */
  modelOverrides: Record<string, string>;
  /**
   * Empty for a vendor with no notion of reasoning effort (AIC-FR-09). Where a
   * model carries a ladder of its own (`ModelOption.reasoning`), that ladder
   * decides which of these levels a selector offers (AIC-FR-SFMS), and this
   * list gives them their labels.
   */
  reasoningEfforts: EffortOption[];
  /** The effort every turn kind uses unless `effortOverrides` names one. */
  selectedEffort: string | null;
  /**
   * AIC-FR-10: the turn kinds that use something other than `selectedEffort`,
   * keyed by turn kind. A kind absent from this map follows the default, so an
   * integration configured before any kind was distinguished reads back empty.
   */
  effortOverrides: Record<string, string>;
  active: boolean;
}

/**
 * AIC-FR-10 / AIC-FR-TGJV / EAC-FR-IRRD: the kinds of work a run hands to an
 * agent backend, each able to carry a model and a reasoning effort of its own.
 *
 * The `id` is the canonical task kind the backend is keyed by; the label is what
 * the author reads. `semantic_rebase` is labelled Reconciliation, which is the
 * name the rest of the application gives that turn (AII-FR-23, AII-FR-24), and
 * `pr_maintenance` is the turn that writes pull request text, and `drift_check`
 * the turn that compares the HLD, the specifications, and the code (AII-FR-QDLW).
 *
 * An override the store holds against a kind outside this set is dropped when
 * the record is read (AIC-FR-QVWX), so a selection made by an older build
 * falls back to the record's default rather than naming a kind nothing runs.
 */
export const AGENTIC_TURN_KINDS = [
  { id: "work", label: "Work" },
  { id: "review", label: "Review" },
  { id: "semantic_rebase", label: "Reconciliation" },
  { id: "pr_maintenance", label: "PR maintenance" },
  { id: "drift_check", label: "Drift check" },
] as const;

export type AgenticTurnKind = (typeof AGENTIC_TURN_KINDS)[number]["id"];

/**
 * The vendor-shaped configuration a verification is asked to check
 * (AIC-FR-25). Supplying a field that does not belong to the vendor is refused
 * with `wrong_config_kind` rather than silently ignored.
 */
export interface AgenticVerifyConfig {
  path?: string | null;
  /**
   * Claude Code only (AIC-FR-26). Present when the author supplied a new token;
   * absent when they are keeping the one already in the keychain. Sending it to
   * any other vendor rejects `wrong_config_kind`.
   */
  oauthToken?: string | null;
  /**
   * Claude Code (AIC-FR-UFNB): absent means `subscription`. The gateway fields
   * below are sent only with `custom_gateway`, and `oauthToken` only without
   * it; the backend refuses the other combination as `wrong_config_kind`.
   *
   * Codex (AIC-FR-ISWS): `login_folder` with the path alone, or `access_token`
   * with the path and an optional `accessToken`.
   */
  authMode?: ClaudeAuthMode | CodexAuthMode;
  /**
   * Codex only, with `authMode = "access_token"` (AIC-FR-ISWS). Present when
   * the author typed a new token; absent keeps the stored one.
   */
  accessToken?: string | null;
  /**
   * Mistral Vibe only (AIC-FR-ZVLA). Present when the author typed a new API key;
   * absent keeps the stored one.
   */
  apiKey?: string | null;
  gatewayBaseUrl?: string | null;
  gatewayTokenVar?: string | null;
  /** Present when the author typed a new token; absent keeps the stored one (AIC-FR-IOWS). */
  gatewayToken?: string | null;
  /** Present when the entries changed; absent keeps the stored list (AIC-FR-SXVA). */
  envVars?: string[];
}

/**
 * AII-FR-50 / AIC-FR-27: the one pattern a Claude Code OAuth token may match.
 *
 * Structural and complete — it decides whether a value is *shaped* like a token
 * and nothing else. Ownership, expiry, and authenticity are deliberately not
 * tested, because doing so would mean a network call the section never makes.
 * The backend re-checks the identical pattern (`is_valid_oauth_token` in
 * `src-tauri/src/agentic.rs`), so a value that slipped past here still cannot
 * reach the keychain.
 */
export const CLAUDE_OAUTH_TOKEN_PATTERN = /^sk-ant-oat01-[A-Za-z0-9_-]+$/;

/** Whether `value` is shaped like a Claude Code OAuth token (AII-FR-50). */
export const isValidClaudeOauthToken = (value: string): boolean =>
  CLAUDE_OAUTH_TOKEN_PATTERN.test(value);

/** AIC-FR-BXFL / AII-FR-NXAV: the longest access token Codex's tab accepts. */
export const CODEX_ACCESS_TOKEN_MAX_BYTES = 16384;

/**
 * AII-FR-NXAV / AIC-FR-BXFL: whether `value`, trimmed, is shaped like a Codex
 * access token — non-empty, at most 16384 bytes, and free of whitespace and
 * control characters. Structural only: the format of the token itself is the
 * vendor's, so nothing more is tested. The backend re-checks the same rule.
 */
export function isValidCodexAccessToken(value: string): boolean {
  const token = value.trim();
  if (token === "") return false;
  if (new TextEncoder().encode(token).length > CODEX_ACCESS_TOKEN_MAX_BYTES) return false;
  // Whitespace (any Unicode space) and C0, DEL, and C1 control characters.
  return !/[\s\u0000-\u001f\u007f-\u009f]/u.test(token);
}

/**
 * How the open project resolved an integration — the value that decides what the
 * Project settings line says (AIC-FR-16 / AAP-FR-16). Shared by both levels,
 * because both resolve the same five ways.
 *
 * - `overridden` — this project names an integration of its own, and it works.
 * - `inherited` — no override; the user-global active integration applies,
 *   whether it was chosen explicitly or is the sole verified one.
 * - `override_unavailable` — the project's override was cleared or has stopped
 *   verifying; the resolved id names what is in effect instead, or is null.
 * - `none_selected` — something is configured, but nothing resolves.
 * - `none_configured` — nothing is configured at all; route the author to that
 *   level's own Global settings section (Conversational AI or Agentic AI).
 */
export type AiResolution =
  | "overridden"
  | "inherited"
  | "override_unavailable"
  | "none_selected"
  | "none_configured";

export interface ProjectAgenticIntegration {
  /** The vendor actually in effect, or null when nothing resolves. */
  vendor: AgenticVendorId | null;
  resolution: AiResolution;
  /** The recorded override, whether or not it still resolves. */
  overrideVendor: AgenticVendorId | null;
}

/** PAB-FR-FUAV: the two stages of a graduation run, which a protocol backend can serve. */
export type GraduationStage = "work" | "review";

/** AIC-FR-HOCA: the stages a project can give their own CLI: each kind of work. */
export type AgentStage = AgenticTurnKind;

/**
 * AIC-FR-HOCA: what a stage override or a stage resolution names — a vendor
 * id, or a protocol agent backend as `protocol:<backend id>`.
 */
export type StageAgentRef = AgenticVendorId | `protocol:${string}`;

/** AIC-FR-HOCA: the prefix of a protocol agent backend reference. */
export const PROTOCOL_REF_PREFIX = "protocol:";

/** True when `ref` names a protocol agent backend rather than a vendor. */
export function isProtocolRef(
  ref: string | null | undefined,
): ref is `protocol:${string}` {
  return typeof ref === "string" && ref.startsWith(PROTOCOL_REF_PREFIX);
}

/** AIC-FR-TYCZ: how one stage resolved. */
export interface StageIntegration {
  /** The vendor or backend that runs the stage, or null when nothing resolves. */
  vendor: StageAgentRef | null;
  /** `overridden`, `inherited` (follows the project), or `override_unavailable`. */
  resolution: AiResolution;
  /** The stored override, whether or not it still resolves. */
  overrideVendor: StageAgentRef | null;
}

/**
 * AIC-FR-TYCZ: one protocol agent backend as a stage choice, with the
 * suitability of PAB-FR-FUAV for each stage.
 */
export interface StageBackendChoice {
  ref: `protocol:${string}`;
  name: string;
  protocol: ProtocolKind;
  transport: ProtocolTransport;
  work: Suitability;
  review: Suitability;
}

/** AIC-FR-TYCZ: the answer of "get project agentic stage integrations". */
export interface ProjectAgenticStageIntegrations {
  work: StageIntegration;
  review: StageIntegration;
  /** Absent from an older backend's answer, as are the two after it. */
  semanticRebase?: StageIntegration;
  prMaintenance?: StageIntegration;
  driftCheck?: StageIntegration;
  /** The verified vendors, in catalog order. */
  choosable: AgenticVendorId[];
  /** Every protocol agent backend. Absent from an older backend's answer. */
  backends?: StageBackendChoice[];
}

// --- Protocol agent backends (PAB-protocol-agent-backends.md / PAS-protocol-agent-settings.md)

/** PAB-FR-KQWT: the two protocols. */
export type ProtocolKind = "a2a" | "acp";

/** PAB-FR-MZRA: the transports of each protocol. */
export type ProtocolTransport =
  | "a2a_jsonrpc"
  | "acp_stdio"
  | "acp_websocket"
  | "acp_http";

/** PAB-FR-ZOVN: a backend's state. */
export type ProtocolBackendState =
  | "unverified"
  | "verified"
  | "key_unavailable"
  | "auth_unsupported";

/** PAB-FR-FUAV: why a backend does not serve a stage. */
export type SuitabilityCause =
  | "not_verified"
  | "stage_not_bound"
  | "skill_missing"
  | "streaming_unsupported";

/** PAB-FR-FUAV: whether a backend serves one stage, and the first cause if not. */
export interface Suitability {
  serves: boolean;
  cause: SuitabilityCause | null;
}

/** PAB-FR-ZBRD / PAB-FR-GKMY: one stage binding. */
export interface StageBinding {
  skillId: string | null;
}

/** PAB-FR-HBOP. */
export type CodeExchange = "served_workspace" | "git_branch";

/** PAB-FR-OWCZ. */
export type PermissionPolicy = "allow_in_scope" | "ask_author";

/** PAB-FR-YIRK: one skill of a stored Agent Card. */
export interface A2aSkillSummary {
  id: string;
  name: string;
  description: string;
  tags: string[];
  inputModes: string[];
  outputModes: string[];
}

/** PAB-FR-YIRK: the card summary that a successful A2A verification stores. */
export interface A2aCardSummary {
  name: string;
  description: string;
  version: string;
  interface: { url: string; protocolVersion: string; tenant: string | null };
  streaming: boolean;
  defaultInputModes: string[];
  defaultOutputModes: string[];
  securitySchemeTypes: string[];
  skills: A2aSkillSummary[];
}

/** PAB-FR-SDWL: the agent summary that a successful ACP verification stores. */
export interface AcpAgentSummary {
  name: string;
  title: string | null;
  version: string | null;
  protocolVersion: number;
  loadSession: boolean;
  resumeSession: boolean;
  closeSession: boolean;
  authMethods: { id: string; name: string }[];
}

/** One stage of a protocol backend. */
export type ProtocolStages = {
  work: StageBinding | null;
  review: StageBinding | null;
};

/**
 * PAB contract surface: the one record of a protocol agent backend that
 * crosses the IPC boundary. No field holds the bearer secret (PAB-FR-MYFC).
 */
export interface ProtocolBackend {
  id: string;
  name: string;
  protocol: ProtocolKind;
  transport: ProtocolTransport;
  url: string | null;
  image: string | null;
  command: string[];
  envVars: string[];
  /** `none`, `bearer`, or a kind this build does not know (PAB-FR-QXIR). */
  auth: { kind: string };
  keyState: KeyState;
  maskedHint: string | null;
  codeExchange: CodeExchange;
  workspaceImage: string | null;
  permissionPolicy: PermissionPolicy;
  stages: ProtocolStages;
  suitability: { work: Suitability; review: Suitability };
  state: ProtocolBackendState;
  warnings: "auth_scheme_mismatch"[];
  verifiedAt: string | null;
  card: A2aCardSummary | null;
  agent: AcpAgentSummary | null;
}

/** PAB contract surface: the config that "verify protocol backend" checks. */
export interface ProtocolBackendConfig {
  protocol: ProtocolKind;
  transport: ProtocolTransport;
  url?: string;
  image?: string;
  command?: string[];
  envVars?: string[];
  /** A bearer auth without `secret` keeps the stored secret (PAB-FR-TLAY). */
  auth: { kind: "none" } | { kind: "bearer"; secret?: string };
}

/** PAB contract surface: what "update protocol backend settings" changes. */
export interface ProtocolBackendSettings {
  name?: string;
  stages?: ProtocolStages;
  permissionPolicy?: PermissionPolicy;
  codeExchange?: CodeExchange;
  /** `""` clears it. */
  workspaceImage?: string;
}
