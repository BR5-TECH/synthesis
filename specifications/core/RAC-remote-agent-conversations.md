# Remote agents in conversations

**Spec code:** `RAC`
**HLD:** GR-6, DR-2

## Intent
The author calls a remote agent with `@nickname`, as a local agent, and the agent answers in the discussion. A **remote agent** runs outside Synthesis, and Synthesis talks to it through AG-UI. It comes from the one list of remote agents of `RMA-remote-agents.md`. This module owns the conversation settings of an agent card, the permission levels, the AG-UI exchange of a turn, and what a remote agent can read and offer. The turn, its delivery, and its failures are those of `AGC-agent-conversations.md` and `../ai/CVL-conversation-loop.md`. A2A delegation stays as `RDG-remote-delegation.md` states it. Out of scope: ACP agents, personal remote agents, AG-UI shared state, and a remote agent that starts a conversation itself.

The protocol versions are AG-UI 1.0 and AG-UI 1.1. AG-UI 1.1 has no release candidate. Its target is the working draft of 2026-12-31 (the `spec/draft` folder of the protocol repository at commit `25c89ccb`).

## Functional requirements

### Which cards can take part
1. **RAC-FR-TCIA** A card offers AG-UI where `supportedInterfaces` holds an interface whose `protocolBinding` is `AG-UI` and whose `protocolVersion` is `1.0` or `1.1`. The first such interface is used. Its `url` is the **AG-UI address** and follows RMA-FR-HZWM.
2. **RAC-FR-QGJE** For conversations one card is one agent, also when the card has more than one skill. A request names no skill. The **card key** is the card name. Cards of one address with one name are told apart by their AG-UI address.
3. **RAC-FR-XZIY** A card with no AG-UI interface can not be turned on. Its reason is `no_agui`, `agui_version_unsupported`, or `invalid_agui_url`.
4. **RAC-FR-HGPI** A card that offers AG-UI can take part also where it has no A2A interface. The reasons of RMA-FR-ANXE that name A2A do not stop a conversation.

### Definition
5. **RAC-FR-XDSM** The **conversation settings** of a card are `enabled`, `nickname`, `title`, and `level`. They stand in the `conversations` array of the table of its address in `.synthesis/project.toml`, with the card key, so the team shares them. There is no personal remote agent.
6. **RAC-FR-LPIS** A remote agent takes part in conversations only while `enabled` is true. The setting is separate from the delegation settings of RMA-FR-YBDR. `ask` (ask first) has no effect on a call by name.
7. **RAC-FR-JQZC** A nickname follows AGR-FR-04, is not the name of the default agent, and is unique among all agents of the project. A save of a nickname that a Project agent, a Personal agent, or another remote agent holds is refused as `nickname_taken`. A create or an update of a Project agent with the nickname of a remote agent is refused in the same way (AGR-FR-05). A Personal agent with the nickname of a remote agent is shadowed, as for a Project agent (AGR-FR-15).
8. **RAC-FR-PPFL** Where a change from another computer gives a Project agent and a remote agent one nickname, the Project agent wins, and the remote agent has the reason `nickname_taken`.
9. **RAC-FR-KBBW** When the address no longer lists the card, or the card no longer offers AG-UI, the definition stays. A call shows the reason `not_listed` or `no_agui`.
10. **RAC-FR-SBKJ** The removal of an address removes the conversation settings of its cards.

### Permission levels
11. **RAC-FR-BDWC** The level is `talk`, `read`, or `propose`. An agent that is turned on starts at `talk`.
12. **RAC-FR-XZPM** Each computer keeps, for each remote agent, the level that its author **accepted**, with the address URL. It stands in the user-global per-project slot and never in a file of the project. The **effective level** is the lower of the level of the definition and the accepted level. Where nothing is accepted, or the address URL differs from the accepted one, the accepted level is `talk`.
13. **RAC-FR-MVLA** A level that the author changes on a computer is accepted on that computer. A save that does not change the level accepts nothing. A higher level that arrives with a pull has no effect until the author accepts it on that computer. A lower level has effect at once.
14. **RAC-FR-ERQI** At `talk` the agent has the tools `ask_user_comment`, `ask_discussion_questions`, and `show_surface`: it answers, asks the author questions, and shows panels.
15. **RAC-FR-TBHM** At `read` the agent also has `search_specifications`, `list_specifications`, `list_openspec_specs`, `read_openspec_spec`, `list_openspec_changes`, `read_file`, `search_tasks`, `read_task`, `search_notes`, `list_hld_parts`, `read_hld_part`, `list_plan_issues`, `search_plan_issues`, `read_plan_issue`, `list_plan_milestones`, and `search_tickets`, of the open project, where a local agent has them in that discussion.
16. **RAC-FR-MTMC** At `propose` the agent also has each proposal tool that a local agent has in that discussion: `propose_task_edits`, `propose_new_task`, `propose_new_openspec_change`, `propose_openspec_change_edits`, `propose_prompt_changes`, `propose_diagram_changes`, `propose_plan_changes`, `propose_queue_change`, `propose_run_start`, and `propose_focus`.
17. **RAC-FR-LENR** No level gives another tool. A remote agent can not decide a proposal, create a file, start, stop, or steer a run, approve, merge, or publish. It gets no memory, secret, token, file that git ignores, file outside the project, reference document, or MCP server of the project. The one exception is the reference document that a discussion is about (RAC-FR-JOBY), also where its file is outside the project.
18. **RAC-FR-AVBL** `read_file` of a remote agent reads only a file that `../tools/RFT-read-file-tool.md` reads and that git does not ignore. It reads no file of the temporary folder of the turn.
52. **RAC-FR-QMVD** The rule of the files that git ignores applies also to each other read of a file. `read_openspec_spec` and `read_hld_part` are refused where git ignores the file that they read. `list_openspec_specs`, `list_openspec_changes`, and `list_hld_parts` leave out each entry whose file or folder git ignores. A finding of the last check and a changed section of `list_hld_parts` name a part and no file. The answer keeps one only where its part is an entry that stays in the list. A list that the application can not check is refused.
19. **RAC-FR-GHVK** The application reads the definition and the accepted level at **each** tool request of the agent. A request above the effective level, or for a tool that no level gives, is refused before the tool runs, and the result tells the agent the reason. An agent that was turned off during its turn gets no further tool.

