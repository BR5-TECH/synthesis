# Request branch update tool

**Spec code:** `RBT`
**HLD:** ST-2

## Intent
The request branch update tool lets a work turn of an implementation run ask the application for the new code of the target branch. The tool only records the request. The application performs the update after the turn ends (per `../core/RBU-run-branch-update.md`), so the agent needs no Git access and no credential.

## Functional requirements
1. **RBT-FR-EQLD** The tool is `request_branch_update` of the server `synthesis`, a served tool in the sense of `TLC-tool-conventions.md` TLC-FR-OEYJ. Its name, its description, and its input schema are the fixed text of the contract surface.
2. **RBT-FR-KNWA** The served tools hold it only where the `author_desk` of the launch offers a branch update (per `../core/RBU-run-branch-update.md` RBU-FR-HWTC). A call where the desk offers none is a call of an unknown tool.
3. **RBT-FR-CXSJ** The tool takes no argument. A call with an argument is refused as `InvalidArgs`, retryable, and the message names the field.
4. **RBT-FR-OUDG** A call records the pending update on the run and answers with `requested: true`, the source branch, and the text of `next`. It does not fetch, merge, or wait.
5. **RBT-FR-VYPT** The text of `next` tells the agent to end its turn at once, to run no further check, and that the application continues its session with the result in `input.branch_updates`.
6. **RBT-FR-HZAM** A call that the run refuses (per `../core/RBU-run-branch-update.md` RBU-FR-UAVE), or whose request cannot be kept, is a tool refusal with a fixed text. It records nothing and never fails the turn.

## Contract surface

This is a **served tool** (per `TLC-tool-conventions.md` TLC-FR-OEYJ). It registers no Tauri command and is unreachable from `src/**` by any `invoke()`.

```
server: synthesis

request_branch_update({}) → BranchUpdateRequested

BranchUpdateRequested { requested: true, source_branch: string, next: string }
```

The description of `request_branch_update`: *"Ask Synthesis to bring the new code of the target branch into your working copy. Synthesis fetches the target branch of this run from origin and merges it into your working copy, with your uncommitted work. Call it only when the author asks for it in a message, or when your work needs code of the target branch that your working copy does not hold. You cannot choose the branch. The merge happens after your turn ends: when the call answers, end your turn at once. Synthesis then continues your session and reports the result in input.branch_updates."*

The text of `next`: *"Synthesis updates your branch after your turn. End your turn now: run no more checks, change no more files, and answer with a short summary. Your session continues with the result in input.branch_updates."*

The input schema is `{ "type": "object", "additionalProperties": false, "properties": {} }`.

## Non-functional requirements
- An agent on a protocol backend (A2A, ACP) does not get the tool.
