// RMA-remote-agents.md, in memory: the addresses of the Remote agents section.
// `?remotenone` starts with no address.

const agent = (name: string, over: Record<string, unknown> = {}) => ({
  key: name,
  name,
  description: "",
  cardName: name,
  skillId: null,
  inputModes: ["text/plain"],
  origin: "https://gateway.example.com",
  binding: "HTTP+JSON",
  streaming: true,
  enabled: true,
  approval: "ask",
  reason: null,
  ...over,
});

const block = (id: string, url: string, over: Record<string, unknown> = {}) => ({
  id,
  url,
  trust: "trusted",
  origin: new URL(url).origin,
  hasToken: false,
  error: null as string | null,
  readAt: new Date().toISOString(),
  reading: false,
  agents: [] as any[],
  conversations: [] as any[],
  ...over,
});

// RAC-remote-agent-conversations.md: the conversation settings of each card.
const conversation = (cardName: string, over: Record<string, unknown> = {}) => ({
  cardKey: cardName,
  cardName,
  enabled: false,
  nickname: "",
  title: "",
  level: "talk",
  effectiveLevel: "talk",
  aguiVersion: "1.1",
  origin: "https://gateway.example.com",
  reason: null,
  ...over,
});

let addresses = new URLSearchParams(window.location.search).has("remotenone")
  ? []
  : [
      block("a1", "https://gateway.example.com/catalog", {
        hasToken: true,
        agents: [
          agent("Release notes writer", {
            description:
              "Writes release notes from a list of changes. It reads the commit subjects and the linked issues, and it groups them by the part of the product.",
            inputModes: ["text/plain", "text/markdown"],
          }),
          agent("License checker", {
            description: "Checks the licenses of the dependencies.",
            enabled: false,
            approval: "auto",
          }),
          agent("Voice studio", { reason: "auth_unsupported" }),
          agent("Invoice reader", {
            description: "Reads invoices.",
            origin: "https://files.partner.example.org",
            reason: "untrusted_host",
          }),
          agent("Archive search", { reason: "no_a2a_card", inputModes: [] }),
        ],
        conversations: [
          conversation("Release notes writer", {
            enabled: true,
            nickname: "notes",
            title: "Release notes",
            level: "propose",
          }),
          conversation("License checker"),
          conversation("Voice studio", { reason: "no_agui", aguiVersion: null }),
          conversation("Invoice reader", {
            reason: "untrusted_host",
            origin: "https://files.a-very-long-partner-host-name-for-overflow.partner.example.org:8443",
          }),
          conversation(
            "Internationalisation-and-localisation-quality-reviewer-with-a-very-long-unbroken-card-name",
          ),
          conversation("Retired translator", {
            enabled: true,
            nickname: "translator-with-an-exceptionally-long-nickname-for-layout",
            title: "Translator of the documentation into every language that the product supports",
            reason: "not_listed",
          }),
        ],
      }),
      block(
        "a2",
        "https://agents.internal.example.com/.well-known/agent-card.json",
        {
          trust: "untrusted",
          agents: [agent("Old reporter", { description: "Makes reports.", approval: "auto" })],
        },
      ),
      block("a4", "http://192.168.1.20:8080/catalog", { error: "rejected" }),
      block("a5", "http://build-agents.office.example.com:9000", {
        trust: "untrusted",
      }),
      block("a3", "https://down.example.com", {
        error: "unreachable",
        // RAS-FR-JPGK: the cards of the earlier read of a failed address.
        conversations: [
          conversation("Changelog summariser"),
          conversation("Nightly-build-and-release-readiness-reporter-with-a-long-unbroken-name", {
            enabled: true,
            nickname: "nightly",
            title: "Nightly reporter",
          }),
          conversation("Ticket triage", { reason: "needs_token" }),
        ],
      }),
    ];

/** RMA-FR-HZWM */
const validUrl = (text: string) => {
  if (!URL.canParse(text)) return false;
  const url = new URL(text);
  return /^https?:$/.test(url.protocol) && !url.username && !url.search && !url.hash;
};

