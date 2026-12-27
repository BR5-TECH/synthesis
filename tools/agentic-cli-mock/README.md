# agentic-cli-mock

A standalone stand-in for an agentic CLI — Claude Code or Codex — that a test
launches instead of the real tool. It asserts the executable contract itself:
which arguments were built, what reached stdin, what came back on stdout and
stderr, what the exit status meant, and how long the caller waited.

It is test infrastructure. It is not a production agent backend, not a
drop-in replacement for either tool, and it simulates nothing about what an
agent *does* — only about how one is *invoked*.

The specification is `specifications/infra/ACM-agentic-cli-mock.md`.

## Build

```sh
cargo build --manifest-path tools/agentic-cli-mock/Cargo.toml
```

The executable lands at:

```text
tools/agentic-cli-mock/target/debug/agentic-cli-mock
```

Add `--release` for `target/release/agentic-cli-mock`. On Windows both carry a
`.exe` suffix. The build never installs anything onto `PATH`.

The crate is its own workspace root — the repository root holds no Cargo
manifest. The CLI mode needs only `serde`, `serde_json` and `base64`; the
server protocol modes add `tokio`, `hyper` (HTTP/1.1 server), `hyper-util`,
`http-body-util`, `bytes`, `futures-util` and `tokio-tungstenite` (no TLS
feature). It compiles in a checkout with no `src-tauri/` directory at all, and
needs none of the system libraries the application links against.

Its tests:

```sh
cd tools/agentic-cli-mock && cargo clippy --locked --all-targets -- -D warnings && cargo nextest run
```

## Invoke

```text
agentic-cli-mock --tool <claude|codex|vibe|docker|docker+claude|docker+codex|docker+vibe> \
                 --scenario <path-to-json> -- <tool arguments...>
```

- `--tool` and `--scenario` are both required and both take a **space-separated**
  value. The `--tool=claude` spelling is not defined.
- `--` terminates the mock's own options. Every token after it is treated as an
  argument the simulated CLI received — including empty strings, repeats, and
  tokens that look like the mock's own options. An invocation with no `--`
  supplies an empty received vector, which is not itself an error.
- Because `--` terminates options, it is never taken as an option's *value*:
  `--tool claude --scenario -- -p` reports a missing `--scenario` rather than
  treating `--` as the path.
- Repeating either option is an error, including as the final token with no
  value after it.

```sh
agentic-cli-mock --tool claude --scenario scenarios/claude-headless.json -- \
    -p "Summarise the staged diff in one sentence." < /dev/null
```

> **stdin must reach EOF.** The mock reads stdin to EOF on every run that gets
> past parsing its own options, whether or not the scenario validates it, so a
> caller can always write its payload and close without risking a broken pipe.
> The cost is that a run which inherits a terminal's stdin never proceeds:
> redirect from `/dev/null`, or close the stream, when you are supplying no
> input.

## Scenario schema

```json
{
  "version": 1,
  "expected": {
    "args": ["-p", "expected prompt"],
    "stdin": null
  },
  "response": {
    "stdout": {"encoding": "utf8", "value": "{\"result\":\"ok\"}\n"},
    "stderr": {"encoding": "utf8", "value": ""},
    "exit_code": 0,
    "delay_ms": 0
  }
}
```

| Field | Required | Rules |
|---|---|---|
| `version` | yes | The integer `1`. Not `"1"`, not `1.0`. |
| `expected.args` | no | Exact ordered list of strings — the **complete** received vector. An empty list requires an empty vector. |
| `expected.required_args` | no | Positional-independent requirements, `{"value": …}` or `{"name": …, "value": …}`. `name` is diagnostic metadata and is never matched against anything. An empty list requires nothing. |
| `expected.stdin` | no | Absent = not validated. `null` = the caller must supply zero bytes. A payload = those exact bytes. |
| `response.stdout` | yes | Payload, emitted verbatim. |
| `response.stderr` | yes | Payload, emitted verbatim. |
| `response.exit_code` | yes | Integer `0..=255`, never `64` or `65`. |
| `response.delay_ms` | no | Integer `0..=10000`. Defaults to `0`. |

