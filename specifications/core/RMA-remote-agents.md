# Remote agents

**Spec code:** `RMA`
**HLD:** GR-6, KN-5

## Intent
A project can use **remote agents**: special functions that run outside Synthesis and are reached through the Agent2Agent protocol (A2A). The author gives the address of an agent or of a catalog, and the team shares that list. This module owns the addresses, the read of the cards and records behind them, the list of remote agents, their settings, and the trust and the token that each computer holds. `RDG-remote-delegation.md` owns the work that goes to these agents. The same list serves conversations over AG-UI: `RAC-remote-agent-conversations.md` owns the conversation settings of a card and what a remote agent does in a discussion. Out of scope: the A2A backends of implementation runs (`PAB-protocol-agent-backends.md`), which stay a separate list; the connections of outside tools to Synthesis (`EXA-external-agent-connections.md`); gRPC, push notifications, record signatures, the OASF skill taxonomy, and a connection to an AGNTCY Directory.

## Functional requirements

### Addresses
1. **RMA-FR-KQTD** The addresses of a project are the `remoteAgents` array of tables in `.synthesis/project.toml`, in the order the author added them. A table holds `id`, `url`, and the settings of its agents. A save keeps every other key of the file.
2. **RMA-FR-HZWM** An address `url` is an absolute URL that uses `https` or `http`, for each host. The URL holds no user information, no query, and no fragment. Any other value is `invalid_url`. A saved address whose `url` breaks this rule, for example one that a pull brought, is never trusted, so nothing is sent to it. Two addresses of one project never hold the same `url` (`duplicate_url`).
2. **RMA-FR-JKFE** An address or an origin that uses `http` on a host that is not a loopback host is **not encrypted**. It works as each other address. The settings section says that it is not encrypted before the author adds or trusts it (`../ui/RAS-remote-agents-settings.md` RAS-FR-NRRS).
    - *Why:* agents in a private network often have no certificate, and the author must know that the token is readable there.
3. **RMA-FR-VBNE** There are no personal addresses. An address of the project is the same for every collaborator.
4. **RMA-FR-PLXA** A change of the `url` of an address, by the author or by a pull, keeps the agent settings and removes the trust of that address. The token of the old `url` is never sent to the new one.

### Trust and token
5. **RMA-FR-GDYU** A trust decision is per computer and per address. It holds the `url` and the **trusted origins** of that address: scheme, host, and port. It stands in the user-global per-project slot and never in a file of the project.
6. **RMA-FR-SOJC** An address is **untrusted** when the computer holds no trust for its current `url`. The application sends no request and no token to it, or to any host that its cards name.
7. **RMA-FR-MFEK** An address that the author adds or edits on this computer is trusted by that action, for the origin of its `url`. An address that a pull brings or changes is not trusted until the author trusts it.
8. **RMA-FR-TWQB** A request, and a token, goes only to a trusted origin. An agent or a linked card on another origin is listed as `untrusted_host` with that origin, until the author trusts the origin too. `http` and `https` on one host are two origins, so a card or a link that goes from `https` to `http` needs its own trust.
9. **RMA-FR-NAIL** An address has at most one bearer token. It stands in the application secret vault at `["projects", <project key>, "remote_agents", <address id>, "bearer"]`. No command returns it.
9. **RMA-FR-SHZC** The author can give the token together with a new address. The application stores it before the first read of that address, so the first request holds it. A token that is malformed, or that the vault can not store, refuses the whole operation, and no address is added.
10. **RMA-FR-EYRV** A trust of a changed `url`, and a removal of an address, removes its token.

### Reading an address
11. **RMA-FR-CJUG** An address can give one A2A agent card, a JSON array of cards, one OASF record, or a JSON array of records. A list can mix cards and records.
12. **RMA-FR-XHPO** When the `url` itself gives no card, list, or record, also when it refuses the request with HTTP 401 or 403, the application reads `<url>/.well-known/agent-card.json`. After a refusal, the address holds `rejected` only when that read also gives no card.
13. **RMA-FR-DKIS** The application reads the trusted addresses when a project opens, and when the author asks. One read of a request has a time limit of 30 seconds. When the `url`, the trust, or the token of an address changes, or the author asks, while a read of that address runs, one more read starts when that read ends.
14. **RMA-FR-BRNW** A request carries the token of the address when one is set. A redirect to another origin is not followed.
15. **RMA-FR-ULMT** When an address does not answer, or answers with no usable document, it holds an error class and keeps its last known agents. The classes are `unreachable`, `rejected`, `tls_untrusted`, `timed_out`, `redirected` for a redirect to another origin, and `not_a_catalog`.
16. **RMA-FR-FZAQ** A successful read replaces the agents of the address. An agent that the address no longer lists gets no work. Its conversation settings stay (RAC-FR-KBBW).
17. **RMA-FR-IWCV** The last known agents of each address are kept in the repository machine store, so they survive a restart.

