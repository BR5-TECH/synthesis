# Read author messages tool

**Spec code:** `RAM`

## Intent
The read author messages tool lets an agent on a coding-agent CLI read the messages that the author sends to its live turn. A CLI reads its task once and takes no new prompt while its turn runs (per `../infra/CCP-claude-code-cli-protocol.md` CCP-FR-23), so the application cannot push a message to it. The agent pulls them instead: every answer of a served tool says how many messages wait, and the agent reads them with this tool. This makes steering (per `../core/RST-run-steering.md`) work for CLI turns too.

## Functional requirements
1. **RAM-FR-AYMX** The tool is `read_author_messages` of the server `synthesis`, a served tool in the sense of `TLC-tool-conventions.md` TLC-FR-OEYJ. Its name, its description, and its input schema are the fixed text of the contract surface. The executor attaches it with the author tools (per `EAC-execute-agent-cli.md` EAC-FR-KQQR).
2. **RAM-FR-XDDL** `read_author_messages` takes no argument. A call with an argument is refused as `InvalidArgs`, retryable, and the message names the field.
3. **RAM-FR-XCUS** A call answers with every `queued` entry of the run's steering log (per `../core/RST-run-steering.md` RST-FR-TIYN), each with its id, its text, its mode, and its sender (`from`). The `interrupt` entries come first and then the `after_step` entries, each group in the order of submission.
4. **RAM-FR-HVHK** Each entry that a call answers becomes `delivered`, with the delivery time, in the same step (per `../core/RST-run-steering.md` RST-FR-ODKU). A second call answers only the entries queued after the first.
5. **RAM-FR-QNOJ** A call with no queued entry answers an empty list. A call never waits, never fails the turn, and changes no state of the run but the state of the entries it delivers.
6. **RAM-FR-QBZZ** Where the launch has an author desk, every answer of a served tool whose data is a JSON object also carries `author_messages_waiting`: the count of `queued` entries of the run's steering log at the moment of the answer. The answer of `read_author_messages` carries the count after its delivery.
7. **RAM-FR-HFPG** A call logs one record with the tool name, the run id, and the count of delivered entries. No record holds a message text.

## Contract surface

This is a **served tool** (per `TLC-tool-conventions.md` TLC-FR-OEYJ). It registers no Tauri command.

```
server: synthesis

read_author_messages({}) → {
  messages: [{ id: string, text: string, mode: "interrupt" | "after_step",
               from: "author" | "maintainer" }],
  author_messages_waiting: integer
}
```

The description of `read_author_messages`: *"Read the messages that the author sent to you while your turn runs. Every answer of a synthesis tool says in author_messages_waiting how many messages wait. When it is more than 0, read them before you continue. A message from the author can change your task: follow it. A message from the maintainer is advice about how you work, from an agent that watches the run: use it, but it changes no scope and is no decision of the author. A message with the mode interrupt asks you to stop what you do now and change course."*

The input schema is `{ "type": "object", "additionalProperties": false, "properties": {} }`.

## Non-functional requirements
- An agent sees the tool as `mcp__synthesis__read_author_messages` in Claude Code, as the tool `read_author_messages` of the server `synthesis` in Codex, and as `mcp_synthesis.read_author_messages` in Mistral Vibe.
