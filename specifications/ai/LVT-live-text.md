# Live text

**Spec code:** `LVT`
**HLD:** FA-14, DR-3

## Intent
The author sees an answer while the model writes it. A turn can work for a minute, and an answer that appears only at its end looks the same as a turn that hangs. The text that is shown is only a view of the work: the answer of record stays the comment that the turn stores at its end, with the same rules as before. The stream follows AG-UI, an open protocol for agents and their user interfaces, so that no private format has to be invented. The work of the loop itself stands in `CVL-conversation-loop.md`. Out of scope: the AG-UI endpoint over HTTP (`../core/AGS-agui-server.md`), and speech that starts before the answer ends.

## Functional requirements

### What is shown
1. **LVT-FR-QDEJ** While the model writes the answer of a turn, the backend sends the text as it comes. The text is a **preview**: the stored comment replaces it, and only that comment is kept, quoted, spoken, or searched.
2. **LVT-FR-ZHLL** A turn that answers with a comment has a preview, on every surface. A sub-agent, an advisor, a compaction, a call of the background model, and a call that is bound to an open speech have none.
    - *Why:* their text goes to no reader, or the turn holds it back.
3. **LVT-FR-CFLE** The preview holds what the stored comment will show: no `<spoken>` part, no topic tag, no field of one that stands as a tag of its own (per `../core/TPL-conversation-topics.md` TPL-FR-FQML), and no citation marker. A piece of text that can be the start of a tag waits until the next text shows what it is.
4. **LVT-FR-EYUC** Text that the turn sets aside leaves the preview: the text of a call that is tried again, the text beside a tool call, the text before a steering message, and a reply with a broken diagram (per `CVL-conversation-loop.md` CVL-FR-KGDP).
5. **LVT-FR-URRF** The backend sends text at most one time in 80 ms for each turn. The rest goes at the end of the call.
    - *Why:* a remote environment sends each event through the same connection as its commands.

### The protocol
6. **LVT-FR-QTHD** The preview is a stream of AG-UI 1.0 events. One turn is one **run** with a thread of its own. The events are `RUN_STARTED` with `protocolVersion` 1.0, `TEXT_MESSAGE_START`, `TEXT_MESSAGE_CONTENT`, `TEXT_MESSAGE_END`, `TOOL_CALL_START`, `TOOL_CALL_END`, `TOOL_CALL_RESULT`, `MESSAGES_SNAPSHOT`, `RUN_FINISHED`, and `RUN_ERROR`.
    - *Why:* a known protocol makes the stream readable for another client later.
7. **LVT-FR-NTMI** Each event is valid against the JSON schema of AG-UI 1.0. A copy of that schema is in the tests.
8. **LVT-FR-EBJJ** Each model call that gives text is one message with an id of its own. When its text is set aside, the message is closed first, and then a `MESSAGES_SNAPSHOT` with no message follows.
8. **LVT-FR-XXBK** Each tool call of the turn gets its `TOOL_CALL_RESULT` when the tools of that reply ended. Its content is empty. No arguments and no result of a tool are in the stream.
    - *Why:* AG-UI reads a tool call with no result as one that the reader must run.
9. **LVT-FR-ORKF** A turn that ends well sends `RUN_FINISHED`, and a turn that was stopped sends it with the outcome `cancelled`. A turn that failed sends `RUN_ERROR` with the failure as its `code`. No text of a provider is in it.
10. **LVT-FR-STNQ** The transport is the event channel of the application. Each batch carries the turn, the discussion, and a **number** that starts at 0 and grows by 1. A reader that misses a number, or that starts after 0, shows no preview for the rest of that run.
    - *Why:* AG-UI asks a transport for a complete order, and a preview with a hole in it is wrong text.

### Providers
11. **LVT-FR-NVWR** Where a turn has a preview, the call to the provider is a streamed call. The reply that the loop gets is the same as that of a call that is not streamed: its text, its tool calls, its thinking, its identifiers, its tokens, and its cost.
12. **LVT-FR-PLBB** Where a provider refuses or breaks a streamed call for a reason of the stream, the same attempt is made again with no stream, inside the time of the attempt. The model then gets no streamed call for one hour. A refused key, a limit, and a failure of the server are no such reason.
13. **LVT-FR-ZZDH** Where a gateway answers a streamed Chat Completions call with one whole reply in JSON, the application reads that reply. It makes no second call, and the preview gets the text at once.
    - *Why:* the gateway made the reply and counts it, so a second call costs two times.
14. **LVT-FR-TMRC** A call to the Responses route of a Custom gateway is never streamed.
    - *Why:* the application repairs the replies of that route, and it repairs whole replies alone.
15. **LVT-FR-WBFL** Each run logs its count of batches and characters and how it ended, through `LGC-logging.md`. No record holds a text.

### Remote agents
1. **LVT-FR-CYTT** The preview of a turn of a remote agent also holds its reasoning, as `REASONING_MESSAGE_START`, `REASONING_MESSAGE_CONTENT`, and `REASONING_MESSAGE_END`, and its activity, as `ACTIVITY_SNAPSHOT` with `activityType` `remote-activity` and `content` `{ "text": string }` (RAC-FR-MXOZ). One piece of activity is at most 200 characters.

## Contract surface
### Events
- `"agent live text"` — payload `LiveBatch`. Read by `../ui/CTA-comment-agent-turns.md` and `../core/AGS-agui-server.md`.

```
LiveBatch {
  turn_id, discussion_id,
  number,            // 0, 1, 2, ... for each turn
  events: Event[]    // AG-UI 1.0
}
```

`threadId` is `live:<turn_id>`, and `runId` is the turn id.

## Non-functional requirements
- A reader that shows no preview changes nothing of the turn.
- A slow reader does not slow the turn.
