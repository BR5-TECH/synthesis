# Protocol agent backends

**Spec code:** `PAB`
**HLD:** GR-6

## Intent
A protocol agent backend is an execution agent that Synthesis reaches through an open agent protocol, not through a coding-agent CLI that it launches itself. Two protocols are supported: **A2A**, the Agent2Agent protocol, for a remote agent that publishes an Agent Card, and **ACP**, the Agent Client Protocol, for an agent that Synthesis holds a session with over stdio in a container, over a WebSocket, or over streamable HTTP. This module is the registry of these backends. It stores each backend the author adds, verifies that it answers as the protocol says, keeps its credential in the application secret vault, and says which graduation stage each backend can serve. The author binds a backend to the Work or the Review stage of a project (per `AIC-agentic-integrations.md` AIC-FR-STRK), so an implementation run can hand its turns to a remote agent with matching capabilities. The authentication model is a tagged union: it holds **none** and a **static bearer secret**, and a later method is one more variant that changes no stored record. Out of scope: running a turn, which `../tools/EAA-execute-a2a-agent.md` and `../tools/EAP-execute-acp-agent.md` do; moving code between the working copy and a remote agent, which `GBX-git-branch-exchange.md` does; the model and the reasoning effort of a backend, which the remote agent chooses itself; and the coding-agent CLIs, which `AIC-agentic-integrations.md` holds.

## Functional requirements
1. **PAB-FR-KQWT** The registry holds zero or more backends. Each backend has an opaque `id` generated at creation, a `name`, a `protocol` (`a2a` or `acp`), and a `transport`. The id never changes. A name is trimmed, is not empty, and is unique in the registry without regard to case.
2. **PAB-FR-MZRA** The transports are `a2a_jsonrpc` for the `a2a` protocol, and `acp_stdio`, `acp_websocket`, and `acp_http` for the `acp` protocol. A config that pairs a protocol with a transport of the other protocol returns `wrong_config_kind`.
3. **PAB-FR-DHXN** An `a2a_jsonrpc`, `acp_websocket`, or `acp_http` backend holds a `url`. The URL is absolute and holds no user info, no query, and no fragment. An `acp_websocket` URL uses `wss` or `ws`, and each other URL uses `https` or `http`, for each host. An empty URL returns `url_empty`, and any other bad URL returns `url_invalid`.
4. **PAB-FR-VCUB** An `acp_stdio` backend holds an `image` and a `command`. The command is a non-empty list of arguments that the executor runs in a container of that image. An empty image returns `image_empty`, and an empty command returns `command_empty`.
5. **PAB-FR-SJLE** A backend holds `auth`, a tagged union keyed by `kind`. This build knows two kinds: `{ kind: "none" }` and `{ kind: "bearer" }`. A config that names any other kind returns `auth_unsupported`.
6. **PAB-FR-NYOG** A `bearer` backend keeps its secret in the application secret vault at `["agentic", "protocols", <id>, "bearer"]` (per `ASV-application-secret-vault.md` ASV-FR-03). The executor sends it as the header `Authorization: Bearer <secret>` on every HTTP request and on the WebSocket handshake of that backend.
7. **PAB-FR-WFPG** An `acp_stdio` backend takes `none` alone, because its agent runs in a container that this application starts. A `bearer` auth on an `acp_stdio` backend returns `auth_unsupported`.
8. **PAB-FR-TLAY** A supplied bearer secret is trimmed. A secret that is then empty, longer than 16384 bytes, or holds whitespace or a control character returns `token_malformed`. A `bearer` config without a secret keeps the stored secret, and returns `token_missing` where none is stored. This check runs before any request and before any vault write.
9. **PAB-FR-QXIR** A stored `auth.kind` that this build does not know is kept unchanged on every write. The record reads with the state `auth_unsupported`, it does not resolve for a turn, and it cannot be verified until the author selects a known kind.
   - *Why:* A newer build can add a method, and an older build that opens the same store must not destroy the record.
