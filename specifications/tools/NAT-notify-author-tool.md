# Notify author tool

**Spec code:** `NAT`

## Intent
The notify author tool lets a run agent tell the author something that the author must know but that is no question: an unrelated defect, a test it skipped, a risk next to the change. The agent does not stop for it and the run does not wait. The application keeps the note on the run (per `../core/RNF-run-notes-and-follow-ups.md`), and the author reads it on the run surface and, for a warning in the Factory, in the decision inbox.

## Functional requirements
1. **NAT-FR-NERY** The tool is `notify_author` of the server `synthesis`, a served tool in the sense of `TLC-tool-conventions.md` TLC-FR-OEYJ. Its name, its description, and its input schema are the fixed text of the contract surface. The executor attaches it with the author tools (per `EAC-execute-agent-cli.md` EAC-FR-KQQR).
2. **NAT-FR-BXPS** The arguments are `level`, `info` or `warning`, and `text`. The text is trimmed, is not blank, has at most 2000 characters, and holds no control character other than a line break or a tab. A CRLF line break reads as one line break.
3. **NAT-FR-CZYN** A call with an unknown field, a missing field, a wrong type, or a value outside NAT-FR-BXPS is refused as `InvalidArgs`, retryable. The message names the field at fault and the rule. A refused call records nothing.
4. **NAT-FR-WOXR** A call past the limit of 20 notes in one turn (per `../core/RNF-run-notes-and-follow-ups.md` RNF-FR-TJVW) is refused with the fixed text `The turn has given 20 notes, which is the limit. Put what is left in your answer.`, and records nothing.
5. **NAT-FR-BZUF** An accepted call records one note through `record_agent_note` (per `../core/RNF-run-notes-and-follow-ups.md` RNF-FR-MJFJ) and answers at once with `{ id }`. It never waits, never fails the turn, and changes no state of the run.
6. **NAT-FR-RIGL** A call logs one record with the tool name, the run id, the level, and whether it was accepted. No record holds the text.

## Contract surface

This is a **served tool** (per `TLC-tool-conventions.md` TLC-FR-OEYJ). It registers no Tauri command.

```
server: synthesis

notify_author({ level: "info" | "warning", text: string }) → { id: string }
```

The description of `notify_author`: *"Tell the author something they must know that is not a question: for example a defect you found outside your task, a test you skipped and why, or a risk in code next to your change. Use the level warning for what the author must act on, and info for the rest. The call does not wait and changes nothing about the run. Do not use it to report progress: the milestone list does that. To ask the author something, use escalate_to_user."*

The input schema is the JSON schema of the arguments, with `additionalProperties: false`, the enum of `level`, and `maxLength` 2000 on `text`.

## Non-functional requirements
- An agent sees the tool as `mcp__synthesis__notify_author` in Claude Code, as the tool `notify_author` of the server `synthesis` in Codex, and as `mcp_synthesis.notify_author` in Mistral Vibe.
