# Execute ACP agent

**Spec code:** `EAP`
**HLD:** GR-6

## Intent
The executor that runs one turn on an agent through the Agent Client Protocol (ACP), protocol version 1. Synthesis is the ACP client. It reaches the agent over one of three transports: stdio of a container that this application starts, a WebSocket, or streamable HTTP. A graduation turn whose stage is bound to an `acp` backend (per `../core/PAB-protocol-agent-backends.md`) reaches it through the port of `../core/IMA-implementation-agents.md`, whose ACP adapter this executor is. The result has the same shape as a CLI turn's result. In `served_workspace` mode, Synthesis answers the agent's file requests against the execution directory and runs its terminal commands in a container. In `git_branch` mode, the agent is fully remote and moves code through a branch on the project remote (per `../core/GBX-git-branch-exchange.md`). Out of scope: the registry, which `../core/PAB-protocol-agent-backends.md` owns; ACP's `authenticate` methods, MCP servers given to the agent, elicitation, and the session features of ACP version 2.

## Functional requirements
1. **EAP-FR-KGSE** The `acp_stdio` transport starts one container of the backend's image through the machine's isolation runtime, with the execution directory mounted as for a CLI turn (per `EAC-execute-agent-cli.md`) and the backend's `env_vars`. It runs the backend's command and exchanges newline-delimited JSON-RPC messages on the command's stdin and stdout.
2. **EAP-FR-QJIB** The stderr of an `acp_stdio` agent becomes `diagnostic` activities. The container is removed when the turn ends, whatever the outcome.
3. **EAP-FR-LMOC** The `acp_websocket` transport opens a WebSocket to the backend URL, with the bearer header on the handshake for a `bearer` backend. Each text frame holds exactly one JSON-RPC message. A binary frame is ignored. The executor never sends a JSON array.
4. **EAP-FR-ZHNE** The `acp_http` transport follows the streamable HTTP draft of the ACP remote transport RFD, as of its 2026-10-30 revision, over HTTP/2 where the server negotiates it and over HTTP/1.1 otherwise. `initialize` is a POST whose response gives `Acp-Connection-Id`. Every later POST is answered 202, and its response arrives on an SSE stream opened with GET.
5. **EAP-FR-CYPO** On `acp_http`, the executor opens the connection stream after `initialize` and the session stream after `session/new`, sending `Acp-Connection-Id`, and `Acp-Session-Id` on session calls. It keeps every cookie the server sets for the connection's life. It ends the connection with DELETE.
6. **EAP-FR-UTRW** Every turn opens a new connection and sends `initialize` with `protocolVersion` 1 and `clientInfo` naming Synthesis and its version. An agent that answers with another version gives the pre-launch error `protocol_version_unsupported`, and the connection is closed.
7. **EAP-FR-DOAB** In `served_workspace` mode, `clientCapabilities` sets `fs.readTextFile` and `fs.writeTextFile` to true, and sets `terminal` to true when a terminal image is known (EAP-FR-RBXQ). In `git_branch` mode, all three are false. Every other client capability is omitted.
8. **EAP-FR-AUNE** The executor calls no `authenticate` method. A `session/new` that the agent refuses with `auth_required` gives a `non_zero_exit` result whose `vendor_failure` says that the agent asks for authentication that the backend does not supply.
9. **EAP-FR-MVLQ** `session/new` sends `cwd` set to the **workspace root** and an empty `mcpServers`. The workspace root is the container path of the execution directory for `acp_stdio`, and `/workspace` for a remote transport.
10. **EAP-FR-HCSR** A fresh turn sends one `session/prompt` with two `text` content blocks: the instruction with the response contract of `EAC-execute-agent-cli.md`, and the task document of `EAA-execute-a2a-agent.md` EAA-FR-LJAW serialized as JSON. The executor checks the limits of `EAC-execute-agent-cli.md` EAC-FR-08 before it connects.
11. **EAP-FR-PNWU** Each `session/update` becomes one activity (per `EAC-execute-agent-cli.md` EAC-FR-33): `agent_message_chunk` gives `message`, `agent_thought_chunk` gives `reasoning`, `tool_call` gives `tool_call`, `tool_call_update` gives `tool_result`, `plan` gives `plan`, `usage_update` gives `usage`, and every other kind gives `unrecognized`.
12. **EAP-FR-FKAI** The answer of a prompt is the text of every `agent_message_chunk` that the agent sent after that prompt began, joined in order. The envelope is read from it on the terms of `EAC-execute-agent-cli.md` EAC-FR-PWXD.
13. **EAP-FR-GIDX** The `stopReason` of the last prompt decides the outcome: `end_turn` gives a completed turn read on the terms of EAP-FR-FKAI, `cancelled` gives `cancelled` where the executor asked for it and `terminated` otherwise, `refusal` gives a `non_zero_exit` result, and `max_tokens` or `max_turn_requests` gives a retryable `failed` result with the reason as its code.
14. **EAP-FR-SPMT** In `served_workspace` mode, the executor answers `fs/read_text_file` and `fs/write_text_file` through `../core/FSA-filesystem-access.md`. A path that is not absolute, or that does not resolve inside the workspace root after symbolic links are followed, is refused with JSON-RPC error -32602 and a `diagnostic` activity.
15. **EAP-FR-TZJK** A path with a `.git` component in any letter case, before or after symbolic links are followed, is refused for both read and write. `fs/read_text_file` honours `line` and `limit`. `fs/write_text_file` creates a missing file and its missing parent folders. Each write gives one `file_change` activity with the path relative to the workspace root.
16. **EAP-FR-RBXQ** The **terminal image** is the backend's `image` for `acp_stdio`, and its `workspace_image` for a remote transport. `terminal/create` runs the command in a container of that image with the execution directory mounted at the workspace root, through the run's sandbox scope (per `EAC-execute-agent-cli.md` EAC-FR-QYBJ).
17. **EAP-FR-JHGK** For `acp_stdio`, a terminal command runs in the agent's own container. For a remote transport, the executor starts one terminal container on the first `terminal/create` of a turn and runs every later command of the turn in it.
18. **EAP-FR-OMXF** The executor answers `terminal/output`, `terminal/wait_for_exit`, `terminal/kill`, and `terminal/release` as ACP defines them. It keeps at most `outputByteLimit` bytes, or 1 MiB where the agent gives none, from the end of the output. Each command gives one `command` activity. Every terminal is killed when the turn ends.
19. **EAP-FR-WNTS** `session/request_permission` under the `allow_in_scope` policy is answered at once with the first option of kind `allow_once`, else the first of kind `allow_always`. A request with neither is answered `cancelled`. Each request and its answer give a `permission_request` and a `permission_decision` activity.
20. **EAP-FR-CBQE** Under the `ask_author` policy, the executor records a pending permission on the run (per `../core/GXD-graduation-execution.md` GXD-FR-PQRM) and waits. The author's choice of an option answers `selected` with that option. A cancellation of the turn answers every pending request `cancelled`.
21. **EAP-FR-YVOA** Every result carries a `session` with `session_id` set to the ACP `sessionId`, a null `continuation_token`, and `vendor` set to `acp:<backend id>`.
22. **EAP-FR-NLZD** A resumed turn opens a new connection and calls `session/resume` where the agent declares `sessionCapabilities.resume`, else `session/load` where it declares `loadSession`. Updates that `session/load` replays give no activity. An agent that declares neither, or refuses the session, gives `resume_unavailable`.
23. **EAP-FR-BTUF** Cancellation and the turn time limit send `session/cancel`, wait at most 10 seconds for the prompt to return, and then close the transport. The result is `cancelled` or `timeout`.
24. **EAP-FR-ZEWQ** At the end of every turn the executor calls `session/close` where the agent declares it, and then closes the transport: DELETE for `acp_http`, a close frame for `acp_websocket`, and container removal for `acp_stdio`.
25. **EAP-FR-VAPX** A steering message in `interrupt` mode sends `session/cancel`, waits for the live prompt to return, and then sends `session/prompt` in the same session with the steering text as one `text` block (per `../core/RST-run-steering.md` RST-FR-HQZO).
26. **EAP-FR-IQKG** A steering message in `after_step` mode is sent as the next `session/prompt` in the same session when the live prompt returns `end_turn`. The turn's answer is the answer of the last prompt.
27. **EAP-FR-SKNF** In `git_branch` mode, the executor prepares the exchange branch before `initialize` and applies it after a completed result of a work-kind turn (per `../core/GBX-git-branch-exchange.md` GBX-FR-MRUE, GBX-FR-YTPA).
28. **EAP-FR-ELSH** A transport failure before the first prompt is a pre-launch error: `unreachable`, `rejected` for an HTTP 401 or 403 or a refused handshake, `tls_untrusted`, `image_unavailable` for a container that cannot start, or `protocol_error` for a message that does not parse. A transport failure after the first prompt gives a retryable `failed` result with the code `connection_lost`.
29. **EAP-FR-QWOG** Every log record of the executor names the backend id, the transport, the method, and the outcome. No log record, activity, or error holds the bearer secret, a file's content, a command's output, or the task document.

## Contract surface
### Internal (Rust API, no Tauri command)
```text
run_turn(turn: AgentTurn) → TurnReport | TurnFailure   // the port of IMA-implementation-agents.md
```

### Wire methods
Sent: `initialize`, `session/new`, `session/load`, `session/resume`, `session/prompt`, `session/cancel`, `session/close`.
Answered: `session/request_permission`, `fs/read_text_file`, `fs/write_text_file`, `terminal/create`, `terminal/output`, `terminal/wait_for_exit`, `terminal/kill`, `terminal/release`. Any other request from the agent is answered with JSON-RPC error -32601.

## Non-functional requirements
- A pending permission does not stop the turn's time limit.
- The executor holds one connection per turn.
