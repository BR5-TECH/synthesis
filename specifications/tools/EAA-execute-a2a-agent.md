# Execute A2A agent

**Spec code:** `EAA`
**HLD:** GR-6

## Intent
The executor that runs one turn on a remote agent through the Agent2Agent protocol (A2A), version 1.0, over its JSON-RPC binding with streaming. A graduation turn whose stage is bound to an `a2a` backend (per `../core/PAB-protocol-agent-backends.md`) reaches it through `EAC-execute-agent-cli.md`'s single entry point. It returns the same result that a CLI turn returns, so the graduation loop treats a remote turn as it treats a container turn. The remote agent cannot see the working copy, so its code moves through a branch on the project remote (per `../core/GBX-git-branch-exchange.md`). Out of scope: the registry and the Agent Card check, which `../core/PAB-protocol-agent-backends.md` owns; push notifications, the gRPC and HTTP+JSON bindings, and the extended Agent Card, which no turn uses.

## Functional requirements
1. **EAA-FR-CKRV** The executor speaks A2A 1.0. It uses the first interface of the stored card with `protocolBinding` `JSONRPC` and a `protocolVersion` whose major version is 1. It sends the header `A2A-Version: 1.0` on every request, and the interface's `tenant` where the card names one.
2. **EAA-FR-TXOD** Every request is one JSON-RPC 2.0 call, posted to the interface URL with `Content-Type: application/json`, under the shared TLS configuration (per `../core/AAP-ai-api-integrations.md` AAP-FR-WMCX). A `bearer` backend adds its secret on the terms of `../core/PAB-protocol-agent-backends.md` PAB-FR-NYOG.
3. **EAA-FR-QMBE** A fresh turn sends one `SendStreamingMessage`. Its message has role `ROLE_USER`, a new `messageId`, and two parts: a `text` part that holds the instruction and the response contract of `EAC-execute-agent-cli.md`, and a `data` part that holds the task document.
4. **EAA-FR-LJAW** The task document is the document a CLI receives on stdin (per `EAC-execute-agent-cli.md`): the protocol version, the instruction, the `input`, the result contract with its schema, and the execution limits. For a turn with an execution directory, `input` also holds the `exchange` object of `../core/GBX-git-branch-exchange.md` GBX-FR-WDNS.
5. **EAA-FR-NPGZ** The message `metadata` holds `synthesis.turn_kind` and `synthesis.skill_id`, the skill that the stage binding names. The executor checks the request against the limits of `EAC-execute-agent-cli.md` EAC-FR-08 before it sends anything.
6. **EAA-FR-HUVA** The executor reads the response as a stream of server-sent events. Each event holds one JSON-RPC response whose `result` holds exactly one of `task`, `message`, `statusUpdate`, or `artifactUpdate`. An event that does not parse yields an `unrecognized` activity and the stream continues.
7. **EAA-FR-RFKO** Each stream event becomes one activity for the run's sinks (per `EAC-execute-agent-cli.md` EAC-FR-33): a status message's text is `message`, an artifact update is `tool_result` with the artifact's name, a state change is `started` for `TASK_STATE_WORKING` and `finished` for a terminal state, and anything else is `unrecognized`.
8. **EAA-FR-XNRD** The stream ends at a terminal state (`TASK_STATE_COMPLETED`, `TASK_STATE_FAILED`, `TASK_STATE_CANCELED`, `TASK_STATE_REJECTED`) or an interrupted state (`TASK_STATE_INPUT_REQUIRED`, `TASK_STATE_AUTH_REQUIRED`). A response whose `result` holds a `message` and no task ends the turn as a completed turn with that message as its answer.
9. **EAA-FR-FYWE** At `TASK_STATE_COMPLETED`, the executor reads the response envelope from the last artifact `data` part that decodes as an envelope. Where none does, it reads the last agent message's `text` on the terms of the Codex response source. An answer that does not decode is `invalid_structured_output`, as for a CLI turn.
10. **EAA-FR-MOQK** `TASK_STATE_FAILED` gives a `non_zero_exit` result with exit code 1, and `vendor_failure` holds the status message's text, masked, on one line, cut to 300 characters (per `EAC-execute-agent-cli.md` EAC-FR-KBVA).
11. **EAA-FR-BGSI** `TASK_STATE_REJECTED` gives a `non_zero_exit` result whose `vendor_failure` begins with `agent rejected the task:`. `TASK_STATE_AUTH_REQUIRED` gives a `non_zero_exit` result whose `vendor_failure` says that the agent asks for authentication that the backend does not supply.
12. **EAA-FR-PCVY** `TASK_STATE_CANCELED` that the executor did not ask for gives `terminated`. A cancellation that the executor asked for gives `cancelled`.
13. **EAA-FR-IXQA** `TASK_STATE_INPUT_REQUIRED` gives a completed result whose envelope has the outcome `escalation_required`. The status message's `data` part, where it decodes as an escalation, gives the reason and the questions. Otherwise the message's text is the reason and one question with no options.
14. **EAA-FR-DHKT** Every result carries a `session` with `session_id` set to the task's `contextId`, `continuation_token` set to the task id, and `vendor` set to `a2a:<backend id>` (per `EAC-execute-agent-cli.md` EAC-FR-WLOC).
15. **EAA-FR-SAVM** A resumed `work` or `merge_work` turn whose `continuation_token` names a task in `TASK_STATE_INPUT_REQUIRED` sends `SendStreamingMessage` with that `taskId` and `contextId`. Its message holds the answers or the correction as a `text` part and the task document as a `data` part.
16. **EAA-FR-WZKG** A resumed turn whose task is terminal, or that the server answers with `TaskNotFoundError` (-32001) or `UnsupportedOperationError` (-32004), sends a new task in the same `contextId`, with `referenceTaskIds` holding the earlier task id. A `contextId` that the server refuses gives `resume_unavailable`.
17. **EAA-FR-ZGLC** A stream that closes before a terminal or interrupted state is reopened with `SubscribeToTask`, at most three times, after 1, 2, and 4 seconds. After the last attempt, the executor reads `GetTask` once. A task that is still not settled gives a retryable `failed` result with the code `stream_lost`.
18. **EAA-FR-UJOB** Cancellation and the turn time limit send `CancelTask` for the live task, wait at most 5 seconds for its answer, and close the stream. The result is `cancelled` or `timeout`, whatever the server answered. `TaskNotCancelableError` (-32002) is logged and ignored.
19. **EAA-FR-KFLR** A JSON-RPC error that ends the first call maps to a pre-launch error: `VersionNotSupportedError` (-32009) to `protocol_version_unsupported`, an HTTP 401 or 403 to `rejected`, a connection failure to `unreachable`, a certificate failure to `tls_untrusted`, and any other error to `agent_error` with the code. No container is created.
20. **EAA-FR-OCTN** Before the first call of a turn with an execution directory, the executor prepares the exchange branch (per `../core/GBX-git-branch-exchange.md` GBX-FR-MRUE). After a `completed` result of a work-kind turn, it applies the branch to the execution directory (GBX-FR-YTPA) before it returns.
21. **EAA-FR-EJYQ** A steering message in `interrupt` mode sends `CancelTask` for the live task, then a new task in the same `contextId` with `referenceTaskIds` holding the cancelled task. Its message holds the steering text and the task document (per `../core/RST-run-steering.md` RST-FR-HQZO).
22. **EAA-FR-RYPM** A steering message in `after_step` mode waits until the live task is `TASK_STATE_COMPLETED`, then sends a new task in the same `contextId` with the steering text and the task document. The turn's answer is the envelope of the last task. A task that ends any other way leaves the message undelivered.
23. **EAA-FR-GVTB** Every record of the executor's log names the backend id, the task id, the state, and the outcome. No record, activity, or error holds the bearer secret, the interface URL with a credential, or the task document.

## Contract surface
### Internal (Rust API, no Tauri command)
```text
execute_a2a_turn(sink, launch: ProtocolLaunch, request: AgentExecutionRequest)
  → Result<AgentExecution, AgentExecutionError>
```
`AgentExecutionRequest`, `AgentExecution`, and `AgentExecutionError` are the types of `EAC-execute-agent-cli.md`. `ProtocolLaunch` comes from `../core/PAB-protocol-agent-backends.md` PAB-FR-OGPT. The steering inbox travels in the request (per `../core/RST-run-steering.md`).

### Wire methods used
`SendStreamingMessage`, `SubscribeToTask`, `GetTask`, `CancelTask`.

## Non-functional requirements
- A turn holds one HTTP connection for its stream at a time.
- The executor buffers at most the limits of `EAC-execute-agent-cli.md` EAC-FR-08 for stdout-like text; a longer agent message is cut and marked as truncated.