A **payload** is a bare JSON string, `{"encoding": "utf8", "value": …}`, or
`{"encoding": "base64", "value": …}`. The bare string form is exactly the
`utf8` object form. Bytes are decoded once and thereafter compared and emitted
verbatim — no Unicode normalisation, no line-ending translation, and no newline
added or removed. A test that needs structured JSON supplies its exact
serialized text; the mock never parses or re-serializes a payload.

Anything else is rejected: an unknown field at any level, a repeated key in any
object, an unknown encoding, undecodable base64, and any value outside the
stated types or ranges.

`version`, `exit_code` and `delay_ms` accept only JSON *integer* literals.
Spellings that JSON's data model treats as the same number but writes as a
float — `1.0`, `1E2`, `0e0`, `-0` — are rejected, in the same way `"version":
1.0` is.

Both `args` and `required_args` may be present, and both must then pass.

### Adapter validation

Each tool's headless convention is validated on top of whatever the scenario
says, and neither can waive the other:

| `--tool` | requires the token |
|---|---|
| `claude` | `-p` |
| `codex` | `exec` |
| `vibe` | `--auto-approve` |
| `docker` | `run` |
| `docker+claude` | `run` and `-p` |
| `docker+codex` | `run` and `exec` |
| `docker+vibe` | `run` and `--auto-approve` |

Every token an adapter lists must appear, at any position. Nothing else about
the vector is constrained by the adapter.

The composite entries exist because a container runtime with an entrypoint adds
no process to stand in for: it passes everything after the image straight to the
program it launches and forwards stdin to it. Replacing `docker` with this
executable therefore replaces the vendor CLI too, and `docker+claude`,
`docker+codex`, and `docker+vibe` are what validate both halves of that vector in one run. Use the
single-layer entries to check one layer in isolation.

## Exit codes

| Code | Meaning |
|---|---|
| `64` | Mock configuration error — invalid invocation, unreadable scenario, malformed JSON, duplicate key, or invalid scenario data. |
| `65` | Expectation mismatch — adapter validation or a configured expectation failed. |
| `0..255` otherwise | The configured simulated tool exit code, passed through unchanged. |

A caller-enforced timeout or kill gets no classification from the mock: it is
identified by the caller's own termination status. A configured `delay_ms`
keeps the process alive and silent for its duration, which is what makes
timeout handling testable.

Both failure codes suppress the configured response entirely — no configured
stdout byte, no configured stderr byte, and the configured exit code unused.

## The failure record

A configuration error or an expectation mismatch writes exactly one JSON object
followed by exactly one newline to stderr, and nothing else:

```json
{"kind":"expectation_mismatch","code":65,"tool":"claude","check":"args","index":1,"expected_length":26,"actual_length":5,"mismatch_type":"value"}
```

Fields always appear in that order. `kind`, `code` and `check` are always
present; `tool` is present once `--tool` has resolved to a registered adapter;
everything else appears only where it applies. The record is byte-identical
across runs for the same input and failure.

**It never contains an expected or actual value, a decoded payload, or the
scenario path** — a mismatch is described by location, length and category
alone, so a scenario holding a token or a prompt can fail without disclosing it,
and without disclosing where on disk it lives. `expected_length` and
`actual_length` are element counts when two vectors are compared and byte
counts when two arguments or two stdin streams are.

`check` is one of `scenario`, `adapter`, `args`, `required_args`, `stdin`,
and `protocol` for a protocol mode.
Every configuration error reports `check: "scenario"`; which one it was lives in
`mismatch_type`.

`mismatch_type` is drawn from a fixed set:

| `check` | categories |
|---|---|
| `adapter` | `missing_headless_argument` |
| `args` | `arity`, `value` |
| `required_args` | `absent` |
| `stdin` | `length`, `content` |
| `scenario` | `missing_tool_option`, `unknown_tool`, `missing_scenario_option`, `unknown_option`, `unreadable`, `malformed_json`, `duplicate_key`, `unknown_field`, `bad_version`, `bad_encoding`, `bad_type`, `bad_exit_code`, `bad_delay` |
| `scenario` (protocol modes) | `both_mode_options`, `unknown_protocol`, `listen_failed` |
| `protocol` | `unexpected_request`, `answer_content`, `client_closed` |

An `arity` failure reports element counts and no index. A `value` failure
reports the lowest differing index and the two arguments' byte lengths. An
`absent` requirement reports its index, its `name` where it has one, and the
required value's byte length — with no actual length, because nothing was found
to measure.

