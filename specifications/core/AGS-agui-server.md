# AG-UI server

**Spec code:** `AGS`
**HLD:** none

## Intent
A development endpoint that lets a program outside the application talk to the agents over AG-UI 1.0, with the text as the model writes it. It exists to **test the agents**: a developer or a coding agent sends a message from a command line and reads the answer, the tool calls, and the tokens. The default agent has one conversation that never ends, a memory, and work that it starts itself, so the endpoint reaches that conversation and that work, and not only new discussions. It is off unless a start option turns it on. Out of scope: a user interface on this endpoint, the press of a button of a panel, access from another computer, tools of the client, and signals of real runs of the Factory (`MNT-maintainer.md`).

## Functional requirements

### Start and access
1. **AGS-FR-AQXY** The endpoint starts only where the program is started with `--agui-server <address>`. The desktop application and the `serve` command of the environment service take the option. The address rules are those of `APS-acp-server.md` APS-FR-DSDP. No setting, no command, and no environment variable starts it.
2. **AGS-FR-VSWM** The endpoint and the ACP server can run in one process. Each one has an address, a token, and an address file of its own.
3. **AGS-FR-EASV** Each start makes a new random token of 32 bytes. A request with no `Authorization: Bearer` header of that token is answered 401. The comparison takes constant time. A request with an `Origin` header is answered 403.
4. **AGS-FR-NLTB** The endpoint writes its URL and its token to `agui-server.json` in `app_data_dir()`, which only the user can read, and removes the file when it ends or the application exits. No log record holds the token.

### Transport
5. **AGS-FR-AODC** `POST /agui` takes one `RunAgentInput` of AG-UI 1.0 and answers with a stream of server-sent events, `text/event-stream`. One request is one **run**. The stream closes after the end of the run.
6. **AGS-FR-VRZA** Another path is answered 404, and another method 405. A body above 16 MiB is answered 413. A body that is no JSON, that has a known field of a wrong type, or that has nothing to start a run with is answered 400 with the reason. No such request adds a comment.
7. **AGS-FR-JKEC** A field that the endpoint does not know is ignored. A client of each version 1.x, and one that names no version, is served. A client of another major version is answered 400. `RUN_STARTED` declares the version 1.0.
8. **AGS-FR-JVPO** The endpoint holds at most 8 connections. A connection that does not complete its request in 10 seconds is closed.
9. **AGS-FR-VKKQ** After `RUN_STARTED`, each failure is `RUN_ERROR` with the typed failure code as its `code`. No text of a provider is in it.

### Threads
10. **AGS-FR-AUJY** The thread `gerald` is the Dashboard conversation of the project (per `FDS-factory-discussions.md` FDS-FR-ZIGT). It is the same conversation for each client, for the author in the application, and after each restart.
11. **AGS-FR-FEZP** A thread with the id of a discussion continues that discussion. Each other thread starts a new discussion with its first message, and the endpoint keeps the pair until the process ends. Such a thread keeps one discussion for each surface.
12. **AGS-FR-NFDQ** The field `state` of the input can hold `project`, `surface`, and `live`. `project` is the absolute path of the project, on the terms of `APS-acp-server.md` APS-FR-LIDD. Where it is absent, the one open project is used. Where none or more than one is open, the answer is 400.
13. **AGS-FR-RSBW** `surface` has the values of `APS-acp-server.md` APS-FR-URSX, and selects where a thread of AGS-FR-FEZP opens its discussion. The default is `project`. An unknown value is answered 400. The thread `gerald` and the thread of an existing discussion ignore it.

### Messages
14. **AGS-FR-XMBZ** The last message of the input is the new message, and it must be one of the user with text. It becomes one comment of the author with the routing of `APS-acp-server.md` APS-FR-YYHD. The earlier messages of the input are ignored.
    - *Why:* the discussion is the record, so a test uses the same history, replay, and memory as the application.
15. **AGS-FR-DZHF** Where the input has `resume`, the payloads of its resolved entries become the new message, and `messages` gives none. A payload that is no text is written as JSON. With no resolved entry, the answer is 400.
16. **AGS-FR-SYSJ** A message while a turn of the discussion runs becomes a steering message of that turn (per `AGC-agent-conversations.md` AGC-FR-ISKZ). Each run of the discussion ends when no turn of it runs any more.
17. **AGS-FR-OKXZ** A message has the authority of a comment that the author typed, and no more. The endpoint accepts no proposal, gives no approval, and starts no run of the Factory.

### The stream
18. **AGS-FR-IWYH** `RUN_STARTED` and `RUN_FINISHED` carry the `threadId` and the `runId` of the input. After the start, a `CUSTOM` event `synthesis.discussion` gives the id of the discussion.
18. **AGS-FR-PDUM** A run sends no comment that stood in the discussion before it. `history` gives the comments of the Dashboard conversation (AGS-FR-GTBB).
19. **AGS-FR-WKKJ** The preview of each turn (per `../ai/LVT-live-text.md`) is sent as text messages, each with the name of its agent. A run that joins a turn after its start sends no preview of that turn.
20. **AGS-FR-GVTZ** At the end of a turn, the visible text of each stored comment is compared with the last text of the preview. Where they differ, or where a batch of the preview is missing, the preview is set aside and the stored text is sent as one message.
21. **AGS-FR-BJMH** Text that is set aside leaves the conversation with a `MESSAGES_SNAPSHOT` that holds the messages of the input and each message of the run that stays.
    - *Why:* a snapshot replaces the whole conversation of a client, so an empty one would erase it.
