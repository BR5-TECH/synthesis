# Read decisions tool

**Spec code:** `RDC`
**HLD:** GR-2

## Intent
The read decisions tool lets a graduation agent read what the author decided for its run at the moment it needs it. A turn gets the decision ledger and the delivered steering messages in its structured input when it starts (per `../core/GXD-graduation-execution.md` GXD-FR-BTIN and `../core/RST-run-steering.md` RST-FR-ADRQ). An answer that the author gives while the turn runs, for example to a live escalation, comes after that input. This tool returns the current ledger, so the agent does not ask a question that the author already answered. It changes nothing.

## Functional requirements
1. **RDC-FR-CQJV** The tool is `read_decisions` of the server `synthesis`, a served tool in the sense of `TLC-tool-conventions.md` TLC-FR-OEYJ. Its name, its description, and its input schema are the fixed text of the contract surface. The executor attaches it with the author tools (per `EAC-execute-agent-cli.md` EAC-FR-HRTK).
2. **RDC-FR-TLCO** `read_decisions` takes no argument. A call with any argument is refused as `InvalidArgs`, retryable, and the message names the field.
3. **RDC-FR-EMIU** A call answers with the run's decision ledger as the run record holds it at the call (per `../core/GXD-graduation-execution.md` GXD-FR-NWSL), in ledger order, and with the run's delivered steering entries in delivery order (per `../core/RST-run-steering.md` RST-FR-ADRQ).
4. **RDC-FR-GDBT** Each decision holds the question, the answer, the summary, the note where there is one, the turn that asked, and the pass. Each steering entry holds the text, the sender, the turn kind, and the pass. The answer holds no other field of the run.
5. **RDC-FR-RMOT** A call changes no state, records no activity, and never fails the turn (per `EAC-execute-agent-cli.md` EAC-FR-KZEA). A call whose run cannot be read gets a tool refusal with the text `The decisions cannot be read now.`, retryable.
6. **RDC-FR-PJGB** A call logs one record with the tool name, the run id, the outcome, and the counts of decisions and steering entries. No record holds a question, an answer, a note, or a steering text.

## Contract surface

This is a **served tool** (per `TLC-tool-conventions.md` TLC-FR-OEYJ). It registers no Tauri command and is unreachable from `src/**` by any `invoke()`.

```
server: synthesis

read_decisions({}) → DecisionsView

DecisionsView {
  decisions: [{ question, answer, summary, note?, turn, pass }],   // GXD-FR-NWSL, in ledger order
  author_steering: [{ text, from, turn, pass }]                     // RST-FR-ADRQ, in delivery order
}
```

The description of `read_decisions`: *"Read what the author decided for this run: every answer the author gave to a question of this run, and every message the author sent to it, in order. It holds answers that came after your turn started. Read it before you ask the author a question that an earlier answer can settle."*

The input schema is `{ "type": "object", "additionalProperties": false, "properties": {} }`.

## Non-functional requirements
- The answer is read from the run record on this machine, so a call is answered within a few milliseconds.
- An agent sees the tool as `mcp__synthesis__read_decisions` in Claude Code, as the tool `read_decisions` of the server `synthesis` in Codex, and as `mcp_synthesis.read_decisions` in Mistral Vibe.
