# ACP server

**Spec code:** `APS`
**HLD:** none

## Intent
A server that lets a program outside the application talk to the default agent over the Agent Client Protocol (ACP). It exists to **test the agent**: a developer or a coding agent sends a prompt from a command line, reads the tool calls and the answer, and compares the behaviour of two builds. The server adds no new way to work with the agent. A session is a discussion, a prompt is a comment of the author, and the answer is the comment that a turn delivers. It is off unless a start option turns it on. Out of scope: a server for an editor of the author, access from another computer, the text while the model writes it (`AGS-agui-server.md`), and the ACP client that runs implementation agents (`../tools/EAP-execute-acp-agent.md`).

## Functional requirements

### Start and access
1. **APS-FR-AFDS** The server starts only where the program is started with `--acp-server <address>`. The desktop application and the `serve` command of the environment service take the option. No setting, no command, and no environment variable starts it.
2. **APS-FR-DSDP** The address is an IP address of the loopback range with a port, and port 0 selects a free one. Any other address ends the start with a message that names the reason.
3. **APS-FR-QFCM** Each start makes a new random token of 32 bytes. An upgrade with no `Authorization: Bearer` header of that token is answered 401. The comparison takes constant time. A connection that does not complete the upgrade in 10 seconds is closed.
4. **APS-FR-SHMP** An upgrade with an `Origin` header is answered 403.
    - *Why:* a web page in a browser can open a WebSocket to a loopback address, and a browser always sends this header.
5. **APS-FR-ALWO** The server writes its URL and its token to `acp-server.json` in `app_data_dir()`, which only the user can read, and removes the file when it ends or the application exits. No log record holds the token.
6. **APS-FR-HDHT** The option `--acp-memory <sqlite|in_memory|off>` selects the memory adapter of the process (per `MEM-agent-memory.md` MEM-FR-BHBA). It is refused where both `--acp-server` and `--agui-server` (per `AGS-agui-server.md` AGS-FR-AQXY) are absent. The default is `sqlite`.

### Transport
7. **APS-FR-SLCJ** The server takes a WebSocket upgrade on the path `/acp`. Each other request is answered 404. The answer to the upgrade has an `Acp-Connection-Id` header with a new id.
8. **APS-FR-UXES** Each text frame holds one JSON-RPC 2.0 message. A binary frame is ignored. A JSON array is answered with the error `-32600` and a null id, and text that is no JSON with `-32700`.
9. **APS-FR-ZVJY** A message has at most 16 MiB. The server holds at most 8 connections.
10. **APS-FR-KSTL** The end of a connection ends its live turns as a cancel does, and removes no discussion.

### Versions
11. **APS-FR-XUSG** `initialize` selects the highest version that the server has and that is not above the requested one. The versions are 1 and 2. A requested version below 1 is answered with the error `-32022`, whose data names the requested and the supported versions. A version that is absent or no integer is answered `-32602`.
12. **APS-FR-XYZX** A request before a successful `initialize` is answered `-32600`, and a notification is ignored.
13. **APS-FR-WFGW** Both versions are encodings of the same internal session events. No rule of a session stands in an encoder.
14. **APS-FR-MFJU** On version 1 the server answers `initialize`, `session/new`, `session/load`, `session/list`, `session/resume`, `session/prompt`, `session/set_config_option`, and `session/close`, and takes the notification `session/cancel`. The answer to `session/prompt` comes when the turn ends, with its stop reason.
15. **APS-FR-ULTF** On version 2 the server has the same methods without `session/load`. The answer to `session/prompt` gives the id of the inserted message. The progress comes as `state_update`: `running` when a turn starts, and `idle` with the stop reason when no turn of the session runs any more.
16. **APS-FR-DAHR** A method that the selected version does not have is answered `-32601`. An unknown session is answered `-32002`.