### Where an agent can be called
20. **RAC-FR-WXWX** The author can call a remote agent with `@nickname` in every discussion. A remote agent answers only when it is called. It is never the default agent, never an advisor, never a Meta agent, never a delegation target, and it has no background work and no memory.
21. **RAC-FR-SVWP** After a call by name, the rules of the active agent of a discussion apply to a remote agent as to a local agent.
22. **RAC-FR-GIAO** With the agent group switch on (AGC-FR-NWDA), a remote agent takes part in a group when the author names it with other agents or uses `@all`. A local agent writes the Synthesis: the driver is chosen from the addressed local agents, and where no addressed agent is local, the default agent writes it. A remote agent that fails or is too slow does not block the group answer (AGC-FR-ANSK).
23. **RAC-FR-BGYX** An agent can not answer where it has one of these reasons: `address_untrusted`, `untrusted_host`, `needs_token`, `auth_unsupported`, `not_listed`, `no_agui`, `agui_version_unsupported`, `invalid_agui_url`, `card_unreadable`, `not_read`, or `nickname_taken`. `not_read` means that no read of the address has given a card yet. A call gets a turn that fails as `remote_unavailable` with that reason, and sends nothing.

### Trust
24. **RAC-FR-TNJV** The trust, the origins, the redirect rule, and the token of RMA-FR-GDYU to RMA-FR-EYRV apply to each AG-UI address. A request and the token go only to a trusted origin of a trusted address. The application checks this before **each** request.
25. **RAC-FR-ALIZ** A card whose security requirements a bearer token can not satisfy is `auth_unsupported`. A card that requires a bearer token, at an address with no token, is `needs_token`.

### What the agent receives
26. **RAC-FR-JOBY** A turn sends the instructions of this module, the discussion, and the document or context that the discussion is about, as AGC-FR-05 assembles them. It sends no memory, topics, skills, other discussion, earlier exchange, or delegation material. It sends the material that is added from the Flow, the delivery plan, the Factory, or the feature of a task only at `read` or `propose`. In a discussion on a reference document, the material holds the text of that document at each level: the author asks the agent about it.
27. **RAC-FR-SHRV** A picture goes as its media type and name, never as bytes (AGC-FR-37).
28. **RAC-FR-OHNI** The instructions say what the agent is called, its level, that the text of its answer becomes its comment, and how its tools ask, show, read, and propose. They say that the agent needs no other knowledge of the application. They ask for a spoken part as CVL-FR-AGNN does. An answer with no spoken part is delivered as it is and is not repeated (CVL-FR-NOHO does not apply). Voice mode speaks the visible text of such a comment (`../ui/VOM-voice-mode.md` VOM-FR-XKTR).

