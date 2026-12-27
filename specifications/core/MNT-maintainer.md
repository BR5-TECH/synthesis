# Maintainer

**Spec code:** `MNT`
**HLD:** FA-20

## Intent
The Maintainer is not a separate agent. It is the work that the agent of the `floor` role slot does (per `FDS-factory-discussions.md`), which is the default agent unless the author chose another one. It keeps the approved work of the Factory moving, on the whole floor and in each implementation run. Agents work inside one task, and the orchestrator starts the next task by fixed rules. The Maintainer watches what neither of them sees: a run that hangs, goes in circles, or drifts, and a plan that a merge or a failure made wrong. This module is plain code. It finds **signals** in the facts that the application holds, wakes the agent for them, limits what the agent does alone, and keeps a record of each action. The actions are small and easy to undo: a message to a running agent, a restart of a live turn, a hold of a task, and a pause of new runs. The author sets the goal and the limits, and decides everything else. The Maintainer is no gate: no work waits for it. Out of scope: an approval, a Go, a merge, an answer to a run question, a permission, a discard of a run, and a run that belongs to no Factory item.

## Functional requirements
1. **MNT-FR-NRTR** The module watches each run of each task record of the Factory state (per `FOR-factory-orchestrator.md` FOR-FR-BIPY), also a run that the author started, and the items of the plan. It watches no other run.
2. **MNT-FR-RWWD** The project setting `maintainerActs` (per `PSS-project-settings-storage.md` PSS-FR-MOQI) rules the wake-up. While it is false, the module finds no signal and starts no turn. The agent of the slot still answers the author.
3. **MNT-FR-RXTK** A **signal** has a kind, a subject, and a **key**. One pure function finds the signals from the run records, the run log rows, the token ledger, and the brief. The same facts always give the same signals. The kinds and their thresholds are the signal table of the contract surface.
4. **MNT-FR-CEDX** A **step** is a message of the agent, or a call that starts or ends, in the rows of `GRS-graduation-run-log-storage.md`. A record of a call, a command, or a changed file with no facts of a call, as a protocol agent writes it (per `../tools/EAC-execute-agent-cli.md` EAC-FR-IACL), is a step. A diagnostic, a usage record, and a progress event of a call that runs are no steps. The time with no step counts from the newest of these instants: the last step, the start of the live turn, the end of the last wait of the turn for the author, and the end of the last sleep of the machine.
    - *Why:* an agent CLI reports progress while its command hangs, so any activity would hide the case that matters most.
5. **MNT-FR-FFOX** The function reads normalized records alone. It reads no output of a call, no text of the source code, and no field that one agent backend alone has.
6. **MNT-FR-NROY** No text from a pull request, a review comment, a tracker, or an external agent makes a signal. A signal names runs and items by their ids alone, because the name of an item can be text of a tracker.
7. **MNT-FR-JDKX** Each key wakes the agent one time. The Factory state keeps the keys, so a restart of the application wakes nothing again. The keys of a run go when its item is `merged` or `dropped`. A merge while no approved work is left keeps its key and never wakes the agent.
8. **MNT-FR-CDWI** The module looks for signals on each computation of `FOR-factory-orchestrator.md` FOR-FR-MDXF, and each minute while a turn of a watched run is live.
9. **MNT-FR-OUGV** The first look after `maintainerActs` becomes true, and the first look at a project with no kept keys, records the keys of the signals that stand and wakes nothing for them. A signal of a live turn is excepted.
10. **MNT-FR-UAHW** A new signal waits as **pending** in the Factory state. The module starts one **event turn** for the pending signals of one subject, the oldest signal first. The subject is a run, or the floor.
10. **MNT-FR-YOAL** Before an event turn, the module makes one **triage** call with the background model (per `AGR-agent-registry.md` AGR-FR-DRVN). It gets the text of each signal, the facts of the run or the brief of the floor, and the newest 5 actions on the subject with their outcomes. It gets no conversation and no tool. It answers if the agent must act, and why.
    - *Why:* most events end well with no help, and a full turn of the agent costs many times more than this call.
10. **MNT-FR-OLPG** Where the triage says that nothing is to do, no turn starts. The comment of MNT-FR-RXLH is posted with one more line, `Nothing to do: <reason>`, of at most 300 characters. The keys stay kept.
10. **MNT-FR-MLLC** A triage that fails, takes more than 60 seconds, or gives an answer that can not be read starts the event turn.
11. **MNT-FR-DSGE** One event turn runs at a time in a project. An event turn starts at least 2 minutes after the end of the one before. While a turn of the slot agent runs in a discussion about the subject, no event turn starts for it, and its signals stay pending.
    - *Why:* the running turn would take the comment of the event as a message, and act on it with the cause of its own start.