### Which check fails first

Checks run in a fixed order and the first failure is the one reported:

1. adapter validation
2. `expected.args`
3. `expected.required_args`
4. `expected.stdin`

Invocation problems are resolved before any of that, in this order: the tool is
resolved first (so every later record can name it), then an undefined or
repeated option, then a missing `--scenario`. A repeated `--tool` or
`--scenario` reports `unknown_option`, since neither spelling is an invocation
the mock defines.

## Protocol modes

```
agentic-cli-mock --protocol <a2a|acp-stdio|acp-websocket|acp-http> --scenario <path>
```

`--protocol` takes the place of `--tool`. An invocation that names both is a
configuration error (`both_mode_options`), and so is an unknown mode
(`unknown_protocol`).

- `acp-stdio` speaks newline-delimited JSON-RPC on its own stdin and stdout.
  It ends when stdin ends, and exits `65` at once when a step fails, after
  it answered the prompt with a JSON-RPC error.
- `acp-websocket`, `acp-http` and `a2a` are server modes. Each one listens on
  `127.0.0.1` at a port that the system assigns, writes one line
  `listening <address>` (for example `listening 127.0.0.1:53211`) to stdout,
  and serves until stdin closes. Then it exits `0`, or writes one failure
  record and exits `65` when a step failed, a step still waits, or an awaited
  request did not arrive. The record is written when stdin closes, not when
  the failure occurs. A port that cannot be bound exits `64` with
  `listen_failed`.

The mock opens no socket apart from this loopback listener and resolves no
hostname.

### The protocol scenario

```text
ProtocolScenario {
  version:     1,                 // required
  agent?:      { load_session?, resume?, close?, protocol_version? },  // ACP
  session_id?: string,            // ACP, default "mock-session"
  prompts?:    PromptScript[],    // ACP, one for each session/prompt
  card?:       object,            // a2a: the Agent Card
  turns?:      Turn[],            // a2a: one for each SendStreamingMessage
  bearer?:     string,            // server modes: the required bearer secret
}
```

Unknown fields are refused at every level (`unknown_field`). Where `bearer`
is given, a server-mode request without `Authorization: Bearer <bearer>` gets
HTTP `401`. In `a2a` mode the Agent Card is public and needs no bearer.

### ACP modes

The `agent` capabilities (`load_session`, `resume`, `close`, and an optional
`protocol_version`) shape the `initialize` answer. `session_id` is what
`session/new` returns. `prompts` holds one entry for each `session/prompt` in
order. Each prompt has `steps` and a `stop_reason` (`end_turn` where absent). A
step is one of:

- `{"say": "text"}` sends an `agent_message_chunk` update.
- `{"update": {...}}` sends a `session/update` with this `update` object.
- `{"request": {"method", "params", "holds"}}` sends a request to the client
  and waits for its answer. The answer must hold the `holds` text.
- `{"expect": {"method", "holds"}}` waits for a message of the client with
  this method that holds the text. A matching request with an id gets an
  empty result. A `session/cancel` that matches ends the prompt with
  `cancelled`.

An `expect` step of `session/prompt` that is the **first** step of a prompt
checks the `session/prompt` that began that prompt, for example the prompt
that carries a steering message. A prompt that does not hold the text gets
`-32600`, and the run fails at step `0`.

`holds` matches the text of the client's message, never its keys or its JSON
syntax: the `text` of the content blocks of a `session/prompt`, every text
value of the `result` of an answer (for example the `optionId` of a
permission answer), and every text value of the `params` of any other message.

The mock answers `initialize`, `session/new`, `session/resume`,
`session/load` and `session/close`, ignores a `session/cancel` outside a
prompt, and answers any other request with `-32601`. A `session/cancel` while
a request waits ends the prompt with `cancelled`, and so does a
`session/cancel` that is already here while the prompt plays steps that do not
wait. A cancel that comes after the next `session/prompt` belongs to that
prompt. A request that does not match an `expect` step gets a JSON-RPC error. A
wrong answer, a mismatch, or a client that closes while a step waits gives one
failure record with `check: "protocol"`, the step index, and exit `65`. After a
failed step, the prompt and every request that is already here get the error
`-32603`. A request that did not match an `expect` step keeps its `-32600`.

These scripts give a permission prompt and a steering message:

