# Agent MCP endpoint

**Spec code:** `AME`
**HLD:** GR-2, GR-4, KN-5, KN-6, FA-14

## Intent
The one MCP server of the application. Each agent that uses a tool of the application reaches it here, through one protocol: the conversation agent of the application (`../ai/CVL-conversation-loop.md`), the agentic CLIs that the application launches in a container or a VM (`../tools/EAC-execute-agent-cli.md`), and an external harness that the author connects (`EXA-external-agent-connections.md`). A request holds a token, and the token selects a **grant**: the tools, the project, and the identity of the caller. So a tool never asks the model who calls it. A tool can hold its answer while it waits for the author. The server also gives skills through the MCP skills extension. Out of scope: the MCP servers that a project connects to, which are `MCS-mcp-server-connections.md`'s.

## Functional requirements
1. **AME-FR-UAKL** The application runs at most one endpoint per process. It starts the endpoint at the first request for a grant, or at the start of the application where an external connection exists (per `EXA-external-agent-connections.md` EXA-FR-GSGW). The endpoint runs until the process ends.
2. **AME-FR-UQMD** The endpoint listens on `127.0.0.1`, on the port of `EXA-external-agent-connections.md` EXA-FR-DRNT where that port is free, or else on a TCP port that the operating system chooses. The port stays the same for the life of the process. On Linux, the endpoint also listens on the IPv4 address of the `docker0` interface where that interface exists.
   - *Why:* A fixed port keeps the egress rule of a sandbox VM equal between launches, so the VM is reused (per `../tools/EAC-execute-agent-cli.md` EAC-FR-UEFI).
3. **AME-FR-AYEH** Where the endpoint cannot start, the application logs one `ERROR` record with the cause and tries again at the next request for a grant. An endpoint whose server stopped is started again in the same way. A launch made while the endpoint is not running attaches no served tools (per `../tools/EAC-execute-agent-cli.md` EAC-FR-QOWE). A conversation turn fails (per `../ai/CVL-conversation-loop.md` CVL-FR-IDBZ).
4. **AME-FR-ERCC** The endpoint serves the MCP protocol revision `2026-07-28`, in which each request is complete by itself and no session exists. It answers `server/discover`. It also answers `initialize` for a client of an earlier revision that the MCP library knows, on the same path and with no session.
4. **AME-FR-DTWY** The endpoint serves the MCP Streamable HTTP transport at the path `/mcp`. It answers a `POST` of one JSON-RPC message with one JSON response, and a notification with `202 Accepted` and no body. It answers a `GET` at `/mcp` with `405`, and any other path with `404`. It sends no server-sent event stream.
4. **AME-FR-PHOG** A request whose `Host` header names no known address of the endpoint gets `403` and reaches no tool. The known addresses are the loopback names, the `docker0` address, and the host aliases of `../tools/EAC-execute-agent-cli.md` EAC-FR-PSOV. A request with an `Origin` header gets `403`.
   - *Why:* A web page in the browser of the author must not reach the endpoint through a changed DNS name.
