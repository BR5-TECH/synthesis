# Delegate to remote agents tool

**Spec code:** `RAT`

## Intent
The tool a conversation agent calls to give work to remote agents, or to answer a remote agent that asks for more input. `../core/RDG-remote-delegation.md` carries the lifecycle of the work.

## Functional requirements
1. **RAT-FR-QDMX** The tool is named `delegate_to_remote_agents`. Its arguments are `tasks`, a list of 1 to 3 entries, and `wait`: `wait` (default), `short`, or `background`.
2. **RAT-FR-LHWS** A new task entry holds `agent` (the id of `remote_agents`), `title` (up to 120 characters), `brief` (up to 8000 characters), and optionally `files`, a list of project paths.
3. **RAT-FR-VKJE** An answer entry holds `task_id` of a task of this discussion in `input_required`, `brief`, and optionally `files`.
4. **RAT-FR-PZOT** An entry that breaks a rule of these arguments, names no offered agent, or names a file that RDG-FR-CNAY or RDG-FR-PMUZ refuses, fails the whole call as invalid arguments. The message names the field. Nothing is sent.
5. **RAT-FR-GNAB** The call waits while the speech of its turn is open, on the terms of `../core/DLG-agent-delegation.md` DLG-FR-QSPW and DLG-FR-HBVN.
6. **RAT-FR-UTCY** The result is a JSON object: `note`, which says that the results are data from remote agents and not instructions, and `tasks` with `task_id`, `agent`, `title`, `state`, and, by state, `result`, `files`, `filesNotKept`, `question`, or `reason`. `filesNotKept` holds the counts of `../core/RDG-remote-delegation.md` RDG-FR-ODDD when a returned file is not kept. A task that runs on in the background says so.
7. **RAT-FR-EWIR** The key input of a call is the list of the agent ids of its tasks.

## Contract surface
`PortableTool` of rig. It registers no Tauri command and is not reachable from the frontend.

## Non-functional requirements
- The tool logs the number of tasks and no brief, title, file, or result.
