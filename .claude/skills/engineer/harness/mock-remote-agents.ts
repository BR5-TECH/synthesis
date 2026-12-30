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
      }),
      block(
        "a2",
        "https://agents.internal.example.com/.well-known/agent-card.json",
        {
          trust: "untrusted",
          agents: [agent("Old reporter", { description: "Makes reports.", approval: "auto" })],
        },
      ),
      block("a3", "https://down.example.com", { error: "unreachable" }),
    ];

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
      if (!/^https:\/\//.test(a.url)) return { value: Promise.reject("invalid_url") };
      if (addresses.some((x) => x.url === a.url)) return { value: Promise.reject("duplicate_url") };
      addresses = [...addresses, block(`a${Date.now()}`, a.url, { trust: "untrusted" })];
      return answer();
    case "update_remote_agent_address":
      if (!/^https:\/\//.test(a.url)) return { value: Promise.reject("invalid_url") };
      return change(a.addressId, () => ({ url: a.url, trust: "untrusted" }));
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
    default:
      return null;
  }
}
