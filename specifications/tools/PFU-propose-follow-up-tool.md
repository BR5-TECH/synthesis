# Propose follow-up tool

**Spec code:** `PFU`

## Intent
The propose follow-up tool lets a run agent propose work that is out of the scope of its task: a task the change makes necessary, or a defect it found. The agent does not do that work in its turn, and it does not stop for it. The application keeps the proposal on the run (per `../core/RNF-run-notes-and-follow-ups.md`), and the author accepts it as a task, or dismisses it.

## Functional requirements
1. **PFU-FR-WDYB** The tool is `propose_follow_up` of the server `synthesis`, a served tool in the sense of `TLC-tool-conventions.md` TLC-FR-OEYJ. Its name, its description, and its input schema are the fixed text of the contract surface. The executor attaches it with the author tools (per `EAC-execute-agent-cli.md` EAC-FR-KQQR).
2. **PFU-FR-LYAB** The arguments are `kind`, `task` or `defect`, `title`, the parts of the task text (PFU-FR-QWNE), and `reason`. Each text is trimmed and is not blank. The title has at most 120 characters and holds no control character. The reason has at most 1000, and it holds no control character other than a line break or a tab.
2. **PFU-FR-QWNE** The parts of the task text are `deliverable`, at most 400 characters; `context`, at most 1500; `requirements` and `acceptance_checks`, each a list of 1 to 10 texts; and the optional lists `out_of_scope` and `references`, each of at most 10 texts. A text of a list has at most 400 characters. A part holds no control character other than a line break or a tab, and no line of a part starts a Markdown heading.
2. **PFU-FR-TZKA** The application makes the task text from the parts. It is Markdown in the form of each other task: the headings `Deliverable`, `Context`, `What the system must do`, `Acceptance checks`, `Out of scope`, and `References`, in this order, with each list as a bullet list. A part that the call does not give has no heading. The follow-up holds this text as its description.
    - *Why:* the text becomes a task that the author approves. One form lets the author see at once what the task delivers and how the result is judged.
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
  deliverable: string,     // at most 400 characters: the one result that exists when the task is done
  context: string,         // at most 1500 characters: what you found, where, and why it matters
  requirements: string[],  // 1 to 10: what must be true when the task is done
  acceptance_checks: string[], // 1 to 10: how a reviewer sees that it is done
  out_of_scope?: string[], // at most 10
  references?: string[],   // at most 10: paths, specifications, issues
  reason: string           // at most 1000 characters: why it is out of this task
}) → { id: string }
```

The description of `propose_follow_up`: *"Propose work that is out of the scope of your task: a task that your change makes necessary, or a defect you found. Do not do that work now. Your call becomes the text of the new task, so write it for an author and for an agent who did not see your run. Name one result in `deliverable`, for example the file, the screen, or the behavior that changes. Where two solutions are possible, select one, and name the other one in `context`. Say in `reason` why it is not part of this task. The author accepts the proposal as a new task, or dismisses it. The call does not wait and changes nothing about the run."*

The input schema is the JSON schema of the arguments, with `additionalProperties: false`, the enum of `kind`, and the `maxLength` of each text.

## Non-functional requirements
- An agent sees the tool as `mcp__synthesis__propose_follow_up` in Claude Code, as the tool `propose_follow_up` of the server `synthesis` in Codex, and as `mcp_synthesis.propose_follow_up` in Mistral Vibe.
