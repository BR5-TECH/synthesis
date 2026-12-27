# Propose follow-up tool

**Spec code:** `PFU`

## Intent
The propose follow-up tool lets a run agent propose work that is out of the scope of its task: a task the change makes necessary, or a defect it found. The agent does not do that work in its turn, and it does not stop for it. The application keeps the proposal on the run (per `../core/RNF-run-notes-and-follow-ups.md`), and the author accepts it as a draft, or dismisses it.

## Functional requirements
1. **PFU-FR-WDYB** The tool is `propose_follow_up` of the server `synthesis`, a served tool in the sense of `TLC-tool-conventions.md` TLC-FR-OEYJ. Its name, its description, and its input schema are the fixed text of the contract surface. The executor attaches it with the author tools (per `EAC-execute-agent-cli.md` EAC-FR-KQQR).
2. **PFU-FR-LYAB** The arguments are `kind`, `task` or `defect`, `title`, `description`, and `reason`. Each text is trimmed and is not blank. The title has at most 120 characters and holds no control character; the description has at most 4000 and the reason at most 1000, and they hold no control character other than a line break or a tab.
3. **PFU-FR-CEAH** A call with an unknown field, a missing field, a wrong type, or a value outside PFU-FR-LYAB is refused as `InvalidArgs`, retryable. The message names the field at fault and the rule. A refused call records nothing.
2. **PFU-FR-HCVO** A CRLF line break in the description or the reason reads as one line break.
4. **PFU-FR-OBWT** A call past the limit of 10 follow-ups in one turn (per `../core/RNF-run-notes-and-follow-ups.md` RNF-FR-TJVW) is refused with the fixed text `The turn has proposed 10 follow-ups, which is the limit. Put what is left in your answer.`, and records nothing.
5. **PFU-FR-CIBH** An accepted call records one follow-up through `record_follow_up` (per `../core/RNF-run-notes-and-follow-ups.md` RNF-FR-MJFJ) and answers at once with `{ id }`. It never waits, never fails the turn, and changes no state of the run.
6. **PFU-FR-DLHJ** A call logs one record with the tool name, the run id, the kind, and whether it was accepted. No record holds a title, a description, or a reason.

## Contract surface

This is a **served tool** (per `TLC-tool-conventions.md` TLC-FR-OEYJ). It registers no Tauri command.

```
server: synthesis

propose_follow_up({
  kind: "task" | "defect",
  title: string,           // at most 120 characters
  description: string,     // at most 4000 characters: what to do, as the prompt of a new change
  reason: string           // at most 1000 characters: why it is out of this task
}) → { id: string }
```

The description of `propose_follow_up`: *"Propose work that is out of the scope of your task: a task that your change makes necessary, or a defect you found. Do not do that work now. Give a short title, a description that a later run can use as its prompt, and the reason why it is not part of this task. The author accepts the proposal as a new change, or dismisses it. The call does not wait and changes nothing about the run."*

The input schema is the JSON schema of the arguments, with `additionalProperties: false`, the enum of `kind`, and the `maxLength` of each text.

## Non-functional requirements
- An agent sees the tool as `mcp__synthesis__propose_follow_up` in Claude Code, as the tool `propose_follow_up` of the server `synthesis` in Codex, and as `mcp_synthesis.propose_follow_up` in Mistral Vibe.