22. **AGS-FR-TOKJ** With `live` false in `state`, the run sends no preview, and each stored comment is one message.
    - *Why:* a client that adds up all text of a run also counts text that was set aside.
23. **AGS-FR-KYVA** Each tool call of a turn is sent with its name, its key input as `{"input": …}` in its arguments, and `done` or `failed` as its result. The arguments and the result of a tool are not sent.
23. **AGS-FR-VINC** After each comment that carries an agent surface (per `AUI-agent-ui-surfaces.md` AUI-FR-QRCX), the run sends the surface as one `ACTIVITY_SNAPSHOT` with the surface id as its `messageId`. Its `activityType` is `a2ui-surface`, and its `content` holds the message log of the record as `a2ui_operations` and the state of the record.
   - *Why:* AG-UI states no rule for A2UI, and this is the form that other programs of both protocols use.
23. **AGS-FR-ZXCG** Each `MESSAGES_SNAPSHOT`, that of `history` (AGS-FR-GTBB) included, holds the surface of a comment as an `activity` message directly after that comment. A surface whose record does not read is left out.
24. **AGS-FR-THFK** A turn that waits for the author ends the run with the outcome `interrupt`. A panel that asks nothing does not wait (per `AUI-agent-ui-surfaces.md` AUI-FR-RCFW). The message of the interrupt is the text of `APS-acp-server.md` APS-FR-QVWX for a question set or a proposal. Where the question is a comment of the agent, its message is the text of that comment. Its answer is a text.
25. **AGS-FR-OKNG** A run whose turns were cancelled ends with the outcome `cancelled`. Where one turn failed, the run ends with `RUN_ERROR`.
26. **AGS-FR-VFYD** `RUN_FINISHED` carries `usage`: one entry for each answer of the run whose tokens are known, with the input tokens, the part that the provider cache served, and the output tokens.
27. **AGS-FR-FEKC** Each event is valid against the JSON schema of AG-UI 1.0.
28. **AGS-FR-YIZT** The end of the connection cancels the turns that the message of this run started, and stops the dream that it started. A turn that ran before, and one that no client asked for, goes on.

### Work with no message
29. **AGS-FR-FNGI** `forwardedProps.synthesis.start` starts a run with no message, on the thread `gerald` alone. Its values are `history`, `watch`, `event`, and `dream`. Another value, another thread, or a `start` beside `resume` is answered 400. The messages of the input are then ignored.
30. **AGS-FR-GTBB** `history` sends one `MESSAGES_SNAPSHOT` with the newest 50 comments of the conversation as a surface shows them, each with its id and the name of its agent. The opening line of the conversation is left out. No model works.
31. **AGS-FR-QDVT** `watch` waits for the next turn of the conversation, or takes the one that runs, sends it as each other turn, and ends when no turn of it runs any more. An event with nothing to do (per `MNT-maintainer.md` MNT-FR-OLPG) also ends it. It has no time limit.
32. **AGS-FR-NDVT** `event` takes the `text` beside `start`, of 1 to 2,000 characters, and sends a test event (per `MNT-maintainer.md` MNT-FR-XHNT). It sends the turn that the event starts.
33. **AGS-FR-RQZE** Where an event has nothing to do, a `CUSTOM` event `synthesis.quiet` gives the reason, and the run ends well.
34. **AGS-FR-ZXLT** `dream` asks for a dream (per `DRM-dreaming.md` DRM-FR-SUQD), sends each tool call of it as AGS-FR-KYVA, and at its end sends a `CUSTOM` event `synthesis.dream` with the dream and its changes. A dream that was stopped ends the run with `cancelled`, and one that failed with `RUN_ERROR` and the code `dream_failed`.
35. **AGS-FR-DIJI** A start that is refused ends the run with `RUN_ERROR` and the code of the refusal.

### Logs
36. **AGS-FR-UIEP** The endpoint logs its start with its address, each run with its kind and its outcome, and each refused request with its status. It logs that it ignored `tools` or `context` of a client. No record holds a text of a message, of an answer, or of an event.

## Contract surface

```
synthesis --agui-server 127.0.0.1:0
synthesis-host serve --agui-server 127.0.0.1:0

agui-server.json { url, token, pid }       // in app_data_dir()

POST /agui     RunAgentInput
  state           { project?, surface?, live? }
  forwardedProps  { synthesis: { start: "history" | "watch" | "event" | "dream", text? } }

CUSTOM synthesis.discussion { id }
CUSTOM synthesis.quiet      { reason }
CUSTOM synthesis.dream      Dream          // of `DRM-dreaming.md`

ACTIVITY_SNAPSHOT { messageId, activityType: "a2ui-surface", content, replace: true }
  content         { a2ui_operations: A2uiMessage[], state: "open" | "submitted" }   // of `AUI-agent-ui-surfaces.md`
```

The module registers no Tauri command. The folder `tools/agent-test/` holds a script that runs a scratch environment service for tests, and the skill `test-agent` of the repository tells a coding agent how to use both with `actl`.

## Non-functional requirements
- With no start option, the module opens no socket, starts no thread, and writes no file.
- A slow client does not slow a turn.
