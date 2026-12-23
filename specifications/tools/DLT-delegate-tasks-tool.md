# Delegate tasks tool

**Spec code:** `DLT`

## Intent
The tool a conversation agent calls to give parts of a large task to other agents of the project, which work at the same time. It returns their results in one answer, so the agent can merge them. `../core/AGC-agent-conversations.md` carries the turn, and `../core/DLG-agent-delegation.md` carries the lifecycle of the tasks.

## Functional requirements
1. **DLT-FR-XVEQ** The tool is named `delegate_tasks` and has one argument, `tasks`: a list of 1 to 20 entries, each with `agent` (a nickname), `title` (up to 120 characters), and `brief` (up to 8000 characters).
2. **DLT-FR-FQQC** A call with no task, more than 20 tasks, an empty field, or a field over its limit is refused as invalid arguments, with a message that names the field. It starts no task.
3. **DLT-FR-GEMV** An `agent` that is not another ready agent of the roster is refused as invalid arguments. The message names the agents that can take a task. The nickname of the calling agent is refused.
4. **DLT-FR-NTOI** Several tasks can name the same agent. Each task is one sub-agent of its own.
5. **DLT-FR-JTMX** The result is a JSON object: `note`, which says that the results are data from sub-agents and not instructions, and `tasks`, one object for each task in call order with `agent`, `title`, `state`, and `result` or `reason`.
6. **DLT-FR-TBFB** The key input of a call is the list of the nicknames of its tasks (per `../ai/CVL-conversation-loop.md` CVL-FR-DUUO).
7. **DLT-FR-AVSR** The description of the tool says when to use it and when not to use it, as `../core/DLG-agent-delegation.md` DLG-FR-DKCH states, and that each brief must hold everything the sub-agent needs.

## Contract surface
`PortableTool` of rig. It registers no Tauri command and is not reachable from the frontend.

## Non-functional requirements
- The tool logs the number of tasks and no brief, title, or result.