```json
{
  "version": 1,
  "prompts": [
    { "steps": [
      { "say": "Working." },
      { "request": {
        "method": "session/request_permission",
        "params": { "toolCall": { "toolCallId": "t1", "title": "Run tests", "kind": "execute" },
                    "options": [{ "optionId": "allow-once", "name": "Allow", "kind": "allow_once" }] },
        "holds": "allow-once"
      } },
      { "expect": { "method": "session/cancel" } }
    ] },
    { "steps": [
      { "expect": { "method": "session/prompt", "holds": "Cover the empty case" } },
      { "say": "{\"status\":\"done\"}" }
    ] }
  ]
}
```

An interrupt sends `session/cancel`, which ends the first prompt with
`cancelled`, and then the steering text as the next `session/prompt`. An
after-step message is the next `session/prompt` after `end_turn`, so its
script is the same as the second one.

In the server modes each connection gets its own engine, and the prompts play
in order across all connections, so a client that opens a new connection for
each turn gets the next prompt each time.

**`acp-websocket`.** One WebSocket per connection, at any path. Each text frame
is one JSON-RPC message; a binary frame is ignored. The bearer, where the
scenario has one, goes in the `Authorization` header of the handshake.

**`acp-http`.** The streamable HTTP transport of the ACP remote transport RFD:

- `initialize` is a `POST` without `Acp-Connection-Id`. It is answered `200`
  with the header `Acp-Connection-Id`, one cookie (`acp_mock=…`), and the
  JSON-RPC response in the body.
- Every later request carries `Acp-Connection-Id` and the cookie. A request
  without the cookie gets `400` and is a failure (`unexpected_request`, no
  index). An unknown connection id gets `404`.
- Every later `POST` (requests, notifications, and the client's answers to
  agent requests) is answered `202`.
- Each message of the agent goes on a `GET` `text/event-stream`, one event
  `data: <json>` for each message. A stream opened with `Acp-Session-Id` gets
  the answers to posts that carried that header and the agent messages whose
  `params.sessionId` names that session. A stream opened without it (the
  connection stream) gets the rest, for example the `session/new` answer.
  Messages wait until their stream is open, and a new stream for the same key
  ends the one before it.
- `DELETE` ends the connection.
- After a failed step, the prompt and the requests that wait get their
  JSON-RPC error on their streams. Then every stream of the connection ends,
  and a later `POST` gets `410`.

The mock speaks HTTP/1.1 only. The application's HTTP client offers HTTP/2
only through TLS ALPN, so over plain `http://127.0.0.1` it speaks HTTP/1.1
too.

### The `a2a` mode

A2A 1.0 over its JSON-RPC binding, HTTP/1.1.

- `GET /.well-known/agent-card.json` gives `card`, with each `{base_url}` text
  in it replaced by `http://<listening address>`. Use
  `"url": "{base_url}/"` in `supportedInterfaces[0]`.
- A `POST` to any path is one JSON-RPC call. A call without
  `A2A-Version: 1.0` gets error `-32009`.
- `SendStreamingMessage` plays the next turn and answers `text/event-stream`.
  Each event is `data: {"jsonrpc":"2.0","id":<request id>,"result":<StreamResponse>}`
  and the result holds exactly one of `task`, `statusUpdate`,
  `artifactUpdate`, or `message`. A message without `taskId` starts a new task
  (`task-1`, `task-2`, …) in its `contextId`, or in a new `context-<n>`. A
  message whose `taskId` names a task that is not in a terminal state
  continues that task. An unknown `taskId` gets `-32001`, and a task in a
  terminal state gets `UnsupportedOperationError` (`-32004`). Neither takes a
  turn. A message past the last turn completes its task at
  once.
- `SubscribeToTask` streams the task as it is now, then the events that wait
  after a `close`. A held task that is not settled stays open for
  `CancelTask`. Any other task gives its snapshot and the stream ends.
- `GetTask` gives the task as it is now.
- `CancelTask` ends the task with `TASK_STATE_CANCELED`, sends that status on
  the live stream, ends it, and gives the task. A task in a terminal state gets
  `-32002`. An unknown task gets `-32001`, for every task method.
- Any other method gets `-32601`.

`GetTask`, `CancelTask` and `SubscribeToTask` take `{"id": "<task id>"}`, or
`{"name": "tasks/<task id>"}`.