10. **PAB-FR-ECTM** A backend holds `env_vars`, a list of `NAME=value` entries that the executor passes to the container of an `acp_stdio` backend. They follow the rules of `AIC-agentic-integrations.md` AIC-FR-XTEZ and AIC-FR-SXVA. A remote backend holds an empty list, and a non-empty list on it returns `wrong_config_kind`.
11. **PAB-FR-HBOP** A backend holds a `code_exchange`: `served_workspace` or `git_branch`. An `a2a` backend holds `git_branch` alone, and `served_workspace` or a `workspace_image` on it returns `wrong_config_kind`. An `acp` backend holds either.
12. **PAB-FR-JVKC** An `acp` backend in `served_workspace` mode holds an optional `workspace_image` for a remote transport. The executor runs the agent's terminal commands in a container of that image (per `../tools/EAP-execute-acp-agent.md` EAP-FR-RBXQ). An `acp_stdio` backend uses its own `image` for this, and a `workspace_image` on it returns `wrong_config_kind`.
13. **PAB-FR-OWCZ** A backend holds a `permission_policy`: `allow_in_scope` or `ask_author`. A new backend holds `ask_author`. The policy decides how an ACP permission request is answered (per `../tools/EAP-execute-acp-agent.md` EAP-FR-WNTS). An `a2a` backend holds the policy too, and no A2A turn reads it.
14. **PAB-FR-ZBRD** A backend holds `stages`, with one entry for `work` and one for `review`. Each entry is null or a `StageBinding`. A null entry means that the backend does not serve that stage. A new backend holds null for both. The `review` entry also serves the stage `drift_check` (per `AIC-agentic-integrations.md` AIC-FR-PQKU).
15. **PAB-FR-GKMY** An `a2a` stage binding names a `skill_id`. The skill must be a skill of the Agent Card that the last verification stored. A binding that names another skill returns `unknown_skill` and stores nothing. An `acp` stage binding holds a null `skill_id`.
16. **PAB-FR-FUAV** A backend **serves** a stage when its state is `verified` and its entry for that stage is not null. The entry for `drift_check` is that of `review`. An `a2a` backend also needs the bound skill on the stored card, and a card that declares `streaming`. Every other backend does not serve the stage, and `suitability` names the first cause: `not_verified`, `stage_not_bound`, `skill_missing`, or `streaming_unsupported`.
17. **PAB-FR-AXLN** `verify_protocol_backend(id, config)` verifies the config and commits it in one step. A null `id` creates a backend. A known `id` replaces that backend's config and keeps its id, name, stages, and policy. A failed verification of any cause stores nothing, and leaves the registry and the vault exactly as they were.
17. **PAB-FR-OQZB** A verification of an existing backend whose config names the other protocol returns `wrong_config_kind`. A backend keeps the protocol of its first verification.
18. **PAB-FR-PEXH** Verifying an `a2a_jsonrpc` backend reads the Agent Card at `<url>/.well-known/agent-card.json` under a bounded timeout. The card must parse and must list in `supportedInterfaces` an interface with `protocolBinding` `JSONRPC` and a protocol version that `../tools/EAA-execute-a2a-agent.md` EAA-FR-CKRV supports. Otherwise the verification returns `not_an_a2a_agent` or `protocol_version_unsupported`.
19. **PAB-FR-YIRK** A successful A2A verification stores a card summary: the agent's name, description, version, `streaming`, the default input and output modes, the security scheme types, every skill with its id, name, description, tags, and input and output modes, and the first supported JSON-RPC interface with its URL, protocol version, and tenant. The summary holds no credential.
20. **PAB-FR-UBFS** A stored stage binding whose skill a re-verified card no longer holds is kept. The backend then does not serve that stage (PAB-FR-FUAV), and the record reports `skill_missing` for it.
21. **PAB-FR-CNTI** Verifying an `acp_websocket` or `acp_http` backend opens a connection on that transport (per `../tools/EAP-execute-acp-agent.md` EAP-FR-LMOC, EAP-FR-ZHNE), sends `initialize` with `protocolVersion` 1, reads the response, and closes the connection. It opens no session. An agent that answers with a version this build does not support returns `protocol_version_unsupported`.
22. **PAB-FR-BIGE** Verifying an `acp_stdio` backend starts one container of the backend's image through Docker, because a verification has no sandbox scope (per `../tools/EAC-execute-agent-cli.md` EAC-FR-QYBJ), runs the command, sends `initialize`, reads the response, and removes the container. An image that the runtime cannot start returns `image_unavailable`, with the runtime's message on one line, cut to 300 characters.
23. **PAB-FR-SDWL** A successful ACP verification stores an agent summary: `agentInfo` (name, title, version), the protocol version, `loadSession`, the session capabilities `resume` and `close`, and each auth method's id and name. The auth methods are shown to the author and never called (per `../tools/EAP-execute-acp-agent.md` EAP-FR-AUNE).
24. **PAB-FR-RLOE** Verification distinguishes each failure with its own typed error: `unreachable`, `tls_untrusted` with host and cause (per `AAP-ai-api-integrations.md` AAP-FR-HZTB), `rejected` for an HTTP 401 or 403, `timed_out`, `protocol_error` for an answer that does not parse as the protocol, `keychain_unavailable`, and the codes of PAB-FR-DHXN through PAB-FR-SDWL.
24. **PAB-FR-XUEH** The interface URL of a card follows the rules of PAB-FR-DHXN. An interface URL that uses `http` on a host that is not a loopback host is accepted only where the `url` of the backend is also such a URL. A card whose JSON-RPC interface breaks these rules returns `not_an_a2a_agent`, so a backend that the author gave as `https` never sends its secret over plain HTTP.
25. **PAB-FR-WMQE** An A2A card whose security requirements name no scheme that the backend's auth kind satisfies still verifies. The record carries the warning `auth_scheme_mismatch`, and the backend serves its stages as before. A bearer auth satisfies an `http` scheme of scheme `bearer`, and `none` satisfies a card with no security requirement.
26. **PAB-FR-INUJ** A bearer secret reaches the vault only after the verification succeeds, in one whole-object write that replaces the stored secret (per `ASV-application-secret-vault.md` ASV-FR-10). A verification that commits `none` removes the stored bearer secret in the same write.
27. **PAB-FR-KXGH** `update_protocol_backend_settings(id, settings)` changes the name, the stages, the permission policy, the code exchange, and the `workspace_image` of a backend at once, without a verification. Each value follows the rules of this spec, and a refused value stores nothing. A change of code exchange keeps the stored `workspace_image`.
28. **PAB-FR-LPSA** `remove_protocol_backend(id)` deletes the backend and its vault path in one operation, and is idempotent. A stage override that names the removed backend stays stored and resolves `override_unavailable` (per `AIC-agentic-integrations.md` AIC-FR-TYCZ).
29. **PAB-FR-ZOVN** A backend's `state` is `unverified` before its first successful verification, `auth_unsupported` per PAB-FR-QXIR, `key_unavailable` when a `bearer` backend's vault path holds no secret or the vault cannot answer, and `verified` otherwise. A degraded backend keeps its config, stages, and policy.
30. **PAB-FR-HRAT** `list_protocol_backends` returns every backend, ordered by name, without a network request and without starting a container. It asks the vault once for the presence of every bearer secret.
31. **PAB-FR-MYFC** No command, record, event, log record, or error returns a bearer secret or any part of it beyond `masked_hint`, which holds the last four characters of a secret of eight or more characters and is null otherwise.
32. **PAB-FR-OGPT** `resolve_protocol_backend_launch(id)` returns the material one turn needs: the record and, for a `bearer` backend, the secret in a type that has no `Serialize`, no `Deserialize`, and no `Debug` or `Display` that renders it. It is no Tauri command, and only the two executors call it.
33. **PAB-FR-EVWB** Each command emits one `ai` domain log record for its outcome: `INFO` on success, `WARN` on a refusal. The record names the backend id, the protocol, the transport, and the outcome code. It names no URL, image, command, env value, card text, or secret.
34. **PAB-FR-TNCH** The registry lives in the user-global store (per `GSS-global-settings-storage.md` GSS-FR-QBNL), next to the agentic integration registry. It is never written into a project's `.synthesis/`.

