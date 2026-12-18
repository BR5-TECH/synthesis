/**
 * The Connection group of the backend dialog as plain data
 * (`PAS-protocol-agent-settings.md` PAS-FR-ZRLP through PAS-FR-RTYG), and the
 * stage suggestions of PAS-FR-SLNQ. Pure, so each rule is testable directly.
 */
import type {
  A2aCardSummary,
  A2aSkillSummary,
  GraduationStage,
  ProtocolBackend,
  ProtocolBackendConfig,
  ProtocolKind,
  ProtocolTransport,
} from "../types";

/** The ACP transports, in the order of the transport control (PAS-FR-VUPT). */
export const ACP_TRANSPORTS: { value: ProtocolTransport; label: string }[] = [
  { value: "acp_websocket", label: "WebSocket" },
  { value: "acp_http", label: "Streamable HTTP" },
  { value: "acp_stdio", label: "Container (stdio)" },
];

/** What the Connection group holds while the author edits it. */
export interface ConnectionForm {
  name: string;
  protocol: ProtocolKind;
  /** The ACP transport. An A2A backend ignores it. */
  acpTransport: ProtocolTransport;
  /** The Agent URL of A2A, or the Endpoint of a remote ACP transport. */
  url: string;
  image: string;
  /** One argument on each line. */
  command: string;
  /** One `NAME=value` entry on each line. */
  envVars: string;
  /** `none`, `bearer`, or the stored kind this build does not know. */
  authKind: string;
  /** The typed secret. Never filled with the stored one (PAS-FR-HSLB). */
  secret: string;
}

/** An empty form, for **Add backend**. */
export function emptyConnection(): ConnectionForm {
  return {
    name: "",
    protocol: "a2a",
    acpTransport: "acp_websocket",
    url: "",
    image: "",
    command: "",
    envVars: "",
    authKind: "none",
    secret: "",
  };
}

/** The form of a stored backend. The secret field stays empty. */
export function connectionFromBackend(b: ProtocolBackend): ConnectionForm {
  return {
    name: b.name,
    protocol: b.protocol,
    acpTransport: b.protocol === "acp" ? b.transport : "acp_websocket",
    url: b.url ?? "",
    image: b.image ?? "",
    command: b.command.join("\n"),
    envVars: b.envVars.join("\n"),
    authKind: b.auth.kind,
    secret: "",
  };
}

/** The transport that the form names. */
export function formTransport(form: ConnectionForm): ProtocolTransport {
  return form.protocol === "a2a" ? "a2a_jsonrpc" : form.acpTransport;
}

/** Whether the form names the container transport. */
export function isContainer(form: ConnectionForm): boolean {
  return form.protocol === "acp" && form.acpTransport === "acp_stdio";
}

/** PAS-FR-HSLB: whether the auth kind is one this build knows. */
export function isKnownAuth(kind: string): kind is "none" | "bearer" {
  return kind === "none" || kind === "bearer";
}

function lines(text: string): string[] {
  return text
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line !== "");
}

/**
 * PAS-FR-DAPW: the config that "verify protocol backend" receives. A bearer
 * auth with an empty field keeps the stored secret. The container transport
 * sends no auth (PAS-FR-HSLB).
 */
export function configFromForm(form: ConnectionForm): ProtocolBackendConfig {
  const transport = formTransport(form);
  const auth: ProtocolBackendConfig["auth"] =
    form.authKind === "bearer" && !isContainer(form)
      ? form.secret === ""
        ? { kind: "bearer" }
        : { kind: "bearer", secret: form.secret }
      : { kind: "none" };
  if (transport === "acp_stdio") {
    return {
      protocol: form.protocol,
      transport,
      image: form.image.trim(),
      command: lines(form.command),
      envVars: lines(form.envVars),
      auth,
    };
  }
  return { protocol: form.protocol, transport, url: form.url.trim(), auth };
}

/**
 * PAS-FR-RTYG: whether the Connection group differs from the stored config.
 * A new backend is always edited, and a typed secret is an edit.
 */
export function connectionEdited(form: ConnectionForm, stored: ProtocolBackend | null): boolean {
  if (stored === null) return true;
  const base = connectionFromBackend(stored);
  if (form.secret !== "") return true;
  if (form.protocol !== base.protocol) return true;
  if (formTransport(form) !== stored.transport) return true;
  if (form.authKind !== base.authKind) return true;
  if (isContainer(form)) {
    return (
      form.image.trim() !== base.image ||
      lines(form.command).join("\n") !== base.command ||
      lines(form.envVars).join("\n") !== base.envVars
    );
  }
  return form.url.trim() !== base.url;
}

/** PAS-FR-SLNQ: the tags that name each stage. */
export const STAGE_TAGS: Record<GraduationStage, readonly string[]> = {
  work: ["work", "implement", "coding", "code"],
  review: ["review", "code-review"],
};

/**
 * PAS-FR-SLNQ: the first card skill with a tag that names the stage, or
 * `null`. Tags compare without case.
 */
export function suggestedSkill(
  card: A2aCardSummary | null,
  stage: GraduationStage,
): A2aSkillSummary | null {
  if (!card) return null;
  const wanted = STAGE_TAGS[stage];
  return (
    card.skills.find((skill) =>
      skill.tags.some((tag) => wanted.includes(tag.toLowerCase())),
    ) ?? null
  );
}

function pad(n: number): string {
  return n < 10 ? `0${n}` : String(n);
}

/** PAS-FR-DAPW: the verification time as `2026-12-18 14:02`, local time. */
export function formatVerifiedAt(iso: string | null): string | null {
  if (!iso) return null;
  const at = new Date(iso);
  if (Number.isNaN(at.getTime())) return null;
  return `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())} ${pad(at.getHours())}:${pad(at.getMinutes())}`;
}

/** The log-safe code of a failure: the part before the first colon. */
export function errorCodeOf(e: unknown): string {
  const raw = typeof e === "string" ? e : e instanceof Error ? e.message : "";
  const colon = raw.indexOf(":");
  return (colon === -1 ? raw : raw.slice(0, colon)) || "unknown";
}