const answer = () => ({ value: Promise.resolve(structuredClone(addresses)) });
const change = (id: string, over: (a: any) => any) => {
  addresses = addresses.map((a) => (a.id === id ? { ...a, ...over(a) } : a));
  return answer();
};

export function remoteAgentsCommand(
  cmd: string,
  a: Record<string, any>,
): { value: Promise<unknown> } | null {
  switch (cmd) {
    case "list_remote_agent_addresses":
    case "refresh_remote_agents":
      return answer();
    case "add_remote_agent_address":
      if (!validUrl(a.url)) return { value: Promise.reject("invalid_url") };
      if (/\s/.test(a.token ?? "")) return { value: Promise.reject("token_malformed") };
      if (addresses.some((x) => x.url === a.url)) return { value: Promise.reject("duplicate_url") };
      // RMA-FR-MFEK: an address that the author types is trusted. With no token
      // it is refused, as a protected agent does.
      addresses = [
        ...addresses,
        block(`a${Date.now()}`, a.url, {
          hasToken: !!a.token,
          error: a.token ? null : "rejected",
          readAt: a.token ? new Date().toISOString() : null,
          agents: a.token ? [agent("Reporter", { origin: new URL(a.url).origin })] : [],
          conversations: a.token ? [conversation("Reporter", { origin: new URL(a.url).origin })] : [],
        }),
      ];
      return answer();
    case "update_remote_agent_address":
      if (!validUrl(a.url)) return { value: Promise.reject("invalid_url") };
      return change(a.addressId, () => ({
        url: a.url,
        origin: new URL(a.url).origin,
        trust: "trusted",
        hasToken: false,
      }));
    case "remove_remote_agent_address":
      addresses = addresses.filter((x) => x.id !== a.addressId);
      return answer();
    case "trust_remote_agent_address":
      return change(a.addressId, () => ({ trust: "trusted" }));
    case "set_remote_agent_token":
      return change(a.addressId, () => ({ hasToken: true }));
    case "clear_remote_agent_token":
      return change(a.addressId, () => ({ hasToken: false }));
    case "set_remote_agent_setting":
      return change(a.addressId, (x) => ({
        agents: x.agents.map((g: any) =>
          g.key === a.key ? { ...g, enabled: a.enabled, approval: a.approval } : g,
        ),
      }));
    case "set_remote_conversation": {
      const { enabled, nickname, title, level } = a;
      if (enabled && /[\s@]/.test(nickname)) return { value: Promise.reject("nickname_invalid") };
      if (enabled && ["arch", "sec", "scribe", "gerald"].includes(nickname.toLowerCase()))
        return { value: Promise.reject("nickname_taken") };
      return changeConversation(a.addressId, a.cardKey, {
        enabled,
        nickname,
        title,
        level,
        effectiveLevel: level,
      });
    }
    case "accept_remote_conversation_level":
      return changeConversation(a.addressId, a.cardKey, { effectiveLevel: a.level });
    default:
      return null;
  }
}

function changeConversation(id: string, cardKey: string, over: Record<string, unknown>) {
  const answered = change(id, (x) => ({
    conversations: x.conversations.map((c: any) =>
      c.cardKey === cardKey ? { ...c, ...over } : c,
    ),
  }));
  (globalThis as any).__fireBusEvent?.("remote-agents-changed", {});
  (globalThis as any).__fireBusEvent?.("agents-changed", {});
  return answered;
}

/** RAC-FR-JQZC: the entries that `list_project_agents` adds. */
export const remoteProjectAgents = () =>
  addresses.flatMap((x) =>
    x.conversations
      .filter((c: any) => c.enabled)
      .map((c: any) => ({
        agent: {
          id: `remote:${x.id}:${c.cardKey}`,
          nickname: c.nickname,
          title: c.title,
          modelId: "",
          instructions: "",
          reasoning: null,
          createdAt: "2026-12-01T10:00:00Z",
          updatedAt: "2026-12-01T10:00:00Z",
          remote: { level: c.effectiveLevel, reason: c.reason },
        },
        scope: "remote",
        availability: c.reason ? "remote_unavailable" : "ready",
      })),
  );