### Cards
18. **RMA-FR-QSLH** The application reads a card with fields that it does not know.
19. **RMA-FR-OGBY** The application uses the first interface of `supportedInterfaces` whose `protocolBinding` is `HTTP+JSON` or `JSONRPC` and whose `protocolVersion` has the major version 1. It keeps the `tenant` of that interface.
20. **RMA-FR-VDMT** Each skill of a card is one remote agent. A card with no skill is one remote agent.
21. **RMA-FR-ANXE** An agent that the application can not use stays in the list with its reason: `no_binding`, `protocol_version_unsupported`, `auth_unsupported`, `needs_token`, `untrusted_host`, `invalid_interface_url`, or `no_a2a_card`.
22. **RMA-FR-HPKU** A card whose security requirements `none` or a bearer token can not satisfy is `auth_unsupported`. A card that requires a bearer token, at an address with no token, is `needs_token`.

### OASF records
23. **RMA-FR-MCQF** A record is an object with a `schema_version` of major version 1 and a `modules` list. Its A2A card comes from a module whose `name` is `a2a` or ends with `/a2a`.
24. **RMA-FR-ZTHA** The card of an A2A module is, in this order: `artifact.data` (base64 JSON), `artifact.json`, the document at a URL of `artifact.urls`, or `data.card_data`.
25. **RMA-FR-RWEG** A linked card follows the rules of RMA-FR-HZWM, RMA-FR-SOJC, and RMA-FR-TWQB. A linked card whose bytes do not agree with `artifact.digest` (`sha256`, `sha384`, or `sha512`) is refused as `digest_mismatch`.
26. **RMA-FR-NJBS** A record with no usable A2A card stays in the list, under its record name, with the reason `no_a2a_card`, `digest_mismatch`, or `card_unreadable`.
27. **RMA-FR-KEVO** The other modules of a record, and its `skills` and `domains`, make no remote agent.

### Agent settings
28. **RMA-FR-SIPA** Each remote agent has a **key** that stays the same across reads: the card name and the skill id. Two cards of one address with one name are told apart by their interface URL.
29. **RMA-FR-YBDR** Each agent is on or off, and `ask` (ask first) or `auto` (send without asking). A new agent is on and `ask`. The settings stand in the table of its address, so the team shares them.
30. **RMA-FR-LCZM** An agent is **offered** when its address is trusted, the agent is on, and it has no reason of RMA-FR-ANXE.
31. **RMA-FR-EXUI** While an address is untrusted, `auto` has no effect.
32. **RMA-FR-POKN** Card names and descriptions are untrusted data. The application cuts a name to 120 characters and a description to 1000 characters, and removes control characters.

### Logs
33. **RMA-FR-AQHS** No log record holds a token, a URL path or query, a card body, or a header. A record holds address ids, origins, counts, and error classes.

## Contract surface

### Records

```
RemoteAgentAddress {
  id:        string,
  url:       string,
  trust:     "trusted" | "untrusted",
  origin:    string,              // the origin of `url`
  hasToken:  boolean,
  error:     "unreachable" | "rejected" | "tls_untrusted" | "timed_out" | "redirected" | "not_a_catalog" | null,
  readAt:    string | null,       // RFC 3339 UTC of the last successful read
  reading:   boolean,
  agents:    RemoteAgent[],
  conversations: RemoteConversation[]     // RAC-remote-agent-conversations.md
}

RemoteAgent {
  key:         string,
  name:        string,
  description: string,
  cardName:    string,
  skillId:     string | null,
  inputModes:  string[],
  origin:      string | null,     // the origin of the chosen interface
  binding:     "HTTP+JSON" | "JSONRPC" | null,
  streaming:   boolean,
  enabled:     boolean,
  approval:    "ask" | "auto",
  reason:      string | null      // RMA-FR-ANXE, RMA-FR-NJBS
}
```

### Tauri commands
- `"list remote agent addresses"` → `list_remote_agent_addresses()` → `RemoteAgentAddress[]`
- `"add remote agent address"` → `add_remote_agent_address(url, token)` → `RemoteAgentAddress[]`, or `invalid_url`, `duplicate_url`, `token_malformed`, `keychain_unavailable`. `token` is null for an address with no token
- `"update remote agent address"` → `update_remote_agent_address(address_id, url)` → `RemoteAgentAddress[]`, or `invalid_url`, `duplicate_url`, `address_not_found`
- `"remove remote agent address"` → `remove_remote_agent_address(address_id)` → `RemoteAgentAddress[]`
- `"refresh remote agents"` → `refresh_remote_agents()` → `RemoteAgentAddress[]`, after each trusted address was read
- `"trust remote agent address"` → `trust_remote_agent_address(address_id, url, origin)` → `RemoteAgentAddress[]`. `origin` is null to trust the origin of `url`. A `url` that differs from the stored one is `address_changed`
- `"set remote agent token"` → `set_remote_agent_token(address_id, token)` → `RemoteAgentAddress[]`, or `token_malformed`, `address_untrusted`, `keychain_unavailable`
- `"clear remote agent token"` → `clear_remote_agent_token(address_id)` → `RemoteAgentAddress[]`
- `"set remote agent setting"` → `set_remote_agent_setting(address_id, key, enabled, approval)` → `RemoteAgentAddress[]`, or `agent_not_found`

Each command answers `no_project_open` with no project.

### Events
- `"remote agents changed"` — no payload. The settings section reads the list again.

## Non-functional requirements
- A read of one address does not wait for the read of another.
- One document is at most 2 MiB, and one address gives at most 200 agents.
