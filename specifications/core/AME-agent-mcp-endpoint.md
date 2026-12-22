# Agent MCP endpoint

**Spec code:** `AME`
**HLD:** GR-2, GR-4

## Intent
The one MCP endpoint that the application serves to the agentic CLIs it launches. An agent runs in a container or a micro VM and reaches the application only through its stdin and stdout, so it cannot tell the application anything while its turn runs. This endpoint gives it a channel back: an HTTP MCP server on this machine that serves the tools of one launch, such as the milestone tool of `../tools/MLT-milestone-tool.md` and the author tools of `../tools/EAC-execute-agent-cli.md` EAC-FR-HRTK, to that launch alone. A tool can hold its answer while it waits for the author, so an agent can ask a question and get the answer in the same call. Each launch gets its own token, and the endpoint answers a request only for a launch that still runs.

## Functional requirements
1. **AME-FR-UAKL** The application runs at most one endpoint per process. It starts the endpoint at the first launch that attaches served tools (per `../tools/EAC-execute-agent-cli.md` EAC-FR-HRTK), and the endpoint runs until the process ends.
2. **AME-FR-UQMD** The endpoint listens on `127.0.0.1` on a TCP port that the operating system chooses when the endpoint starts. The port stays the same for the life of the process. On Linux, the endpoint also listens on the IPv4 address of the `docker0` interface where that interface exists.
   - *Why:* A fixed port keeps the egress rule of a sandbox VM equal between launches, so the VM is reused (per `../tools/EAC-execute-agent-cli.md` EAC-FR-UEFI).
3. **AME-FR-AYEH** Where the endpoint cannot start, the application logs one `ERROR` record with the cause and tries again at the next launch that attaches served tools. A launch made while the endpoint is not running attaches no served tools (per `../tools/EAC-execute-agent-cli.md` EAC-FR-QOWE).
4. **AME-FR-DTWY** The endpoint serves the MCP Streamable HTTP transport at the path `/mcp`. It answers a `POST` of one JSON-RPC message with one JSON response, and a notification with `202 Accepted` and no body. It answers a `GET` at `/mcp` with `405`, and any other path with `404`. It sends no server-sent event stream.
5. **AME-FR-XLJK** Each launch that attaches served tools gets a **launch grant**: a new token of 32 random bytes, bound to the served tools of that launch and their state. Requests of one grant are applied one at a time, in the order of arrival. Requests of different grants do not wait for each other.
6. **AME-FR-HYVI** A request is served only where its `Authorization` header is `Bearer <token>` of a live grant. Every other request gets `401` with no body before its body is read, changes nothing, and reaches no tool.
7. **AME-FR-BYBK** A grant ends when the launch returns, whatever its outcome. From that moment its token gets `401`. A token is never reused for another launch.
8. **AME-FR-TPCE** The token is a credential. It reaches the agent only through the variable `SYNTHESIS_MCP_TOKEN` of the launch environment (per `../tools/EAC-execute-agent-cli.md` EAC-FR-15), and it is in no argument vector, response body, log record, or error payload.
9. **AME-FR-RQPI** The endpoint answers `initialize` with the server name `synthesis` and the `tools` capability, `tools/list` with the served tools of the grant, and `tools/call` by calling the named tool of the grant. A method outside these, `ping` excepted, gets a JSON-RPC `-32601` error.
10. **AME-FR-VCVJ** A `tools/call` that a tool refuses answers a tool result with `isError: true` and the refusal message of the tool. A call of a tool that the grant does not serve gets a JSON-RPC `-32602` error. No refusal ends the grant.
11. **AME-FR-QVGE** A request body over 64 KiB gets `413` and reaches no tool. A body that is not one valid JSON-RPC message gets a JSON-RPC `-32700` or `-32600` error.
11. **AME-FR-JQSB** The endpoint holds at most 64 connections at one time and closes a connection past that number at once. The head and the body of one request each have 10 seconds. A body that takes longer gets `408`, and a head that takes longer closes the connection.
11. **AME-FR-VQKD** After an accept fails, the endpoint waits 100 milliseconds before the next accept, and it logs one `WARN` record for each run of failed accepts. On Linux, where no `docker0` address exists at start, it logs one `INFO` record.
11. **AME-FR-WAOV** A served tool can answer a call with a **waiting answer** in place of a result. The endpoint then holds the response of that request open, applies the next requests of the grant, and sends the tool result when the tool gives it. The endpoint sets no limit on that time.
11. **AME-FR-CEML** A waiting call does not hold the order of the requests of its grant (AME-FR-XLJK) while it waits.
11. **AME-FR-BCTT** A waiting call logs one record when it ends, with the tool name, how it ended (`answered`, `grant_ended`, or `connection_closed`), and the waited time. The record holds no argument and no answer.
11. **AME-FR-GMVJ** When a grant ends while one of its calls waits, the endpoint answers that call with a tool result with `isError: true` and the text `The turn has ended.`, where the connection is still open. A waiting call whose connection closes is dropped, and its tool is told so.
11. **AME-FR-KABK** A waiting call holds one of the connections of AME-FR-JQSB. The time limits of AME-FR-JQSB apply to the head and the body of the request alone, and not to the time the tool takes to answer.
12. **AME-FR-WIPR** The endpoint keeps no MCP session state beyond the grant. It sets no `Mcp-Session-Id` header and accepts a request with or without one.
13. **AME-FR-NWWL** The endpoint logs its start with the port and the addresses, a failed start with its cause, each refused request with its reason code (`unauthorized`, `too_large`, `timed_out`, `too_many_connections`, `malformed`, `unknown_method`, `unknown_tool`), and each tool call with the tool name and whether the tool accepted it. No record holds a token, a request body, or tool arguments.

## Contract surface

The endpoint registers no Tauri command and emits no Tauri event. It is an internal Rust API that `../tools/EAC-execute-agent-cli.md` reaches at launch, and an HTTP surface that the agent reaches.

```
agent_mcp_endpoint() → Result<EndpointHandle, EndpointUnavailable>
                                        // starts the endpoint once (AME-FR-UAKL)

EndpointHandle {
  port: u16,
  grant(served: ServedTools) → LaunchGrant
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
  body: one JSON-RPC 2.0 message        // at most 64 KiB

  200 application/json                  // the JSON-RPC response
  202                                   // a notification
  401                                   // no live grant (AME-FR-HYVI)
  408                                   // the body took longer than 10 s (AME-FR-JQSB)
  413                                   // the body is too large
GET  /mcp → 405
*    other → 404
```

## Non-functional requirements
- Docker Desktop on macOS and the microsandbox VM reach a listener on `127.0.0.1` of this machine through their host aliases `host.docker.internal` and `host.microsandbox.internal`.
- A tool call that does not wait is answered within a few milliseconds, so the agent does not wait for the author's screen.
- No other process on this machine can call a tool without the token of a live grant.