### Sessions
17. **APS-FR-LIDD** `session/new` opens a session on the project at `cwd`. The service opens that project where it is not open. The desktop application takes a project that is open there, and answers `-32602` with the reason for each other path.
18. **APS-FR-LKLX** A session has the id of its discussion on the `project` target (per `CMS-comments-storage.md` CMS-FR-TIQB). The first prompt of a session opens that discussion.
19. **APS-FR-GXAI** `session/list` lists the discussions of the `project` target of the open projects. A session that another process made can be loaded and resumed. A load gives each comment again, as a message of the user or of the agent.
20. **APS-FR-URSX** Each session has the config option `surface`, with the values `project`, `map`, `floor`, `planning`, and `reconcile`, and `draft:<id>` and `note:<id>` for each open draft and each note. A change of it sends the later prompts to a discussion on that target. The session keeps its id, and keeps one discussion for each surface.
    - *Why:* the agent must know on one surface what the author said on another, and one session can then test that.
20. **APS-FR-DECV** The first prompt to a discussion that existed before gives none of its earlier comments. A load gives them (APS-FR-GXAI).
    - *Why:* the Dashboard conversation never ends, so each new session would get all of it again.
21. **APS-FR-UMGS** The server ignores the MCP servers of `session/new`, and says in its capabilities that it takes none.

### Prompts
22. **APS-FR-YYHD** A prompt becomes one comment of the author, made of its text blocks and of the address of each resource link. It starts a turn of the agents that the text mentions. Where it mentions none, the rules of a comment of the author apply: the agents that the author mentioned last in that discussion, or the default agent (per `../ui/CTA-comment-agent-turns.md` CTA-FR-QNBS, CTA-FR-IXTC), and on a Factory surface the agent of its slot. A block of another type is answered `-32602`, and no comment is made.
23. **APS-FR-MJFX** A prompt while a turn of the session runs becomes a steering message of that turn (per `AGC-agent-conversations.md` AGC-FR-ISKZ). On version 1, both prompts are answered when the turn ends.
24. **APS-FR-GZQB** Each tool call of a turn is sent as a tool call with its id, its name as the title, its key input, a kind, and its state. The arguments and the result of a call are not sent.
25. **APS-FR-QVWX** The comment that a turn delivers is sent as one message of the agent, as a surface shows it: without its spoken part, or with that part alone where the comment has no other text. A question set is sent as numbered text with its options. A proposal is sent as its rationale with the id and the text of each change.
26. **APS-FR-JVSG** The stop reason is `end_turn` for a turn that delivered or that waits for the author, and `cancelled` for one that was cancelled. A turn that failed answers version 1 with the error `-32603`, whose data names the failure code, and version 2 with the stop reason `error`.
27. **APS-FR-MFBM** `session/cancel` cancels each live turn of the session. Where none runs, it does nothing.
28. **APS-FR-LJWZ** A prompt has the authority of a comment that the author typed, and no more. The server gives no approval, starts no run, and calls no operation of the application but those of a discussion.
29. **APS-FR-GHOE** The server logs its start with its address, each connection, each session, each method, and each error code. No record holds the text of a prompt or of an answer.

## Contract surface

```
synthesis --acp-server 127.0.0.1:0 [--acp-memory sqlite|in_memory|off]
synthesis-host serve --acp-server 127.0.0.1:0 [--acp-memory …]

acp-server.json { url, token, pid }       // in app_data_dir()

SessionEvent =                            // what both encoders read
  | user_message   { id, text }
  | turn_started
  | tool_call      { id, name, key_input, state }   // "running" | "done" | "failed"
  | agent_message  { id, agent, text }
  | idle           { outcome, failure? }   // "end_turn" | "cancelled" | "failed"
```

The module registers no Tauri command. The folder `tools/acp-probe/` holds a start script that connects a program with a stdio transport to the server through `websocat`, and a client for version 2.

## Non-functional requirements
- With no start option, the module opens no socket, starts no thread, and writes no file.
- Version 2 of the protocol is a preview of its authors, so its encoder can change with it.
