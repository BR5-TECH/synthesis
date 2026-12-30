# Executor pool

**Spec code:** `EXP`
**HLD:** GR-5, GR-8

## Intent
A project has a fleet of executors and uses it as a pool, so that more runs work at the same time than one machine can carry. An executor is the machine that holds the project, an SSH host, or a provider of virtual machines (VMs). This module keeps the pool, gives each run an executor, and gives a run another one where the first cannot take it. `REX-remote-execution.md` runs a turn on a remote executor, and `CPV-compute-providers.md` owns the machines. Out of scope: the parts of one run on different executors at the same time, a run that changes its executor while a turn runs, and the place where the project itself is.

## Functional requirements

### Pool
1. **EXP-FR-POOL** A project has one pool: an ordered list of one or more executors. An executor is `this_machine`, which is the machine that holds the project, or a compute provider of `CPV-compute-providers.md`: an SSH host or a VM provider. An executor is in the pool at most one time.
2. **EXP-FR-STOR** The pool and the image way (per `REX-remote-execution.md` REX-FR-ZRCG) are in the project-local store, and not in the committed store. A missing or damaged pool reads as `this_machine` alone. A damaged image way reads as `auto`.
   - *Why:* No damage of a file can send source code to another machine.
3. **EXP-FR-ONET** A store that holds an `execution_target` section and no pool reads as a pool of that one executor, with the image way of the section. The first save writes the pool and removes the section.
4. **EXP-FR-SAVE** `save_executor_pool` refuses an empty pool and an executor that is in it two times with `executor_pool_invalid`, and an unknown provider with `provider_missing`. It also applies the refusals of `REX-remote-execution.md` REX-FR-REFU. A refusal stores nothing.
5. **EXP-FR-EDIT** A change of the pool moves no run that has an executor. An executor that the author removed gets no new run, and a run on it stays there. Each saved change offers every queue of the project a dispatch at once.

### Capacity
6. **EXP-FR-CAPA** The capacity of an executor is the number of runs that it takes at one time. It is the maximum number of machines of a VM provider, an optional number in the record of an SSH host, and an optional number in the pool for `this_machine`. An executor with no number has no limit of its own.
7. **EXP-FR-PROJ** The project slot of `GRD-graduation.md` GRD-FR-KKKN applies above the capacity of the executors. A run starts only where both have room.
8. **EXP-FR-USED** A run uses its executor while it holds a project slot. The use of a provider counts the runs of every open project. The use of `this_machine` counts the runs of its project alone. A VM that the application holds for a stream with no such run also counts for its provider.
9. **EXP-FR-LOCK** The choice of an executor and the claim of its room are one step, also for runs of two projects.
10. **EXP-FR-FREE** Where a run ends its use of a provider, each open project is offered a dispatch.

### Placement
11. **EXP-FR-PLAC** At its first dispatch, a run gets the first executor in the order of the pool that is eligible (EXP-FR-ELIG), is not set aside (EXP-FR-ASID), and has room.
12. **EXP-FR-KEEP** The executor belongs to the queue of the run, is stored in the machine ledger, and survives a restart. Each turn of the run uses it, until the run moves (EXP-FR-MOVE, EXP-FR-NEXT).
    - *Why:* The clone, the vendor session, and edits that did not come back are on that machine.
13. **EXP-FR-PREF** A new run of a queue that had an executor gets that one first, where it is in the pool, is eligible, is not set aside, and has room. Otherwise EXP-FR-PLAC applies.
14. **EXP-FR-WAIT** A run that finds no executor stays `queued` and records nothing. It blocks no run of another queue.
15. **EXP-FR-ELIG** A provider is not eligible for a project that uses a dev container or Codex in `login_folder` mode, with no confirmed host key or spend, or with no provider record. `this_machine` is always eligible.
16. **EXP-FR-HERE** A PR summary run, a drift run, and an attempt of `AWK-assisted-work.md` run on this machine and use no executor.