```text
Turn {
  holds?: string,     // the text parts of the message must hold this text
  events: Event[],
}

Event = {"task":     {state, text?}}                    // a whole Task
      | {"status":   {state, text?, data?}}             // a statusUpdate
      | {"artifact": {artifact_id?, name?, text?, data?, append?, last_chunk?}}
      | {"message":  {text?, data?}}                     // an agent Message
      | {"raw":      <StreamResponse>}                   // sent as it is
      | "close"      // end the stream; the rest waits for SubscribeToTask
      | "hold"       // keep the stream open until CancelTask
```

`state` is one of `TASK_STATE_SUBMITTED`, `TASK_STATE_WORKING`,
`TASK_STATE_COMPLETED`, `TASK_STATE_FAILED`, `TASK_STATE_CANCELED`,
`TASK_STATE_INPUT_REQUIRED`, `TASK_STATE_REJECTED`, `TASK_STATE_AUTH_REQUIRED`.
`text` becomes a `{"text"}` part and `data` a `{"data", "mediaType":
"application/json"}` part of the status message, the artifact, or the message.
The mock fills `taskId` and `contextId`. An artifact without `artifact_id` gets
a new id; `append` adds its parts to the artifact with the same id.

```json
{
  "version": 1,
  "card": { "name": "Mock", "supportedInterfaces": [{ "url": "{base_url}/", "protocolBinding": "JSONRPC", "protocolVersion": "1.0" }] },
  "turns": [
    { "events": [
      { "task": { "state": "TASK_STATE_SUBMITTED" } },
      { "status": { "state": "TASK_STATE_INPUT_REQUIRED", "text": "Which database?" } }
    ] },
    { "holds": "PostgreSQL", "events": [
      { "artifact": { "name": "result", "data": { "outcome": "completed" } } },
      { "status": { "state": "TASK_STATE_COMPLETED" } }
    ] }
  ]
}
```

An interrupt is a `CancelTask` of the held task, then a new
`SendStreamingMessage` with no `taskId`, the same `contextId`, the cancelled
task in `referenceTaskIds`, and the steering text in a text part. The turn
after the held one gives `holds` for that text.

A message that does not hold the text of its turn gets error `-32600` and is a
failure (`unexpected_request`, the turn index). When stdin closes while a
`hold` stream still waits for `CancelTask`, or while the next turn has a
`holds` text that did not arrive, the run fails with `client_closed`.

### Examples

- `scenarios/protocol/acp-permission.json` — `acp-stdio`.
- `scenarios/protocol/acp-websocket.json` — `acp-websocket`, with a bearer.
- `scenarios/protocol/acp-http.json` — `acp-http`.
- `scenarios/protocol/a2a-input-required.json` — `a2a`, a task that asks for
  input and completes after the answer.

## Using it from a harness or a container

Putting the executable where a system under test will look for it is the calling
harness's responsibility — this crate builds a binary and documents its path,
and does nothing else about placement.

The binary is self-contained apart from the platform's C runtime, so the usual
approaches all work:

- **Direct launch** — spawn the path above with the tool arguments after `--`.
- **PATH injection** — symlink or copy it into a directory placed ahead of the
  real tool on `PATH`, under the name the system under test invokes (`claude`,
  `codex`). Note that the mock still requires its own `--tool` and `--scenario`
  options, so this only works where the harness controls the argument vector; a
  wrapper script that prepends them is the usual shape.
- **Container** — mount or `COPY` the built binary in, along with the scenario
  file. Build for the container's target first (`cargo build --release --target
  x86_64-unknown-linux-musl`) when the container's libc differs from the host's.

The scenario path is read-only input and may live anywhere the process can read.

## Adding a tool

Add one adapter and register it in `src/adapter.rs`:

```rust
static OPENCODE: HeadlessTokenAdapter = HeadlessTokenAdapter::new("opencode", "--headless");

pub static REGISTRY: &[&(dyn ToolAdapter + 'static)] = &[&CLAUDE, &CODEX, &OPENCODE];
```

An adapter whose validation is not "one token must be present" implements
`ToolAdapter` directly. Nothing else changes: option parsing, scenario loading,
expectation matching, response emission, exit-code classification and the
failure record are all shared and know nothing about any particular tool, and
the scenario document carries no tool-specific field, so one scenario file
drives every registered adapter.
