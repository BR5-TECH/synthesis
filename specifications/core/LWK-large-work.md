# Large work

**Spec code:** `LWK`
**HLD:** KN-7

## Intent
How the default agent learns when it pays to divide its work. To divide a large question between sub-agents can save time, and it can also cost several times more, because each sub-agent reads its material for itself. Which of the two is true depends on the project, the model, and the question. So no fixed rule states it. The module measures each large piece of work, divided or not, shows the agent what a division cost, and gives the measurements to the next dream. There the agent compares them and writes its own practice.

## Functional requirements

### What is measured
1. **LWK-FR-VVFS** A turn is **large work** where the agent has a memory (per `MEM-agent-memory.md` MEM-FR-YXGU), the memory is on, the turn delivered a contribution, and the turn made at least one delegation of `DLG-agent-delegation.md` or at least 5 model calls. A sub-agent turn, an advisor turn, and a dream are not large work.
2. **LWK-FR-GVQV** Each piece of large work leaves one **work record**: its id, the instant, the discussion, the comment that started it, the model, the seconds, the model calls, the input tokens, the part of them that a provider cache served, the output tokens, the money, and one entry for each delegation. The counts include the calls that compact the conversation, and the sub-agents of the turn. For a turn that a speech started, the comment is the one that the speech became.
3. **LWK-FR-XLJR** The money is the sum that the provider reported, in US dollars. Where one call of the turn has no reported money, the record has none. No value is estimated.
4. **LWK-FR-SUQW** The entry of a delegation holds, for each part, its seconds and whether it is `done`, and two counts of documents: the ones that the parts read, and the ones that more than one part read. A document counts one time for each part. It is what a call of a tool whose name starts with `read_` names in its key input (per `../ai/CVL-conversation-loop.md` CVL-FR-DUUO).
5. **LWK-FR-QACL** A work record holds no text of a comment, a brief, a title, or a result, and no path. The module keeps the newest 200 records of the project in the repository machine store (per `RMS-repository-machine-storage.md`). They are never committed. A record that can not be stored leaves a warning in the log and has no effect on the turn.

### What the agent sees
6. **LWK-FR-CPQH** The result of a delegation (per `../tools/DLT-delegate-tasks-tool.md` DLT-FR-JTMX) holds the object `cost`: the seconds of the whole call, the seconds, the model calls, and the tokens of each part, the count of documents that the parts read, and the documents that more than one part read, at most 10 of them.
7. **LWK-FR-GFKW** Work records are material of a dream (per `DRM-dreaming.md` DRM-FR-YPGU) as one piece. It is given where at least 3 records are unread. The piece holds the newest records, unread or not, at most 20 and as many as fit in 15,000 characters, so that the agent can compare them. Each line holds the values of the record, and the first 200 characters of the comment that started the work. A record whose discussion or comment does not exist any more, or is from before an erase (DRM-FR-ZHFK), is left out.
    - *Why:* one piece of work teaches nothing. Only a comparison shows if a division helped.
8. **LWK-FR-VNRM** The id of a work record is a basis of the kind `outcome` (per `DRM-dreaming.md` DRM-FR-RHLV).
9. **LWK-FR-AXAM** The prompt of a dream tells the agent to compare divided work with work that it did alone, of about the same size and with the same model, and to take one practice that says when to divide, only where several records show the same. It corrects or drops that practice when newer records show something else. The instructions for the memory say that such a practice wins over the general advice for delegation.

## Contract surface
```
WorkRecord {
  id, at, discussion_id, comment_id, model,
  seconds, model_calls, input_tokens, cached_input_tokens, output_tokens,
  money: number | null,
  delegations: { parts: { seconds, done }[], documents, shared_documents }[]
}
```

### In-process
- `note_work(record)` → nothing. Called by `AGC-agent-conversations.md` at the end of a turn.
- `work_records()` → `WorkRecord[]`, oldest first. Called by `DRM-dreaming.md`.

It registers no Tauri command and emits no event.

## Non-functional requirements
- Each record logs its id and its counts through `LGC-logging.md`, and no path.
- To measure costs no model call.