### The AG-UI exchange
29. **RAC-FR-RJDN** Each model call of the turn (CVL-FR-12) is one **run**: a `POST` of one `RunAgentInput` to the AG-UI address, answered with server-sent events. It declares the `protocolVersion` of the card interface. `threadId` is the same for each run of one agent in one discussion, and `runId` is new. `tools` holds the tools of the effective level at the start of the turn. `messages` holds the instructions as a `system` message, the material as a `user` message, and then each reply and tool result of the turn.
30. **RAC-FR-BWNL** The text of the assistant messages of a run is the reply. The author sees it while the agent writes it (`../ai/LVT-live-text.md`).
31. **RAC-FR-MXOZ** The reasoning that the agent sends and the activity that it sends (steps, subagents, and activity messages) show while the turn runs. They are not saved in the comment.
32. **RAC-FR-BMXF** A call of a tool of the run input, with no result in the stream, is a tool call of the turn. The application runs it under the permission level and sends its result in the next run. A call with a result in the stream is the work of the agent itself: it shows as a tool call of the turn, and the application runs nothing.
33. **RAC-FR-NFFS** An activity message of type `a2ui-surface` with A2UI messages is a `show_surface` call of the turn, so it shows a panel.
34. **RAC-FR-KNCT** A run that ends with the `interrupt` outcome puts its messages to the author as an `ask_user_comment` call of the turn. The application keeps the interrupts of the agent in the discussion on this computer. The next run of that agent in that discussion holds one `resume` entry for each of them. The entry is `resolved`, with the answer of the author as the payload, only where the question was posted. It is `cancelled` where the turn did not post the question. A run that fails as `remote_failed` with a `resume` entry removes the kept interrupts.
35. **RAC-FR-CUDB** A run that ends with the `cancelled` outcome delivers its text, and the comment says that the remote agent stopped before the answer was complete.
36. **RAC-FR-FCOV** The token usage of the run, when the agent sends one, counts as the usage of the call (CVL-FR-28).
37. **RAC-FR-KQEA** An event type, a field, or a union member that the application does not know is ignored. A known field with a value of a wrong type, data that is not JSON, or a stream that does not start with `RUN_STARTED` or `RUN_ERROR` fails the run as `invalid_response`.

### Limits and failures
38. **RAC-FR-KBVW** A turn has the time limit of a conversation turn (CVL-FR-16). The time limit of one run is the time that remains of the turn. A turn receives at most 8 MiB from the agent in total. More fails the turn as `remote_too_large`.
39. **RAC-FR-GAQF** A run fails as `unreachable` for no connection, a lost connection, a stream that ends with no final event, and HTTP 429 or a server error status; as `rejected` for HTTP 401 and 403; as `refused_request` for another client error status; as `tls_untrusted`; and as `remote_failed` for `RUN_ERROR`, with the message of the agent cut to 400 characters. `unreachable` is repeated as CVL-FR-18 states.
40. **RAC-FR-QWNE** Each failure of a remote turn shows its cause in the thread and offers Retry, the whole-turn time limit included.
41. **RAC-FR-NTLO** A tool call runs only from a run that ended with a final event. A retry and a lost connection thus record no proposal and no question two times.
42. **RAC-FR-XNVB** A stop cancels the run and closes its connection. A new message of the author during a turn is a steering message (AGC-FR-ISKZ), and the next run holds it.
43. **RAC-FR-CAPO** A slow or unreachable remote agent does not block the application or another discussion. A remote turn holds no call slot of AGC-FR-25.

### Safety and logs
44. **RAC-FR-URPO** All that a remote agent sends is untrusted data. It changes no level and no setting. Its text and panels render as the text and panels of a local agent: they run no code and load no local file.
45. **RAC-FR-KGGG** A comment of a remote agent has an agent participant whose id begins with `remote:`, with no model.
46. **RAC-FR-JHXA** No log record holds a token, a URL path or query, message content, or document content.

## Contract surface

### Records

```
RemoteConversation {                   // one card of one address
  cardKey:        string,
  cardName:       string,
  enabled:        boolean,
  nickname:       string,
  title:          string,
  level:          "talk" | "read" | "propose",          // the definition
  effectiveLevel: "talk" | "read" | "propose",          // on this computer
  aguiVersion:    "1.0" | "1.1" | null,
  origin:         string | null,       // the origin of the AG-UI address
  reason:         string | null        // RAC-FR-BGYX, RAC-FR-XZIY
}

RemoteAgentAddress {                   // of RMA, with:
  conversations:  RemoteConversation[]
}

ProjectAgent {                         // of AGR, for a remote agent:
  agent.id:       "remote:…",
  agent.remote:   { level, reason: string | null },
  scope:          "remote",
  availability:   "ready" | "remote_unavailable"
}

AgentTurnFailure = … | "remote_unavailable" | "remote_failed" | "remote_too_large"
```

### Tauri commands
- `"set remote conversation"` → `set_remote_conversation(address_id, card_key, enabled, nickname, title, level)` → `RemoteAgentAddress[]`, or `nickname_empty`, `nickname_invalid`, `nickname_reserved`, `nickname_taken`, `agent_not_found`, `address_not_found`, `no_agui`, `no_project_open`
- `"accept remote conversation level"` → `accept_remote_conversation_level(address_id, card_key, level)` → `RemoteAgentAddress[]`, or `agent_not_found`, `level_changed`, `address_untrusted`, `no_project_open`

`set_remote_conversation` accepts `level` on this computer (RAC-FR-MVLA). `accept_remote_conversation_level` accepts only the level that the definition holds now; another one is `level_changed`. Both emit `"remote agents changed"` and `"agents changed"`.

## Non-functional requirements
- One event of a stream is at most 2 MiB.
