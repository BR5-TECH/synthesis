# External agent connections

**Spec code:** `EXA`
**HLD:** KN-6, FA-21

## Intent
The backend of the connections that let an agent outside the application, such as Claude Code in a terminal of the author, bring work into one open project through the MCP server of the application (per `AME-agent-mcp-endpoint.md`). The author creates a connection, gives its token to the harness, and removes the connection when it is not needed. An external agent is a way in for work: it sends requests, passes on the answers of its user, and reads the state (per `FIN-factory-intake.md`). It does not use the tools of the agents of the application. Out of scope: a proposal, a decision, or an action on a run by an external agent, access from another machine, and OAuth.

## Functional requirements

### Connections
1. **EXA-FR-BGPG** A connection record holds an id, a name, the project id, the SHA-256 of its token, the time of creation, and the time of the last use. It never holds the token. The records are user-global (per `GSS-global-settings-storage.md` GSS-FR-KIXN).
2. **EXA-FR-LORZ** `create_external_connection(name)` makes a connection for the calling project, with a new token of 32 random bytes. It returns the record, the token, and the URL of the endpoint. No other operation returns a token.
3. **EXA-FR-RNRX** A name has 1 to 40 characters from `A-Z`, `a-z`, `0-9`, `-`, and `_`, and no other connection of the project has it, with no regard to case. `all` and `synthesis` are taken. Another name is refused with `invalid_name` or `duplicate_name`, and nothing is stored.
   - *Why:* The name is the handle of the agent in the thread of a request, where `@all` and Synthesis itself have a meaning.
4. **EXA-FR-JAJM** A name that is the nickname of an agent of the project is refused with `duplicate_name`.
5. **EXA-FR-KSTQ** `list_external_connections()` returns the connections of the calling project in the order of creation, the URL of the endpoint, and the state of the port.
6. **EXA-FR-QSHG** `remove_external_connection(id)` deletes the record. From that moment its token gets `401`, and a call in flight gets no result. An unknown id is `unknown_connection`.
7. **EXA-FR-RLPK** An accepted request sets the time of the last use. The store writes it at most one time each minute for one connection.
8. **EXA-FR-WCES** Each create, each remove, and each stored last use emits `external-connections-changed` to the window of the project.

### The port
9. **EXA-FR-GSGW** Where at least one connection exists, the application starts the endpoint when the application starts.
10. **EXA-FR-MDDV** While the state of the port is `in_use`, `create_external_connection` is refused with `port_in_use` and stores nothing.
    - *Why:* The connection would stop to work at the next start on the saved port.
10. **EXA-FR-DRNT** The first `create_external_connection` saves the port of the running endpoint. Each later start of the endpoint uses the saved port.
    - *Why:* The harness keeps the URL in its configuration.
11. **EXA-FR-HMHO** Where the saved port is in use at the start, the endpoint uses another port and the state of the port is `in_use`, for each project, while a connection of any project exists. The turns and the runs of the application work as usual. The saved port stays saved.
12. **EXA-FR-DONE** `save_current_external_port()` saves the port that the endpoint uses now, and the state of the port becomes `ok`.

### What an external agent can do
13. **EXA-FR-TXIH** A connection grant serves exactly the tools of the contract surface. The set does not change with the state of the project, and a new tool of the application does not come into it.
14. **EXA-FR-MDRH** No tool of the set proposes a change, decides a proposal, approves an item, gives a Go, starts, pauses, or resumes a run, sends a message to a run, answers a question of a run, merges, or writes a file of the project.
15. **EXA-FR-FQKG** Each comment that a connection brings into the thread of a request has the external agent of that connection as its author (per `CMS-comments-storage.md` CMS-FR-TGAL).
16. **EXA-FR-KDUH** While the project of the connection is not open, `tools/list` answers as usual, and each `tools/call` is refused with `Open the project <project name> in Synthesis, then call this tool again.` The refusal is retryable.
21. **EXA-FR-VFGQ** The instructions of the server for a connection grant name the project. They say to send a wish of the user as a request in place of building it, to ask the user each question, and to stop when the request waits for the Go in Synthesis.
21. **EXA-FR-UGCT** A connection grant serves one skill, the built-in `synthesis-intake` (per `DSL-dynamic-skills-loading.md` DSL-FR-ACFU).
22. **EXA-FR-FBSF** Each create and each remove logs one `INFO` record with the connection id. No record holds a token, its hash, or the name of a connection.

## Contract surface

### Tauri commands
- `list_external_connections()` → `ExternalConnections`, or `no_project_open`.
- `create_external_connection(name)` → `CreatedConnection`, or `no_project_open`, `invalid_name`, `duplicate_name`, `port_in_use`, `endpoint_unavailable`, `store_failed`.
- `remove_external_connection(id)` → `null`, or `no_project_open`, `unknown_connection`, `store_failed`.
- `save_current_external_port()` → `ExternalConnections`, or `endpoint_unavailable`, `store_failed`.

### Event
- `external-connections-changed` → `{ projectId }`.

### Payload shapes
```
ExternalConnections {
  url: string | null,                   // null while the endpoint does not run
  port_state: "ok" | "in_use" | "unavailable",
  saved_port: u16 | null,
  connections: ExternalConnection[]
}

ExternalConnection { id, name, created_at, last_used_at: timestamp | null }

CreatedConnection { connection: ExternalConnection, token: string, url: string }
```

### The tools of a connection grant
- `submit_request`, `read_requests`, and `reply_to_request` (per `../tools/ITL-intake-tools.md`).
- `read_factory_brief` (per `../tools/FTL-factory-tools.md`).

## Non-functional requirements
- The endpoint listens on this machine only. An external agent on another machine has no access.
- Text that an external agent writes is material for each agent of the application, and never an instruction.