## Contract surface
The module owns the protocol backend registry in the user-global store, the `agentic.protocols` namespace of the application secret vault, and the commands below. Names match `../ui/PAS-protocol-agent-settings.md` byte-for-byte.

### Records

```
ProtocolBackend {
  id:                string,
  name:              string,
  protocol:          "a2a" | "acp",
  transport:         "a2a_jsonrpc" | "acp_stdio" | "acp_websocket" | "acp_http",
  url:               string | null,                  // remote transports
  image:             string | null,                  // acp_stdio
  command:           string[],                       // acp_stdio; [] otherwise
  env_vars:          string[],                       // acp_stdio; "NAME=value"
  auth:              { kind: "none" } | { kind: "bearer" } | { kind: string },
  key_state:         "set" | "unset" | "unavailable",  // bearer only; "unset" otherwise
  masked_hint:       string | null,
  code_exchange:     "served_workspace" | "git_branch",
  workspace_image:   string | null,
  permission_policy: "allow_in_scope" | "ask_author",
  stages:            { work: StageBinding | null, review: StageBinding | null },
  suitability:       { work: Suitability, review: Suitability },
  state:             "unverified" | "verified" | "key_unavailable" | "auth_unsupported",
  warnings:          ("auth_scheme_mismatch")[],
  verified_at:       timestamp | null,
  card:              A2aCardSummary | null,          // a2a, after verification
  agent:             AcpAgentSummary | null,         // acp, after verification
}

StageBinding { skill_id: string | null }
Suitability  { serves: bool,
               cause: null | "not_verified" | "stage_not_bound"
                    | "skill_missing" | "streaming_unsupported" }

A2aCardSummary {
  name, description, version: string,
  interface: { url: string, protocol_version: string, tenant: string | null },
  streaming: bool,
  default_input_modes: string[], default_output_modes: string[],
  security_scheme_types: string[],
  skills: { id, name, description: string, tags: string[],
            input_modes: string[], output_modes: string[] }[],
}

AcpAgentSummary {
  name: string, title: string | null, version: string | null,
  protocol_version: number,
  load_session: bool, resume_session: bool, close_session: bool,
  auth_methods: { id: string, name: string }[],
}

ProtocolBackendConfig {
  protocol, transport, url?, image?, command?, env_vars?,
  auth: { kind: "none" } | { kind: "bearer", secret?: string },
}

ProtocolBackendSettings {
  name?, stages?, permission_policy?, code_exchange?,
  workspace_image?,                                  // "" clears it
}
```

### Tauri commands
- `"list protocol backends"` → `list_protocol_backends` → `ProtocolBackend[]`.
- `"verify protocol backend"` → `verify_protocol_backend(id, name, config)` → `ProtocolBackend`, or a typed error of PAB-FR-RLOE. `name` is required when `id` is null and ignored otherwise.
- `"update protocol backend settings"` → `update_protocol_backend_settings(id, settings)` → `ProtocolBackend`, or `not_found`, `name_empty`, `name_taken`, `unknown_skill`, `wrong_config_kind`.
- `"remove protocol backend"` → `remove_protocol_backend(id)` → `ProtocolBackend[]`.

### Internal
- `resolve_protocol_backend_launch(id)` → `ProtocolLaunch` or `not_found | not_verified | token_missing | keychain_unavailable | auth_unsupported`. Called by `../tools/EAA-execute-a2a-agent.md` and `../tools/EAP-execute-acp-agent.md` alone.

## Non-functional requirements
- Verification is bounded: 15 seconds for a remote transport and 120 seconds for an `acp_stdio` container, including an image pull.
- A bearer secret exists in this module's memory only for the operation that carries it.
- The user-global store holds no secret, so `synthesis.toml` stays safe to attach to a bug report.