### An executor that cannot take a run
17. **EXP-FR-ASID** An executor is set aside where a turn or a check of the application finds that it cannot serve. A set-aside executor gets no new run. The state is in memory and holds the code, its sentence, and the time.
18. **EXP-FR-DOWN** The codes `ssh_unreachable`, `remote_timeout`, `capacity_unavailable`, `provisioning_failed`, and `machine_limit` set a provider aside for every project as `no_answer`. The application tries an SSH host again each minute and a VM provider again after 5 minutes. The first success ends the state.
19. **EXP-FR-REFS** Each other typed failure of the preparation of a machine sets the provider aside for that project as `refused`. A save of the pool, a save or a successful connection test of the provider, or an application start ends the state. A step that failed with `remote_command_failed` sets no executor aside.
20. **EXP-FR-NEXT** Where a turn stops on EXP-FR-DOWN or EXP-FR-REFS, and no session of the run on that executor has a result or edits that did not come back, the run gets another executor by EXP-FR-PLAC and continues by itself.
21. **EXP-FR-BACK** A run that stopped on EXP-FR-DOWN and that got no other executor waits. When its executor answers again, or another one can take it by EXP-FR-NEXT, the run continues by itself, also after an application restart.
22. **EXP-FR-STAY** A run that stopped on EXP-FR-REFS and that got no other executor rests until another one can take it, its own one is corrected (EXP-FR-OVDN), or the author continues it. A run rests for the author alone where it stopped with `edits_not_returned`, because its next turn can go on without edits (per `REX-remote-execution.md` REX-FR-PVYF and REX-FR-CJSE).
22. **EXP-FR-OVDN** An executor is **corrected** where an act of the author removes the cause of EXP-FR-REFS: a save, a sign-in, a confirmed price or key, an installation, or a connection test that succeeds. Each run that stopped there then continues by itself on that executor, also where the executor holds edits of the run. EXP-FR-MANY and EXP-FR-AUTH apply.
22. **EXP-FR-HFLB** An application start and a save of the pool correct no executor, so they continue no such run. A new run can still try the executor, as EXP-FR-REFS says.
23. **EXP-FR-MANY** After 5 stops in a row on EXP-FR-DOWN or EXP-FR-REFS, on one or more executors, the run rests until the author continues it. A turn that completes ends the count.
23. **EXP-FR-AUTH** An act of the author on a waiting run, such as Continue, a move, or a discard, ends the wait of EXP-FR-BACK. A run that the author paused never continues by itself.

### Move by the author
24. **EXP-FR-MOVE** `move_graduation_run(run_id, executor)` gives a run that is `interrupted`, `blocked`, or `awaiting_author` another executor. It is refused with `run_state_not_permitted` in each other state, with `executor_not_eligible`, and with `executor_full`. An `interrupted` run then continues at once.
25. **EXP-FR-LEFT** After a move, the edits on the earlier executor follow `REX-remote-execution.md` REX-FR-CJSE.

### State
26. **EXP-FR-LOAD** `load_executor_pool` returns the pool in order, the image way, and the providers that the pool does not hold. Each executor carries its label, kind, capacity, use, and one state: `ready`, `full`, `no_answer`, `refused`, or `not_eligible`, with the sentence and the code of the cause for the last three. A VM provider also carries its hourly price for this project.
27. **EXP-FR-RUNV** A run read carries `executor`, with the id, the label, and the kind of its executor, from its first dispatch. A run with no executor carries none.
28. **EXP-FR-EVNT** Each change of a use, of a state, or of the pool emits `compute-changed`.
29. **EXP-FR-LOGS** Each placement, move, set-aside, and return writes a log record with the run id, the provider id, and the code. No record holds a secret or user content.

## Contract surface

Commands: `load_executor_pool`, `save_executor_pool`, `move_graduation_run`.

```
ExecutorPool {
  executors: [ PoolMember ],     // in order
  image_delivery                 // auto | ship | build
}

PoolMember {
  provider_id?,                  // absent for this_machine
  max_runs?                      // this_machine only; absent for no limit
}
```

The executor of a move is a provider id, or nothing for `this_machine`.