4. **AME-FR-JNOZ** A grant has one of three kinds. A **launch grant** serves the tools of one CLI launch. A **turn grant** serves the tools of one conversation turn (per `../ai/CVL-conversation-loop.md` CVL-FR-IULT). A **connection grant** serves the external tools of one project (per `EXA-external-agent-connections.md`).
5. **AME-FR-XLJK** Each launch that attaches served tools gets a **launch grant**: a new token of 32 random bytes, bound to the served tools of that launch and their state. Requests of one launch grant are applied one at a time, in the order of arrival. Requests of different grants do not wait for each other.
5. **AME-FR-TLTT** Each call of a turn grant or a connection grant runs on a thread of its own, so a slow tool holds no other request.
6. **AME-FR-HYVI** A request is served only where its `Authorization` header is `Bearer <token>` of a live grant. Every other request gets `401` with no body before its body is read, changes nothing, and reaches no tool.
7. **AME-FR-GPRQ** Each call of a turn grant or a connection grant runs in the context of the project of the grant (per `PWN-project-windows.md` PWN-FR-CTXT), and never in the context of another open project.
7. **AME-FR-BYBK** A launch grant ends when the launch returns, and a turn grant ends when the turn ends, whatever the outcome. From that moment its token gets `401`. A token is never reused for another grant.
8. **AME-FR-TPCE** The token is a credential. The token of a launch reaches the agent only through the variable `SYNTHESIS_MCP_TOKEN` of the launch environment (per `../tools/EAC-execute-agent-cli.md` EAC-FR-15). The token of a turn stays in the process. A token is in no argument vector, response body, log record, or error payload.
9. **AME-FR-RQPI** The endpoint names itself `synthesis` and declares the `tools` capability. It answers `tools/list` with the tools of the grant, and `tools/call` by calling the named tool of the grant. It answers the skill methods for a connection grant alone (AME-FR-OLKK). Any other method, `ping` excepted, gets a JSON-RPC `-32601` error.
9. **AME-FR-ZOQN** Each tool definition has the annotations `readOnlyHint` and `destructiveHint`. `readOnlyHint` is true for exactly the tools that their specification declares read-only (per `../tools/TLC-tool-conventions.md` TLC-FR-17). `destructiveHint` is false for each tool.
9. **AME-FR-ZJRC** The result of a call of a turn grant or a connection grant holds `_meta` with `synthesis/endsTurn`, which is true where the call ended the turn of the caller. The result of a refusal also holds `synthesis/kind`, and `synthesis/retryable` and `synthesis/code` where the refusal states them.
9. **AME-FR-PTSI** A tool that returns a document gives it as one text block, with no JSON encoding. A tool that returns data gives the JSON text and the same object in `structuredContent`.
10. **AME-FR-VCVJ** A `tools/call` that a tool refuses answers a tool result with `isError: true` and the refusal message of the tool. A call of a tool that the grant does not serve gets a JSON-RPC `-32602` error. No refusal ends the grant.
11. **AME-FR-QVGE** A request body over 64 KiB for a launch grant, or over 4 MiB for another grant, gets `413` and reaches no tool. A body that is not one valid JSON-RPC message gets a JSON-RPC `-32700` or `-32600` error.
11. **AME-FR-JQSB** The endpoint holds at most 64 connections at one time and closes a connection past that number at once. The head and the body of one request each have 10 seconds. A body that takes longer gets `408`, and a head that takes longer closes the connection.
11. **AME-FR-VQKD** After an accept fails, the endpoint waits 100 milliseconds before the next accept, and it logs one `WARN` record for each run of failed accepts. On Linux, where no `docker0` address exists at start, it logs one `INFO` record.
11. **AME-FR-WAOV** A served tool can answer a call with a **waiting answer** in place of a result. The endpoint then holds the response of that request open, applies the next requests of the grant, and sends the tool result when the tool gives it. The endpoint sets no limit on that time.
11. **AME-FR-CEML** A waiting call does not hold the order of the requests of its grant (AME-FR-XLJK) while it waits.
11. **AME-FR-BCTT** A waiting call logs one record when it ends, with the tool name, how it ended (`answered`, `grant_ended`, or `connection_closed`), and the waited time. The record holds no argument and no answer.
11. **AME-FR-GMVJ** When a grant ends while one of its calls waits, the endpoint answers that call with a tool result with `isError: true` and the text `The turn has ended.`, where the connection is still open. A waiting call whose connection closes is dropped, and its tool is told so.
11. **AME-FR-KABK** A waiting call holds one of the connections of AME-FR-JQSB. The time limits of AME-FR-JQSB apply to the head and the body of the request alone, and not to the time the tool takes to answer.
12. **AME-FR-WIPR** The endpoint keeps no MCP session state beyond the grant. It sets no `Mcp-Session-Id` header and accepts a request with or without one.
13. **AME-FR-NWWL** The endpoint logs its start with its port and addresses, a failed start with its cause, each refused request with its reason (`unauthorized`, `forbidden_host`, `forbidden_origin`, `too_large`, `timed_out`, `too_many_connections`, `malformed`, `unknown_method`, `unknown_tool`), and each tool call with the grant kind, the tool name, and the outcome. No record holds a token, a request body, or tool arguments.


