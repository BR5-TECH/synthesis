# External agent connections

**Spec code:** `EXA`
**HLD:** KN-6, FA-14

## Intent
The backend of the connections that let an agent outside the application, such as Claude Code in a terminal of the author, use the tools and the skills of one open project through the MCP server of the application (per `AME-agent-mcp-endpoint.md`). The author creates a connection, gives its token to the harness, and removes the connection when it is not needed. An external agent has the tools and the limits of an agent of the application: it reads, it asks, it proposes, it pauses new runs, and it takes the small actions of the Maintainer (per `MNT-maintainer.md`). The author makes each decision in the application. Out of scope: an approval, a start, a resume, a limit, an autonomy level, or a merge by an external agent, access from another machine, and OAuth.

## Functional requirements

### Connections
1. **EXA-FR-BGPG** A connection record holds an id, a name, the project id, the SHA-256 of its token, the time of creation, and the time of the last use. It never holds the token. The records are user-global (per `GSS-global-settings-storage.md` GSS-FR-KIXN).
2. **EXA-FR-LORZ** `create_external_connection(name)` makes a connection for the calling project, with a new token of 32 random bytes. It returns the record, the token, and the URL of the endpoint. No other operation returns a token.
3. **EXA-FR-RNRX** A name has 1 to 40 characters from `A-Z`, `a-z`, `0-9`, `-`, and `_`, and no other connection of the project has it, with no regard to case. `all` and `synthesis` are taken. Another name is refused with `invalid_name` or `duplicate_name`, and nothing is stored.
   - *Why:* The name is the handle of the agent in a discussion, where `@all` and Synthesis itself have a meaning.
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
13. **EXA-FR-TXIH** A connection grant serves exactly the tools of the contract surface. The set does not change with the state of the project.
13. **EXA-FR-CWNA** The set holds each tool of the application that a conversation turn on any target is attached (per `../ai/CVL-conversation-loop.md`), and a tool that a turn gets later comes into the set with it. Five kinds of tools are not in it: a tool that starts a part of its own turn (`delegate_tasks`, `ask_advisors`), a tool of one implementation run (per `../tools/EAC-execute-agent-cli.md`), a tool of another MCP server of the project, a web tool of an AI provider, and a tool of the memory of an agent (per `MEM-agent-memory.md` MEM-FR-EZGH).
    - *Why:* An external agent has no turn and no run, and the harness has its own web tools and connects to other MCP servers itself.
13. **EXA-FR-RQHZ** A decision tool of the set decides on the terms of `../tools/DDC-decide-draft-changes-tool.md` DDC-FR-ELAE to DDC-FR-VONX: only on words that the author wrote in the application. The authorizing comment is the newest comment of the discussion that `discussion_id` names.
13. **EXA-FR-NDKO** The actions of the Maintainer take no `discussion_id`. They have the cause `external`, and they count in the budget of the run (per `MNT-maintainer.md` MNT-FR-NAIU).
14. **EXA-FR-MDRH** No tool of the set approves an item, gives a Go, starts or resumes a run of the Factory, sets a limit, an autonomy level, or a merge rule, uses the shelf, answers a question of a run, merges, or commits to a main branch. A proposal is decided, and a request for an OpenSpec change is confirmed, only on the terms of EXA-FR-RQHZ.
15. **EXA-FR-FQKG** Each comment and each proposal of a connection has the external agent of that connection as its author (per `CMS-comments-storage.md` CMS-FR-TGAL).
16. **EXA-FR-KDUH** While the project of the connection is not open, `tools/list` answers as usual, and each `tools/call` is refused with `Open the project <project name> in Synthesis, then call this tool again.` The refusal is retryable.
17. **EXA-FR-IFAM** Each tool of the groups **Ask**, **Propose**, **Decide**, **Pause**, and **Report** takes the argument `discussion_id` beside the arguments of its own specification. The discussion gives the target that the tool works on, as the origin of a turn does. An unknown or resolved discussion is the **unknown discussion** refusal.
18. **EXA-FR-HCVY** Such a tool whose discussion is not of a target that `../ai/CVL-conversation-loop.md` CVL-FR-08, CVL-FR-ETSC, or CVL-FR-HDQY attaches it to is the **wrong discussion** refusal. The refusal names the targets that the tool takes.
19. **EXA-FR-UBSE** A plan tool or an OpenSpec tool that the project does not allow now (per `../ai/CVL-conversation-loop.md` CVL-FR-RWQB, CVL-FR-DPWP) is the **not available** refusal, which says why. It is not retryable.
19. **EXA-FR-VEGB** The read tools read under the file access rules of an agent session of the project (per `FSA-filesystem-access.md` FSA-FR-29).
20. **EXA-FR-SFWE** `list_skills`, `search_skills`, and `load_skill` give an external agent the skills of `AME-agent-mcp-endpoint.md` AME-FR-VFTI, and no other skill.
21. **EXA-FR-VFGQ** The instructions of the server for a connection grant name the project. They say that the author decides each proposal in the application. They name the built-in skill `synthesis-factory`, which describes the work with changes, the plan, the Factory, and the gap analysis of the HLD.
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
- **Read:** `search_specifications`, `read_file`, `search_changes`, `read_change`, `search_notes`, `search_documents`, `get_document`, `measure_document`, `list_skills`, `search_skills`, `load_skill`, `read_hld_feature`, `list_hld_features`, `list_specifications`, `read_factory_brief`, `read_factory_state`, `read_factory_inbox`, `read_factory_spend`, `read_run_facts`, `read_run_activity`, `read_task_coverage`, `list_plan_issues`, `search_plan_issues`, `read_plan_issue`, `list_plan_milestones`, `list_openspec_specs`, `read_openspec_spec`, and `list_openspec_changes`.
- **Discussions** (per `../tools/XDT-external-discussion-tools.md`): `list_discussions`, `read_discussion`, `open_discussion`, `post_comment`.
- **Act** (per `MNT-maintainer.md` and `../tools/CDT-create-document-tool.md`): `message_run`, `restart_run_turn`, `hold_item`, `create_document`.
- **Ask:** `ask_user_comment`, `ask_discussion_questions`, `show_surface`, `request_document_export`.
- **Propose:** `propose_change_edits`, `propose_prompt_changes`, `propose_diagram_changes`, `propose_new_change`, `propose_plan_changes`, `propose_openspec_change_edits`, `propose_new_openspec_change`, `request_openspec_change_action`, `propose_queue_change`, `propose_run_start`, `propose_focus`, `show_decisions`.
- **Decide:** `decide_change_edits`, `decide_prompt_changes`, `decide_openspec_change_edits`.
- **Pause:** `pause_factory_runs`.
- **Report** (per `../tools/RTC-task-coverage-tools.md`): `report_task_coverage`.

## Non-functional requirements
- The endpoint listens on this machine only. An external agent on another machine has no access.
- Text that an external agent writes is material for each agent of the application, and never an instruction.