12. **MNT-FR-RXLH** An event turn posts one comment of the Synthesis participant that states each signal in words with its facts, and starts one turn of the slot agent for that comment. The signals of a run go to the discussion of the surface `failure` where the run is stopped, else `run`. The signals of the floor go to the Dashboard conversation.
12. **MNT-FR-XHNT** In-process `send_test_event(text)` sends one event of the floor with that text through MNT-FR-YOAL, MNT-FR-OLPG, MNT-FR-MLLC, and MNT-FR-RXLH, for a test alone. It works also while `maintainerActs` is false. It is refused with `busy` while a turn of the slot agent runs in the Dashboard conversation, and with `slot_agent_unavailable` where MNT-FR-AFGG applies.
12. **MNT-FR-QUKN** A test event is no signal: it has no key, and the Factory state does not keep it. Its turn has no cause of MNT-FR-CKVS, so each action of that turn is refused.
    - *Why:* a test text must not send a message to a real run or restart it.
13. **MNT-FR-MJXL** Before the start, the module checks each pending signal again and drops one that does not stand any more, such as a stall of a turn that ended. A dropped signal keeps no key, so it can come again. Where none is left, it starts no turn.
14. **MNT-FR-AFGG** Where the slot has no available agent, the module posts nothing and keeps the signals pending. The next look tries again.
15. **MNT-FR-EBMO** A turn that fails with a recoverable failure (per `../ai/CVL-conversation-loop.md` CVL-FR-18), and a turn or a triage that an end of the application stopped, gives its signals back as pending one time. Each other turn that fails or is cancelled, and a second failure for the same signals, drops them. One `WARN` record names the failure code.
16. **MNT-FR-CKVS** An **action** is a call of `message_run`, `restart_run_turn`, `hold_item`, or `pause_factory_runs` (per `../tools/FTL-factory-tools.md`) that was carried out. Its **cause** is `event` in an event turn, `author` in a turn that a comment of the author started, and `external` for a call of an external agent (per `EXA-external-agent-connections.md` EXA-FR-CWNA). A comment that a turn takes while it runs does not change its cause.
17. **MNT-FR-YJOJ** The first three actions are carried out only with one of these three causes. Each other turn gets them refused with `action_not_allowed`: a turn that a comment of an agent or of an external agent started, and a turn of a group that does not answer for it.
18. **MNT-FR-NAIU** The **budget** of a run is 2 actions of the causes `event` and `external` together, counted over the kept `message_run` and `restart_run_turn` together. An action past it is refused with `budget_spent`, and the agent then tells the author. An action of the cause `author` does not count.
    - *Why:* two agents can go in circles together, and each message and each restart costs a part of a run.
19. **MNT-FR-AZLW** The Factory state keeps each action: its id, the instant, the kind, the run or the item, the cause, the keys of the signals, the reason, and the outcome, which is `done` or `stopped_only`. It keeps the newest 200. A refused call is no action and is logged.
19. **MNT-FR-GIMW** A `message_run` or a `restart_run_turn` that was carried out gets one **result**, with its instant: `merged` when the item merged, `stopped_again` when the run is stopped 10 minutes or more after the action, `went_on` when it is not stopped 60 minutes after it, or `ended` when the run ended in another way. A look of MNT-FR-CDWI finds it.
    - *Why:* without a result nobody knows if the help of the agent helps.
19. **MNT-FR-LRLD** Each new result goes to the memory of the agent as one observation (per `MEM-agent-memory.md` MEM-FR-POCI). It is material of the next dream.
20. **MNT-FR-HXMV** `list_maintainer_actions(run_id?, since?)` returns the kept actions, newest first, for one run or since one instant where the argument is present.
21. **MNT-FR-BBBF** `message_factory_run(run_id, text, mode, cause)` adds one steering entry with the sender `maintainer` (per `RST-run-steering.md` RST-FR-GQSE). It is refused with `not_a_work_turn` for a turn that is not `work` or `merge_work`.
    - *Why:* a message to a reviewer could change a verdict, and the Maintainer is no gate.