### Skills
14. **AME-FR-OLKK** For a connection grant, the endpoint declares the extension `io.modelcontextprotocol/skills` and the `resources` capability. It answers `skills/list`, `skills/get`, `resources/list`, and `resources/read`. For the other grants it declares neither.
15. **AME-FR-VFTI** The skills are the built-in skills and the synthesis skills of the project of the grant (per `DSL-dynamic-skills-loading.md`). A project skill of an ecosystem folder is not served.
    - *Why:* An external harness reads the skills of those folders from the disk of the project.
16. **AME-FR-VHJG** The URI of a skill file is `skill://<source>/<skill name>/<path in the folder of the skill>`. The source is `builtin` or `synthesis`. The skill name is the `name` of the frontmatter.
17. **AME-FR-AQXQ** A skill entry holds its URI, its whole frontmatter, and each file of its folder with its URI, its SHA-256 digest, and its size.
18. **AME-FR-VQOU** A skill with no `name` in its frontmatter, with more than 512 files, or with more than 16 MiB of files is not served. The endpoint logs one `WARN` record with the folder name of the skill and the reason.
19. **AME-FR-QADE** `resources/read` returns a file of a served skill only. It never follows a symbolic link and never reads outside the folder of the skill. An unknown URI gets a JSON-RPC `-32602` error.

## Contract surface

The endpoint registers no Tauri command and emits no Tauri event. It is an internal Rust API that `../tools/EAC-execute-agent-cli.md` reaches at launch, `../ai/CVL-conversation-loop.md` reaches at the start of a turn, and `EXA-external-agent-connections.md` reaches for the connections. It is also an HTTP surface that each agent reaches.

```
agent_mcp_endpoint() → Result<EndpointHandle, EndpointUnavailable>
                                        // starts the endpoint once (AME-FR-UAKL)

EndpointHandle {
  port: u16,
  grant(served: ServedTools) → LaunchGrant
  turn_grant(project_id, tools: DynamicTool[]) → LaunchGrant    // AME-FR-JNOZ
}

LaunchGrant {                           // ends when dropped (AME-FR-BYBK)
  token: SecretString
}

ServedTools {                           // the tools of one grant (AME-FR-XLJK)
  definitions() → ToolDefinition[]
  call(name, arguments) → ToolCall | unknown_tool
  dropped(call_id)                      // a waiting call whose connection closed (AME-FR-GMVJ)
}

ToolCall =
    { ready: ToolAnswer }
  | { waiting: call_id, answer: Future<ToolAnswer> }   // AME-FR-WAOV

ToolAnswer = { data: Value } | { refused: string }

EndpointUnavailable { cause: string }   // AME-FR-AYEH
```

### The HTTP surface

```
POST /mcp
  Authorization: Bearer <token>
  Content-Type: application/json
  body: one JSON-RPC 2.0 message        // AME-FR-QVGE

  200 application/json                  // the JSON-RPC response
  202                                   // a notification
  401                                   // no live grant (AME-FR-HYVI)
  403                                   // the Host or the Origin (AME-FR-PHOG)
  408                                   // the body took longer than 10 s (AME-FR-JQSB)
  413                                   // the body is too large
GET  /mcp → 405
*    other → 404
```

## Non-functional requirements
- Docker Desktop on macOS and the microsandbox VM reach a listener on `127.0.0.1` of this machine through their host aliases `host.docker.internal` and `host.microsandbox.internal`.
- A tool call that does not wait is answered within a few milliseconds, so the agent does not wait for the author's screen.
- No other process on this machine can call a tool without the token of a live grant.