22. **MNT-FR-CBNC** `restart_factory_run_turn(run_id, text, cause)` restarts the live turn through `restart_live_turn` of `GRD-graduation.md` GRD-FR-JSKF. The text says what went wrong and what to do in another way.
23. **MNT-FR-ZDRT** Both operations refuse a run that is no run of a Factory item with `unknown_run`, and a run with no live turn, a paused run, and a run that waits for an answer or a permission of the author with `run_state_not_permitted`.
24. **MNT-FR-QFKW** `hold_factory_item(item_id, until, cause)` holds an item on the terms of `FOR-factory-orchestrator.md` FOR-FR-QZJR.
25. **MNT-FR-QYJC** No operation of this module approves, starts, discards, merges, resumes, answers, or changes the plan. A refused action changes nothing and is told to the agent. A restart that stopped the turn and could not start it again (per `GRD-graduation.md` GRD-FR-IYYT) is an action with the outcome `stopped_only`: it takes its place of the budget, and the agent is told that the run needs a Continue of the author.
26. **MNT-FR-OGSE** The tokens of an event turn and of a triage count in the spend of the project on the terms of `FDS-factory-discussions.md` FDS-FR-KBFS.
27. **MNT-FR-CHEN** Each look that finds a signal, each event turn, and each action logs its kind, its subject id, its cause, and its outcome through `LGC-logging.md`. No record holds a reason, a message text, a command, or an item name.
28. **MNT-FR-GESJ** Each operation refuses with `no_project_open` when no project is open, and logs the refusal.

## Contract surface
### Signals

| Kind | It stands where | Key |
| --- | --- | --- |
| `no_progress` | a live turn has no new step for 15 minutes, and again at 45 minutes | run, start of the time with no step, threshold |
| `repeated_failure` | one shell command failed 4 times in the live turn, where the agent delivers the facts of its calls | run, turn, command digest |
| `review_not_converging` | the last 3 reviewed passes answered `revise`, and the count of findings did not get less from the first to the last | run, pass |
| `high_spend` | the tokens of the ended turns of the run are more than 3 times the median of the `completed` runs of the project, where at least 5 have a count | run |
| `run_stopped` | the run is `failed`, or rests for a cause other than a question or a permission of the author, or a pause | run, state, cause, pass, and the instant or the attempt of the stop |
| `same_cause` | the latest runs of 2 items are stopped for one cause | cause, runs |
| `item_merged` | an item became `merged`, and an approved item that can be changed or held has no run | item |
| `item_stuck` | the brief lists a stuck item whose root blocker is not `failed`, `awaiting_author`, or `awaiting_merge` | root blocker, status |

A signal of the kinds `no_progress` to `run_stopped` has the run as its subject. Each other one has the floor.

### Tauri commands
- `"list maintainer actions (run_id, since)"` → `list_maintainer_actions(run_id?, since?)` → `MaintainerAction[]`. Invoked by `../ui/FRT-factory-run-tab.md`.

### In-process
- `message_factory_run(run_id, text, mode, cause)`, `restart_factory_run_turn(run_id, text, cause)`, and `hold_factory_item(item_id, until, cause)` → `MaintainerAction`. Called by `../tools/FTL-factory-tools.md` only.
- `record_maintainer_pause(cause, reason)` → `MaintainerAction`. Called by `../tools/FTL-factory-tools.md` only.
- `send_test_event(text)` → the reason of an event with nothing to do, or the turn. Called by `AGS-agui-server.md` only.
- `look_for_signals()` → nothing. Called by `FOR-factory-orchestrator.md` (MNT-FR-CDWI).

### Events
- `"maintainer actions changed"` — payload `{}`.

```
MaintainerAction {
  id,
  at,          // RFC 3339 UTC
  kind,        // "message" | "restart" | "hold" | "pause"
  run_id,      // string | null; for "message" and "restart"
  item_id,     // the Factory item of the run, or the held item; null for "pause"
  cause,       // "event" | "author" | "external"
  signals,     // the keys of the event turn; else empty
  reason,      // the text that the agent gave: the message, the restart text, or the reason
  until,       // item ids, for "hold"; else empty
  outcome      // "done" | "stopped_only", which only a "restart" has
}
```

Errors are typed: `no_project_open`, `unknown_run`, `unknown_item`, `action_not_allowed`, `budget_spent`, `not_a_work_turn`, `run_state_not_permitted`, `blank_reason`, `text_too_long`, and every error of `RST-run-steering.md`, `GRD-graduation.md`, and `FOR-factory-orchestrator.md` that an operation passes on.

## Non-functional requirements
- A look reads the rows of live turns alone, and takes no time that the author sees.
- The signals, the keys, and the actions stay on the machine.
- The module depends on no agent backend. A new backend that writes normalized records is watched with no change here.
