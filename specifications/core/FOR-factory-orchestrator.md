# Factory orchestrator

**Spec code:** `FOR`
**HLD:** FA-3, FA-4, FA-5, FA-6, FA-8, FA-13, FA-15, FA-16, FA-17, FA-18, FA-20

## Intent
The Factory orchestrator is the deterministic code in the core that decides when approved work may start. It keeps the approval of each feature and each task, the link from each plan item to its text, runs, and task branch, the ad-hoc items that the author adds with no plan item, the autonomy levels, the shelf, and the pause. From these and the delivery plan it computes the status of each item, and it gives the eligible tasks to the run queue of `GRD-graduation.md`. It is not an AI agent, and it never runs an agent. The desktop, the Factory tools of agents (`../tools/FTL-factory-tools.md`), and a remote client call the same operations, so each one obeys the same rules. One **Go** of the author covers a whole scope, and the orchestrator then carries the work to the next gate, for days or for months. Out of scope: how a run executes (`GRD-graduation.md`), the HLD index (`HLI-hld-index.md`), the decision inbox (`DIB-decision-inbox.md`), spend and limits (`SPL-spend-and-limits.md`), the brief (`FBR-factory-brief.md`), and the merge of a pull request (`FMR-factory-merge-rule.md`).

## Functional requirements
1. **FOR-FR-SREF** The orchestrator reads the project's delivery plan through `DSR-delivery-source.md`: a Flow file, or a GitHub Project through `GDP-github-delivery-plan.md`. It keeps no copy of the plan. Items, edges, priorities, releases, and HLD links come from the plan alone.
2. **FOR-FR-UTFO** The **plan revision** is the sha256 of the plan's Flow document as the orchestrator read it. `get_factory_state` returns it. Each operation that names a `plan_revision` compares it with the current revision first, and refuses with `stale_plan` where they differ. A refused operation writes nothing.
3. **FOR-FR-NBWQ** The **Factory state** of a project is one file in the folder of the project in `~/.synthesis`, beside the run store of `GRS-graduation-run-log-storage.md`. Each write replaces the whole file atomically through `FSA-filesystem-access.md`. The state survives a restart of the application.
4. **FOR-FR-KXZU** The Factory state holds the approvals, the HLD hashes, the links to OpenSpec changes, the unpublished tasks, the agent profile overrides, the task records, the ad-hoc items, the pause, the holds, the accepted starts, the queue proposals, and the state of the Maintainer (per `MNT-maintainer.md`). It holds no plan item, no edge, no priority, and no setting.
5. **FOR-FR-NYEM** An **approval** records the item id, the **scope fingerprint** of the item at the time of approval, the text hash of each HLD part the item links (per `HLI-hld-index.md`), and the instant. `approve_factory_item`, `go_factory` (FOR-FR-MPXG), `add_feature_tasks` (FOR-FR-FDHE), `go_feature_tasks` (FOR-FR-GXWP), a Ready status that the author sets (FOR-FR-JNUT), and the creation of an ad-hoc item (FOR-FR-DQKL) write an approval. Nothing else does.
6. **FOR-FR-MKHV** The scope fingerprint of a feature is the sha256 of its name, its description, its stories, and its HLD link. The stories of a Flow feature are the text of its first Markdown artifact, or its description where it has none. The stories of a GitHub feature are its issue body, which is its description.
7. **FOR-FR-PGML** The scope fingerprint of a task, a defect, or an ad-hoc item is the sha256 of its name and its text: the prompt checksum of its task, or the sha256 of the files of its OpenSpec change.
8. **FOR-FR-NUES** The order of items, the edges, the external blockers, the priority, the milestone or release of an item, the shelf, the merge rule, and the agent profiles of an item are not part of its scope fingerprint. A change to them keeps the approval.
9. **FOR-FR-LPTX** An item's **approval state** is `approved` where an approval exists and its fingerprint equals the current fingerprint, `scope_changed` where an approval exists and the fingerprints differ, and `proposed` where no approval exists.
10. **FOR-FR-QIHM** `approve_factory_item(item_id, plan_revision)` approves a feature, a task, a defect, or an ad-hoc item. It refuses a milestone or an epic with `not_approvable`, and a task or a defect with no text with `no_text`. An approval of an item in the state `scope_changed` replaces the old approval.
11. **FOR-FR-WGVT** `revoke_factory_approval(item_id)` removes the approval of the item. A run of the item that already started continues. A task or a defect of a feature whose approval is revoked cannot start a new run. The accepted start of the item ends.
11. **FOR-FR-JNUT** On a GitHub plan, **Ready means approved**: where the author sets the `Status` of a feature, a task, or a defect to the resolved Ready status (per `GPP-github-polling.md` GPP-FR-VXSB) in Synthesis, the orchestrator approves the item on the terms of FOR-FR-QIHM, after the status is written. The author sets it with the `set_status` edit of `GDP-github-delivery-plan.md` or with the accept of a proposal row that sets it (per `MPR-map-plan-proposals.md` MPR-FR-KYHC). A status that a person sets on GitHub approves nothing. A milestone and an epic take no approval, so their status changes nothing here.
    - *Why:* the author reads Ready as approved and ready to implement, so one decision must not need two actions.
11. **FOR-FR-SGCY** Where the author moves such an item in Synthesis from the Ready status to an option that is before it in the order of the Status field, the orchestrator removes the approval of the item. A move to an option after it keeps the approval.
11. **FOR-FR-MQAK** Where the status is written and the approval is refused, the status stays, and the answer of the operation carries the refusal.
11. **FOR-FR-VFMY** On a GitHub plan, `approve_factory_item` sets the `Status` of an open issue to the resolved Ready status, after the approval is stored, where the issue has no status or a status before Ready in the order of the field. It never moves an issue back from a status after Ready. `revoke_factory_approval` sets the first option of the field where the issue is still at the Ready status. Each reads the status from GitHub before it writes.
11. **FOR-FR-AXWL** Where the approval is stored or removed and the status cannot be written, the approval stays as it is, and the answer carries the error as `status_error`. The same operation again writes the status. Where the Status field has no option that is the Ready status, no status is written and there is no error.
11. **FOR-FR-MNAD** `get_ready_effect(item_id)` answers what the Ready status does for an item now: `status`, the name of the option, `approves`, true where an approval of the item is accepted and the item is not `approved`, and `starts_run`, true where the orchestrator starts a run at once after that approval by FOR-FR-KOML. It uses the status function of FOR-FR-BUXI on a copy of the Factory state, and writes nothing.
12. **FOR-FR-VZGN** The **text** of a task or a defect of the plan is the task that its plan item links, by the task link of `FDL-flow-delivery.md` FDL-FR-TTZZ, or the OpenSpec change that the Factory state links to it. An OpenSpec change link takes the place of a task link.
13. **FOR-FR-SDXP** `link_task_text(item_id, task_text)` links a task by the plan's own task link: a `draftId` written to the Flow file through `PST-project-storage.md`, or the `link_task` edit of `GDP-github-delivery-plan.md` GDP-FR-YBHD. It links an OpenSpec change in the Factory state. It refuses a container item and an ad-hoc item with `not_approvable`.
13. **FOR-FR-KZHC** An **unpublished task** is a task that the Factory state records for one feature and that is not in the plan yet. The record holds the feature, the task, its **order** (FOR-FR-HJIP), and the progress of its plan item (FOR-FR-JWAH). `record_unpublished_task(feature_id, task_id)` records one, and records a pair only once.
13. **FOR-FR-HJIP** In-process `set_task_order(task_id, after)` replaces the order of one unpublished task: the ids of the unpublished tasks, of any feature, and of the tasks and the defects of the plan, that must merge first. An id that names none of them has no effect when the tasks are added to the plan.
13. **FOR-FR-VGKX** In an order, the id of a task that a plan item links as its text stands for that item, also in the answer of `get_factory_state`. So an order between two features holds where the tasks of the first one are in the plan already.
13. **FOR-FR-IHWP** In-process `attach_task(item_id, task_id)` gives a task to one plan item. For a feature, it records the task as unpublished (FOR-FR-KZHC). For a task or a defect with no text, it links the task on the terms of FOR-FR-SDXP. It refuses each other item with `not_approvable` and writes nothing.
13. **FOR-FR-OBVS** `get_factory_state` returns the unpublished tasks as `unpublished`, each with its order and the id of its plan item where that exists. It leaves out a record whose task does not exist or is not `active`, and a record with no progress whose task a plan item links as its text.
13. **FOR-FR-NVRM** `add_feature_tasks(feature_id, plan_revision, order, approve)` adds all unpublished tasks of one feature to the plan. It refuses with `unknown_item`, `not_a_feature`, `delivered_outside`, `nothing_to_create` where the feature has none, `unknown_task` where `order` names another task, `order_cycle` where the order makes a cycle, and `waits_for_left_out` where a task waits for an unpublished task of another feature. A refusal writes nothing.
13. **FOR-FR-EWIO** On a GitHub plan, `add_feature_tasks` creates one plan item for each task, on the terms of GDP-FR-UDOL of `GDP-github-delivery-plan.md`: the task name as the title, the task text as the body, the feature as the parent, and its link lines. It follows the order, and links the task to its plan item (FOR-FR-SDXP).
13. **FOR-FR-JWAH** The record of an unpublished task keeps the instant of its first attempt, the title of each attempt, the issue that was made, and the id of its plan item, until the action ends. A failure stops the action, and the answer names it. The same call again continues on the terms of GDP-FR-LQWE and GDP-FR-RXUD, and makes no second plan item.
13. **FOR-FR-LLEM** After each plan item exists, `add_feature_tasks` adds one `blocks` edge for each id of the order that names a task of the action, or a task or a defect of the plan, on the terms of FOR-FR-TCQT. An edge that the plan holds is not written again.
13. **FOR-FR-FDHE** With `approve` true, `add_feature_tasks` then approves the feature where it is not `approved`, and each new task, on the terms of FOR-FR-QIHM and FOR-FR-VFMY. With `approve` false it approves nothing. Then it removes the records of the feature.
    - *Why:* At the level `next_gate` an approved task starts at once, so its order must exist before its approval.
13. **FOR-FR-GXWP** `go_feature_tasks(feature_id, task_ids, approve)` adds the named unpublished tasks of one feature to the plan with their order, on the terms of FOR-FR-NVRM, and no other one. With `approve` true it then approves each new plan item and sets the level `next_gate` for that item alone. It approves no feature. A task that is in the plan already is not added again, so the same call continues after a failure.
13. **FOR-FR-YVYL** On a plan in a Flow file, `add_feature_tasks` adds all items and edges in one validated write. Each item has the feature as its parent, the task name, the first paragraph of the task text as its description, the link entries of the feature, and its `draftId`. A result that `FGV-flow-graph-validation.md` refuses is `flow_invalid`, and nothing is written.
13. **FOR-FR-HUXS** `link_task_text` refuses an OpenSpec change whose name names no change in `openspec/changes/` of the project with `unknown_change`, and a task id that names no task with `unknown_task`. A refused link writes nothing.
13. **FOR-FR-KNKB** `set_factory_item_profile(item_id, role, profile)` stores the agent profile of one role, `implementation` or `review`, for one task, defect, or ad-hoc item. A `null` profile removes the override, and the item then uses the project stage integration of `AIC-agentic-integrations.md`. It refuses a feature or a container item with `not_approvable`.
13. **FOR-FR-TFKN** A profile change keeps the approval of the item and adds no marker and no gate. The next run of the item uses the profile that is stored when the run starts.
13. **FOR-FR-EXVF** `load_feature_stories(item_id)` returns the stories of a feature (FOR-FR-MKHV) with their `source`: `file` and the path for a Markdown artifact, `file` and no path for the description of a Flow feature, and `issue` and no path for an issue body. A feature with no stories returns empty text. It refuses an item that is not a feature with `not_a_feature`.
13. **FOR-FR-ZNDW** In-process `record_hld_review(item_ids)` stores, for each named item, the current text hash of each HLD part it links (per `HLI-hld-index.md`). It keeps the approval of the item and changes no scope fingerprint. `HLI-hld-index.md` compares each part with the latest hash recorded for the item, by approval or by review.
14. **FOR-FR-BUXI** Each item that is not a milestone or an epic has one **status**, computed by a pure function of the plan, the delivery states of `FDL-flow-delivery.md`, the Factory state, the run states of `GRD-graduation.md`, the autonomy levels, the pause, and the cost gate. The same inputs always give the same statuses.
    - *Why:* the desktop, the phone, and the Factory tools show the same status only when one function computes it from data alone.
15. **FOR-FR-PASU** A feature's status is `dropped` where its delivery state is `dropped`, `shelved` where it is on the shelf, `not_approved` while its approval state is not `approved`, `merged` where each task and defect under it is `merged` or `dropped` and the feature has no unpublished task (FOR-FR-OBVS), and `waiting` in every other case.
16. **FOR-FR-LAQQ** A task or a defect is `dropped` where its delivery state is `dropped`. It is `shelved` where it is on the shelf (FOR-FR-RUMU). It is `not_approved` where it, or the feature that holds it, is not `approved`. It is `no_text` where it has no text. These take precedence, in this order, over every status of FOR-FR-WXPU.
17. **FOR-FR-WXPU** An approved task, defect, or ad-hoc item with a text is: `running`, `awaiting_author`, or `failed` from its latest run (FOR-FR-BMDX); `merged` where its pull request reads `merged`; `awaiting_merge` where that run is `completed` and the pull request is not `merged`; `waiting` while it waits on work that is not finished (FOR-FR-LNWX, FOR-FR-PQUQ); `held` while held; and `ready` otherwise.
17. **FOR-FR-AZFH** A task or a defect whose delivery state is `done` and that has no task record is `merged`. The orchestrator never starts a run for it.
17. **FOR-FR-DQWM** An item of a GitHub plan is **delivered outside the Factory** where it is a feature whose issue is closed or whose Project `Status` is `Done`, compared without case (per `GDP-github-delivery-plan.md` GDP-FR-QGFO). A task or a defect with no task record under such a feature is too. A Flow plan has none. `delivered_outside` of each item says it.
17. **FOR-FR-RBYU** An item delivered outside the Factory is `merged`, or `dropped` where its delivery state is `dropped`. This takes the place of FOR-FR-PASU and of FOR-FR-LAQQ for the item. It is never `ready`, so the orchestrator starts no run for it. `approve_factory_item` refuses it with `delivered_outside` and writes nothing.
18. **FOR-FR-BMDX** A run in `queued`, `working`, `reviewing`, `proving`, `blocked`, or `interrupted` makes its item `running`. A run in `awaiting_author` makes it `awaiting_author`, except where the run rests on a spent pass budget, which makes it `failed`. A run in `failed` makes it `failed`. A `discarded` run counts as no run.
18. **FOR-FR-YIZH** Each task, defect, and ad-hoc item carries its **latest run**: the run id, the run state, the pass number, the phase (`work`, `review`, or `proof`), the proof state of `POD-proof-of-delivery.md` (`attached` for a saved proof that names a source task, `missing`, or none), and the pull request state of `RPR-run-pull-request.md` (`open`, `merged`, `closed`, or none). An item with no run has no latest run.
18. **FOR-FR-OHEK** `get_run_change_facts(run_id)` returns the count of the changed files of a run, the added and the removed lines, the count of the passes, and the state of the checks: `passed`, `failed` with their names, `running`, or `unknown`. It reads the facts of `read_run_facts` and the merge state, and it starts no command that changes a file.
19. **FOR-FR-LNWX** An item **waits on** each item at the `from` end of a `blocks` edge that makes it wait, by the waiting rule of `FGV-flow-graph-validation.md` FGV-FR-PMTY. `waits_on` lists them in edge document order. A task with no edge waits on nothing.
19. **FOR-FR-PQUQ** An item also waits while it, or a container of it, has an open **external blocker** (per `GDP-github-delivery-plan.md` GDP-FR-URZL), or has the Blocked status on the tracker (per `FDL-flow-delivery.md` FDL-FR-SBLQ). `external_waits` lists the external blockers with title and URL, and `blocked_on_tracker` is true for the status. The orchestrator starts no such item.
19. **FOR-FR-XMOT** A plan read that shows the external blocker closed, or another status, ends that wait. The next computation of FOR-FR-MDXF then starts what FOR-FR-KOML starts. A plan read that fails keeps the last known blockers.
19. **FOR-FR-CVHC** While an approved item waits, is held, or is `ready`, the orchestrator reads the GitHub plan again on the schedule of `RPR-run-pull-request.md` RPR-FR-ONCM. So the wait for another project ends, and a new blocker is seen, with no act of the author.
20. **FOR-FR-TXHL** The **queue order** is the order of all tasks, defects, and ad-hoc items: an item comes after each item it waits on, then a higher priority comes first (`high`, `normal`, `low`), then the plan's document order. `get_factory_state` returns it as `order`.
21. **FOR-FR-SPOQ** The **autonomy level** is `step`, `batch`, or `next_gate`. The project level is in the Factory settings and is `step` where unset. A milestone, a feature, a task, and a defect can have a level of their own. An item takes its own level, else the level of its nearest container that has one, else the project level.
22. **FOR-FR-MSQP** `set_factory_autonomy(scope, level)` stores the level of the project or of one plan item in the Factory settings, and returns the state. An item scope with a level of `null` removes the item's own level. An epic is refused with `not_approvable`. Only the author's surface calls it: no agent tool reaches it.
23. **FOR-FR-OCNE** At the levels `step` and `batch`, no run starts unless the author starts it through `start_factory_runs` or `go_factory`. The two levels differ only in what the surfaces offer: one item per start, or a group in one batch decision.
24. **FOR-FR-HZAK** A **free slot** exists where a new run would work at once: the project slot limit is not full, an executor can take a run, and the credentials of the runs can be read (per `GRD-graduation.md` GRD-FR-KPNP). The orchestrator reads it again before each start. Where no slot is free, it makes no branch and enqueues no run.
    - *Why:* a run in the queue has a fixed place and a fixed base, so an item that enters it early keeps an old order and an old base.
24. **FOR-FR-KOML** At the level `next_gate`, the orchestrator starts each `ready` item of that level when a slot is free, in queue order, while the Factory is not paused. It starts only `ready` items, so it stops at each gate: an approval, a run question, a failure, a pull request to merge, the cost gate, and the pause. FOR-FR-GCCA is the exception.
24. **FOR-FR-GCCA** A task, a defect, or an ad-hoc item **waits after a discard** where its task record names a `discarded` run and no run that counts (FOR-FR-BMDX). It keeps its approval, its text, and its task branch, and it is `ready` on the terms of FOR-FR-WXPU. No level starts it: only an act of the author does. `waits_after_discard` says it.
    - *Why:* a discard frees a slot, so a level that starts the item again makes the discard of the author have no effect.
24. **FOR-FR-RQEB** A Go accepts the start (FOR-FR-FJZW) of each item of `seen` that waits after a discard and whose level after the Go is `next_gate`. An approval alone starts no such item.
24. **FOR-FR-UBZD** `preview_factory_go(scope, order)` returns what a **Go** on the scope covers now, with the order that the author set for the unpublished tasks. The scope is a **package** (per `MPR-map-plan-proposals.md`), one feature, one milestone, one release, or a list of tasks, defects, and ad-hoc items. The answer names each item with its scope fingerprint, and writes nothing.
24. **FOR-FR-URID** The preview divides the items: `starts_now`, `waits` with what each one waits on, and `left_out` with a reason: `shelved`, `no_text`, `delivered_outside`, or `finished`. An item whose nearest level after the Go is not `next_gate` waits for the author. The preview also names each task that the Go adds to the plan, the order, each feature that the Go approves, the overlaps, and the merge rule.
24. **FOR-FR-MPXG** `go_factory(scope, plan_revision, seen, order, hold, merge_rule?)` carries out one Go: it accepts the waiting rows of a package, adds the unpublished tasks to the plan on the terms of FOR-FR-NVRM, approves each item of `seen` that is not `approved`, and sets the level `next_gate` for the scope.
24. **FOR-FR-LPUN** `seen` holds each item and each unpublished task that the author saw, with its fingerprint. Where one differs from the current one, `go_factory` refuses with `scope_changed` and names it. The refusal comes before the first write and writes nothing. The fingerprint of the feature of a package also covers the milestone that the package creates.
24. **FOR-FR-DITV** A Go on a package of a defect accepts the defect row and its task row, links the task to the new defect, approves the defect, and sets its level. It adds no other task. `seen`, `approves`, and `starts_now` or `waits` name the defect by the key of its row and never its task row. `creates` is empty.
24. **FOR-FR-GNME** The fingerprint of that key covers the defect row, the task row, and the milestone that the package creates.
24. **FOR-FR-GNRE** A package of the kind task (per `MPR-map-plan-proposals.md` MPR-FR-SDHR) follows each rule of a package of a defect (FOR-FR-DITV, FOR-FR-GNME). `makes` is then `task`.
24. **FOR-FR-FQXE** Where the first row of a package has a ticket that is in the plan, the preview and the Go take its plan item as the item of the package, and show no second item for it. The fingerprint of the row covers the ticket as it was at the proposal.
24. **FOR-FR-RQTB** Where a Go covers several features, it adds a task to the plan only after the tasks that it waits for, also between the features. An order that makes a cycle between features is refused with `order_cycle` before the first write.
24. **FOR-FR-WKUE** `go_factory` refuses with `waits_for_left_out` where a task of `seen` waits for one that is not in the plan and is not in `seen`, also a waiting row of the same plan proposal, or where its feature needs an approval and is not in `seen`. The refusal names the task, comes before the first write, and writes nothing.
24. **FOR-FR-IKPU** A Go approves nothing that `seen` does not name. An item that enters the scope later has the level of the scope and stays `not_approved` until the author approves it.
   - *Why:* a Go can stay in force for months, and it must never start work that the author did not see.
24. **FOR-FR-FVUV** The level is set last, after every task, edge, hold, and approval of the Go exists. A release scope sets the level of each of its milestones, and a list of tasks and defects sets the level of each of them. No level holds for an ad-hoc item, so the Go starts each `ready` one itself. While new runs are paused, it stays `ready`.
24. **FOR-FR-TNRU** The Factory state holds the progress of a Go until it ends. A failure stops it, and the answer names the step and the error. The same call again continues after the last finished step and makes no second item. Another `seen` for the scope replaces a Go that stopped, and what its rows made stays. While a Go runs, each other one is refused with `go_in_progress`.
24. **FOR-FR-RJSG** A Go passes no gate: the pause, the cost gate, a run question, a failure, and the merge rule hold as for each other start. `merge_rule`, where present, is stored for the feature of the scope through `FMR-factory-merge-rule.md`. It is refused with `not_a_feature` for a scope that is no feature and no package of a feature.
24. **FOR-FR-YVJQ** `set_factory_shelf(target, entry)` puts a plan item or an HLD part on the **shelf**, and `null` takes it off. The entry holds an optional note of at most 200 characters and an optional date. The Factory settings store it (per `PSS-project-settings-storage.md`). It refuses an ad-hoc item and an id that names nothing with `unknown_item`.
24. **FOR-FR-RUMU** An item is on the shelf where it, or a container of it, has an entry. The orchestrator starts no run of it, and `start_factory_runs` refuses it with its status. A run in flight continues, and its item keeps the status of the run. The shelf changes no approval. An item that waits on a shelved item keeps waiting.
24. **FOR-FR-RFUY** The date of an entry is a reminder of the brief (per `FBR-factory-brief.md`). It takes nothing off the shelf and starts nothing.
25. **FOR-FR-FJZW** An **accepted start** is an item that the author started while no slot was free, or by FOR-FR-RQEB. The Factory state keeps it, and the answer names it in `queued`. The item stays `ready`, and starts on the terms of FOR-FR-KOML at each level. A run of the item, or the end of its approval, removes the entry.
25. **FOR-FR-HLXI** `waits_for_slot` of an item is true where it is `ready`, only the free slot is missing for a start by FOR-FR-KOML, FOR-FR-FJZW, or FOR-FR-RGWB, the Factory is not paused, and no cost gate holds it. `start_accepted` is true for an accepted start.
25. **FOR-FR-OEMA** `start_factory_runs(item_ids, hold)` starts each named item that is `ready`, in queue order, or accepts its start (FOR-FR-FJZW). It refuses each other item with its status as the reason, and each item with `paused` while the Factory is paused, and with `cost_gate` while a limit of its milestone or release is reached (per `SPL-spend-and-limits.md`).
26. **FOR-FR-RGWB** Each entry of `hold` names an item and the items it is held for. A held item is `held` until each of those items is `merged` or `dropped`. Then the hold ends and the item starts as by `start_factory_runs`. A hold of the Maintainer ends on the terms of FOR-FR-VTAO. A run of the item removes its hold.
    - *Why:* the Go window lets the author hold one overlapping item until the other merges, and that one decision covers the later start.
26. **FOR-FR-QZJR** In-process `hold_item_for(item_id, until)` stores a hold **by the Maintainer** for an item that is `ready` or `waiting`. `until` names 1 to 10 tasks or defects. It refuses each other status of the item with that status, and an unknown id with `unknown_item`. It refuses with `hold_cycle` an item of `until` that is finished, or that waits or is held for the item, also through other items.
26. **FOR-FR-VTAO** Where a hold by the Maintainer ends, the item is `ready` again. It starts only where FOR-FR-KOML or FOR-FR-FJZW starts it. A hold of the author on the same item replaces it.
    - *Why:* the author did not start the item, and an agent starts no work.
26. **FOR-FR-SDCO** `release_factory_hold(item_id)` ends the hold of an item at once, on the terms on which the hold ends by itself. It refuses an item with no hold with `not_held`. Only the author's surface calls it. `held_by` of a held item is `author` or `maintainer`.
27. **FOR-FR-EHHU** A start creates the item's **task branch**: a work stream of `WKS-work-streams.md`, made from the newest head of the base branch (per WKS-FR-QJUL). The run takes that base branch as its `target_branch` (per `RPR-run-pull-request.md` RPR-FR-DKQQ). The task branch is not listed as a work stream of the author, and the Factory uses no stream of the author.
27. **FOR-FR-GKWB** A start operation that makes a task branch refreshes the base one time, before the first branch (per WKS-FR-ZKRD). An operation that starts no item refreshes nothing.
28. **FOR-FR-EXTD** Between the task branch and the run of a start, the orchestrator calls `write_waiting_edits(item_id, stream_id)` of `EDN-edit-destination.md`. Its result never stops the start.
28. **FOR-FR-XJBO** A start enqueues one graduation run of the item's text on its task branch, dispatched at once: `start_graduation` for a task, and the apply run of `OCR-openspec-change-runs.md` for an OpenSpec change. The run queue and the project slot limit of `GRD-graduation.md` decide when it works.
28. **FOR-FR-EMCT** `restart_factory_item(item_id)` starts a new run of an item that is `ready`, `running`, `awaiting_author`, or `failed`, on its task branch. It first discards the latest run of the item where that run is not `completed` and not `discarded`. It refuses each other item with its status, and refuses with `paused` and `cost_gate` as `start_factory_runs` does. A refusal discards nothing.
28. **FOR-FR-AQZL** Where the new run cannot start after the discard, `restart_factory_item` refuses with the error of the start. The old run stays `discarded` and the item becomes `ready`.
28. **FOR-FR-KDSM** `send_back_factory_item(item_id, instruction)` starts a send-back run of the latest run of an item that is `awaiting_merge`, on its task branch, with the author's text (per `GRD-graduation.md` GRD-FR-VKEN). It refuses each other item with its status, a blank text with `blank_instruction`, and refuses with `paused` and `cost_gate` as `start_factory_runs` does.
28. **FOR-FR-NZEI** A restart of an item whose latest run is a send-back run starts the send-back run again with the same text (per `GRD-graduation.md` GRD-FR-UPGC). Where that start is refused, the item becomes `awaiting_merge`, because the completed run is its latest run again.
29. **FOR-FR-BIPY** A **task record** holds the item id, the task branch, each run id of the item in start order, the pull request record of `RPR-run-pull-request.md` RPR-FR-AWLL once it reads `merged`, and how it was merged (per `FMR-factory-merge-rule.md`). `restart_graduation_run`, `restart_factory_item`, `send_back_factory_item`, and a new start of an item add to the same record and keep its task branch.
30. **FOR-FR-QJMR** `pause_factory(reason)` sets the pause with its reason (`author`, `agent`, `cost_gate`, or `failure`) and its instant. While paused, the orchestrator starts no run and `start_factory_runs` starts nothing. Runs in flight continue. A pause while paused keeps the first reason.
31. **FOR-FR-CEUR** `resume_factory()` clears the pause. Only the author's surface calls it: no agent tool reaches it.
32. **FOR-FR-FASX** An item at `awaiting_merge` becomes `merged` when the pull request of its latest run reads `merged` (per `RPR-run-pull-request.md` RPR-FR-AWLL and RPR-FR-ONCM). No operation of this module merges a task branch: `FMR-factory-merge-rule.md` merges the pull request on GitHub, and the pull request is the one route (per RPR-FR-SHYE).
33. **FOR-FR-OANR** A pull request that reads `merged` is recorded in the task record. The stream removal of RPR-FR-SRPD then removes the task branch. A pull request that reads `closed`, and a run with a `pr_note`, keep the item `awaiting_merge` and its task branch.
33. **FOR-FR-VSBY** An **ad-hoc item** is a Factory item of the kind `adhoc`. Its id is `AH-<n>`. It has no plan item, no HLD link, no feature, and no milestone. Its text is the task that the author names at its creation. It never enters the plan, and `off_hld` is true for it.
33. **FOR-FR-DQKL** `add_factory_adhoc_item(task_id, name, openspec_change?)` creates one ad-hoc item and records its approval with the state `approved` in the same write. The fingerprint of the approval is that of FOR-FR-PGML. It returns the item.
33. **FOR-FR-YOFQ** `add_factory_adhoc_item` refuses a task id that names no task with `unknown_task`, a blank name with `blank_name`, and an `openspec_change` that is not a valid change name with `invalid_change_name`. A blank `openspec_change` means none. A refused call writes nothing.
33. **FOR-FR-PXKT** `add_factory_adhoc_item` refuses a task that is already an ad-hoc item with `task_already_adhoc`. It refuses a task that a live run holds with `task_locked_by_graduation`. A refused call writes nothing.
33. **FOR-FR-XWNB** Only the author's surface calls `add_factory_adhoc_item`. No agent tool creates or approves an ad-hoc item. No queue proposal and no plan proposal names one.
33. **FOR-FR-JZSS** The Factory state holds the ad-hoc items as the list `adhoc`, in creation order, each as `{ id, name, draftId, openspec_change, created_at }`. The id `AH-<n>` takes n as the highest number that an ad-hoc item holds, plus 1.
33. **FOR-FR-HYDQ** The approval rules of a task apply to an ad-hoc item, with no feature approval gate: FOR-FR-NYEM, FOR-FR-LPTX, FOR-FR-QIHM, and FOR-FR-WGVT. A change of the task text makes the item `scope_changed`. Its autonomy level is the project level.
33. **FOR-FR-SJGA** An ad-hoc item waits on nothing and has the priority `normal`. In the queue order it follows the plan items of the same priority, in creation order. A queue change that names an ad-hoc item is refused with `unknown_item`.
33. **FOR-FR-AIUJ** `start_factory_runs` starts an approved ad-hoc item as it starts a task. The pause and the concurrency limit of `GRD-graduation.md` apply to it. No milestone limit or release limit applies, because it has no milestone. The run uses `openspec_change` as the change name of `start_graduation` where the item has one, and ends in a pull request (per RPR-FR-SOHA).
34. **FOR-FR-DBTP** `preview_queue_change(change)` applies the change to a copy of the plan and returns the new queue order, the overlaps that it adds and removes (per `FOA-flow-overlap-analysis.md`), and the items whose approval it resets. It writes nothing.
34. **FOR-FR-TNQM** The preview also returns `overlaps`: every overlap of the plan after the change. A preview of an empty change therefore returns the overlaps of the current plan, and no added or removed overlap.
35. **FOR-FR-BBHQ** A queue change is a list of steps, applied in list order. A step adds or removes a `blocks` edge or an external blocker, sets a priority, sets the release of a milestone or a defect, or moves a task, defect, or feature to another container. A change whose result `FGV-flow-graph-validation.md` refuses is refused whole with `flow_invalid` and its report.
35. **FOR-FR-DFYJ** A queue change never creates or removes a plan item. A new feature, task, defect, or milestone enters the plan through a plan proposal of `MPR-map-plan-proposals.md`, which the author accepts row by row.
36. **FOR-FR-TCQT** `apply_queue_change(change, plan_revision)` writes all steps of the change to the plan: to the Flow file through `PST-project-storage.md` in one write, or through the edits of `GDP-github-delivery-plan.md` in step order. A queue change resets no approval, because it changes no scope fingerprint.
37. **FOR-FR-STSU** A **queue proposal** is a queue change that an agent proposes through `../tools/FTL-factory-tools.md`. The Factory state keeps each one with its agent, the comment that carries the agent's reason, and the plan revision it was made against. `get_factory_state` returns the proposals that wait for a decision.
38. **FOR-FR-JNZO** `decide_queue_proposal(proposal_id, decision, plan_revision)` accepts or rejects one proposal. An accept applies the change as `apply_queue_change` does, and a reject writes nothing to the plan. Each decision removes the proposal. Only the author's surface calls it.
38. **FOR-FR-QLXC** The Factory state keeps, for the last 100 decided queue proposals, the id, the comment, and whether the author accepted it. `get_factory_state` does not return them. An agent reads the decision in the discussion (per `../tools/MRT-memory-tools.md` MRT-FR-YMRU).
38. **FOR-FR-NZVU** `get_factory_state` returns the **role slots** `planning`, `floor`, `reconcile`, and `architecture`, each resolved to an agent id: the agent that the Factory settings name, or the default agent of `FDS-factory-discussions.md` FDS-FR-DIKX where the slot is unset. A slot whose agent is not available is `null`.
39. **FOR-FR-MDXF** On project open, on `slot_freed` (per `GRD-graduation.md` GRD-FR-FSQF), and on each `"graduation run changed"`, `"delivery source changed"`, `"github delivery plan changed"`, `"tasks changed"`, and change of the plan's Flow file, the orchestrator computes the statuses again, starts what FOR-FR-KOML and FOR-FR-RGWB start, and emits `"factory changed"` where a status, the revision, the `delivered_outside` mark of an item, or the `unpublished` list (FOR-FR-OBVS) changed.
39. **FOR-FR-NUTN** The orchestrator does the same on `"task prompt changed"`, and it also emits `"factory changed"` where the set of old coverage results changed (per `TCV-task-coverage.md` TCV-FR-YRVD).
39. **FOR-FR-FHCP** Each computation gives the changes of status to the journal of `FBR-factory-brief.md`. A journal that cannot be written logs one `WARN` record and changes no status and no start.
40. **FOR-FR-VCOV** After a restart, the orchestrator reads the Factory state and the run records, and continues: a run that was in flight belongs to its task record again, and the orchestrator starts no run of an item twice.
41. **FOR-FR-PSZE** No operation of this module approves, gives a Go, starts, or resumes on behalf of an agent, and no agent sets a level or the shelf. A status that an agent proposes approves nothing before the author accepts it. Only `pause_factory` with the reason `agent` and the hold of FOR-FR-QZJR change what the orchestrator starts on behalf of an agent.
42. **FOR-FR-KQRA** `get_factory_settings()` returns the Factory settings of `PSS-project-settings-storage.md` PSS-FR-MOQI with defaults applied. `set_factory_settings(settings)` stores the HLD files, the components, the role slots, the proof setting, and the wake-up of the Maintainer, and refuses with the error of PSS-FR-YIKN where a value is not valid.
43. **FOR-FR-HWEL** Each operation logs its start, its outcome, its counts, and every error, handled ones included, through `LGC-logging.md`. No record carries an item name, a description, a prompt, or an agent message.
44. **FOR-FR-AXZY** Each operation refuses with `no_project_open` when no project is open, and logs the refusal.

## Contract surface
### Tauri commands
- `"get factory state"` → `get_factory_state()` → `FactoryState`. Invoked by `../ui/PRL-project-line.md`, `../ui/DCC-decision-cards.md`, `../ui/WQU-work-queue.md`, `../ui/BTD-batch-decision.md`, `../ui/HLE-hld-editor.md`, `../ui/HPN-hld-panel.md`, `../ui/RMP-roadmap-proposal.md`, `../ui/FFL-factory-floor.md`, `../ui/MIV-map-issue-view.md`, and in-process by `DIB-decision-inbox.md` and `../tools/FTL-factory-tools.md`.
- `"approve factory item (item_id, plan_revision)"` → `approve_factory_item(item_id, plan_revision)` → `ApprovalAnswer`. Invoked by `../ui/RMP-roadmap-proposal.md`, `../ui/CRA-task-approval.md`, and `../ui/WQU-work-queue.md`.
- `"revoke factory approval (item_id)"` → `revoke_factory_approval(item_id)` → `ApprovalAnswer`. Invoked by `../ui/RMP-roadmap-proposal.md` and `../ui/CRA-task-approval.md`.
- `"get ready effect (item_id)"` → `get_ready_effect(item_id)` → `ReadyEffect`. Invoked by `../ui/MIV-map-issue-view.md`.
- `"link task (item_id, task_text)"` → `link_task_text(item_id, task_text)` → `FactoryItem`. Invoked by `../ui/CRA-task-approval.md`.
- `"go feature tasks (feature_id, task_ids, approve)"` → `go_feature_tasks(feature_id, task_ids, approve)` → `FeatureTasksAnswer`. Invoked by `../ui/DPR-dashboard-proposal-review.md`, and in-process by `RNF-run-notes-and-follow-ups.md`.
- `"create feature tasks (feature_id, plan_revision, order, approve)"` → `add_feature_tasks(feature_id, plan_revision, order, approve)` → `FeatureTasksAnswer`. Invoked by `../ui/CRA-task-approval.md`.
- `"set factory autonomy (scope, level)"` → `set_factory_autonomy(scope, level)` → `FactoryState`. Invoked by `../ui/PRL-project-line.md` and `../ui/SET-project-settings.md`.
- `"preview factory go (scope, order)"` → `preview_factory_go(scope, order)` → `GoPreview`. Invoked by `../ui/BTD-batch-decision.md`.
- `"go factory (scope, plan_revision, seen, order, hold, merge_rule)"` → `go_factory(scope, plan_revision, seen, order, hold, merge_rule?)` → `GoAnswer`. Invoked by `../ui/BTD-batch-decision.md`.
- `"set factory shelf (target, entry)"` → `set_factory_shelf(target, entry)` → `FactoryState`. Invoked by `../ui/WQU-work-queue.md`, `../ui/RMP-roadmap-proposal.md`, and `../ui/HPN-hld-panel.md`.
- `"start factory runs (item_ids, hold)"` → `start_factory_runs(item_ids, hold)` → `StartResult`. Invoked by `../ui/WQU-work-queue.md` and `../ui/BTD-batch-decision.md`.
- `"release factory hold (item_id)"` → `release_factory_hold(item_id)` → `FactoryState`. Invoked by `../ui/WQU-work-queue.md`.
- `"get run change facts (run_id)"` → `get_run_change_facts(run_id)` → `{ files, added, removed, passes, checks }` (FOR-FR-OHEK). Error `unknown_run`. Invoked by `../ui/DCC-decision-cards.md`.
- `"restart factory item (item_id)"` → `restart_factory_item(item_id)` → `{ run_id }`. Invoked by `../ui/FRT-factory-run-tab.md` and `../ui/DCC-decision-cards.md`.
- `"send back factory item (item_id, instruction)"` → `send_back_factory_item(item_id, instruction)` → `{ run_id }`. Invoked by `../ui/MGD-merge-decision.md`.
- `"pause factory (reason)"` → `pause_factory(reason)` → `FactoryState`. Invoked by `../ui/PRL-project-line.md`, in-process by `SPL-spend-and-limits.md`, and by `../tools/FTL-factory-tools.md` with the reason `agent`.
- `"resume factory"` → `resume_factory()` → `FactoryState`. Invoked by `../ui/PRL-project-line.md`.
- `"set factory item profile (item_id, role, profile)"` → `set_factory_item_profile(item_id, role, profile)` → `FactoryItem`. Invoked by `../ui/CRA-task-approval.md`.
- `"load feature stories (item_id)"` → `load_feature_stories(item_id)` → `FeatureStories`. Invoked by `../ui/RMP-roadmap-proposal.md`.
- `"add factory adhoc item (task id, name, openspec change)"` → `add_factory_adhoc_item(task_id, name, openspec_change?)` → `FactoryItem`. Invoked by `../ui/GSD-graduation-start-dialog.md`.
- `"preview queue change (change)"` → `preview_queue_change(change)` → `QueuePreview`. Invoked by `../ui/WQU-work-queue.md` and `../ui/FFL-factory-floor.md`.
- `"apply queue change (change, plan_revision)"` → `apply_queue_change(change, plan_revision)` → `FactoryState`. Invoked by `../ui/WQU-work-queue.md`.
- `"decide queue proposal (proposal_id, decision, plan_revision)"` → `decide_queue_proposal(proposal_id, decision, plan_revision)` → `FactoryState`. Invoked by `../ui/FFL-factory-floor.md`.
- `"get factory settings"` → `get_factory_settings()` → `FactorySettings`. Invoked by `../ui/SET-project-settings.md`.
- `"set factory settings (settings)"` → `set_factory_settings(settings)` → `FactorySettings`. Invoked by `../ui/SET-project-settings.md`.

### In-process
- `record_queue_proposal(proposal)` → `proposal_id`: FOR-FR-STSU. Called by `../tools/FTL-factory-tools.md` only.
- `hold_item_for(item_id, until)` → `()`: FOR-FR-QZJR. Called by `MNT-maintainer.md` only.
- `slot_freed()` → `()`: FOR-FR-MDXF. Called by `GRD-graduation.md` only.
- `record_hld_review(item_ids)` → `()`: FOR-FR-ZNDW. Called by `RCN-reconcile.md`.
- `record_unpublished_task(feature_id, task_id)` → `()`: FOR-FR-KZHC. Called by `RNF-run-notes-and-follow-ups.md` and by `attach_task`.
- `follow_status(item_id, before, after)` → the refusal of the approval, or none: FOR-FR-JNUT, FOR-FR-SGCY. Called by `GDP-github-delivery-plan.md` and `MPR-map-plan-proposals.md`.
- `attach_task(item_id, task_id)` → `()`: FOR-FR-IHWP. Called by `MPR-map-plan-proposals.md` and `DCP-task-change-proposals.md`.
- `set_task_order(task_id, after)` → `()`: FOR-FR-HJIP. Called by `MPR-map-plan-proposals.md` and `DCP-task-change-proposals.md`.

### Events
- `"factory changed"` — payload `{ revision }` (FOR-FR-MDXF).

```
FactoryState {
  plan_revision,      // FOR-FR-UTFO
  autonomy: { project: Level, items: { item_id, level: Level }[] },
  merge_rule: { project: MergeRule, features: { item_id, rule: MergeRule }[] },   // FMR-factory-merge-rule.md
  shelf: ShelfEntry[],
  gos: { scope: GoScope, step: GoStep, error }[],  // each Go that is not complete (FOR-FR-TNRU); error: the code, or null
  paused,             // { reason: "author" | "agent" | "cost_gate" | "failure", at } | null
  items: FactoryItem[],
  order,              // task and defect ids in queue order (FOR-FR-TXHL)
  queue_proposals: { id, change: QueueChange, agent_id, comment_ref, plan_revision, at }[],
  unpublished: { feature_id, task_id, after: id[], item_id }[],   // FOR-FR-OBVS; item_id: null while the task is not in the plan
  roles               // { planning, floor, reconcile, architecture }: agent id | null (FOR-FR-NZVU)
}
Level = "step" | "batch" | "next_gate"

FactoryItem {
  item_id, kind,                 // "feature" | "task" | "defect" | "adhoc"
  name,                          // the name of an ad-hoc item; null for a plan item
  approval,                      // "proposed" | "approved" | "scope_changed"
  approved_at,                   // or null
  task_text,                     // { kind: "task", task_id } | { kind: "openspec", change } | null
  task_branch,                   // branch name, or null
  runs,                          // run ids in start order
  status,                        // "not_approved" | "no_text" | "shelved" | "waiting" | "ready"
                                 // | "held" | "running" | "awaiting_author" | "failed" | "awaiting_merge"
                                 // | "merged" | "dropped"
  waits_on,                      // item ids (FOR-FR-LNWX)
  external_waits,                // { title, url }[], the open external blockers (FOR-FR-PQUQ)
  blocked_on_tracker,            // true for the Blocked status (FOR-FR-PQUQ)
  merge,                         // MergeState of FMR-factory-merge-rule.md in awaiting_merge, else null
  merged_by,                     // "rule" | "author" where the application merged it (FMR-FR-HXTN), else null
  held_for,                      // item ids, or empty
  held_by,                       // "author" | "maintainer" for a held item, else null (FOR-FR-SDCO)
  waits_for_slot,                // true where only a free slot is missing (FOR-FR-HLXI)
  start_accepted,                // true for an accepted start (FOR-FR-FJZW)
  waits_after_discard,           // true where only the author starts it again (FOR-FR-GCCA)
  hld,                           // link entries of the item, its own or its feature's
  linked,                        // names of the HLD parts that the item links (HLI-FR-RIGY)
  off_hld,                       // true where no link line and no HLD reference gives it a link (HLI-FR-RIGY)
  delivered_outside,             // true for an item delivered outside the Factory (FOR-FR-DQWM)
  level,                         // the effective autonomy level
  profiles,                      // { implementation, review }: the item's own override, or null each
  latest_run                     // { run_id, state, pass, phase: "work" | "review" | "proof",
                                 //   proof: "attached" | "missing" | null,
                                 //   pull_request: "open" | "merged" | "closed" | null } | null
}
Role = "implementation" | "review"
ApprovalAnswer = FactoryItem with status_error   // { code, message }, absent where there is none (FOR-FR-AXWL)
ReadyEffect { status, approves, starts_run }     // status: the option name, or null (FOR-FR-MNAD)
FeatureStories { text, source: "file" | "issue", path }   // path is null for "issue"

TaskOrder { task_id, after: id[] }      // an entry of `order`; a task with no entry keeps its stored order
FeatureTasksAnswer {
  tasks: { task_id, item_id }[],                // item_id: null where the task is not in the plan yet
  complete,                                      // true where the whole action ended
  error,                                         // { code, message, task_id } | null (FOR-FR-JWAH)
  status_error                                   // the first one of the approvals, or null (FOR-FR-AXWL)
}

ShelfTarget = { kind: "item", item_id } | { kind: "hld_feature", feature_id }   // feature_id: the name of an HLD part
ShelfEntry { target: ShelfTarget, note: string | null, until: string | null, at }   // until: YYYY-MM-DD

GoScope =
  | { kind: "package", discussion_id, proposal_id, row_key,   // row_key: the feature or the defect row
      edits: { row_key, edits: RowEdits }[] }
  | { kind: "feature", item_id } | { kind: "milestone", item_id }
  | { kind: "release", name } | { kind: "items", item_ids: id[] }
Seen = { id, fingerprint }[]                      // id: item id, task id, or the row key of a package
GoPreview {
  scope, plan_revision, seen: Seen,
  approves: id[],
  makes: "feature" | "defect" | "task" | null,             // what the package makes; null for another scope
  ticket: number | null,                          // the ticket that a package takes
  creates: { id, task_id, name, feature_id, after: id[] }[],   // id: the task id, or the row key of a package; task_id: null until the row is accepted
  starts_now: id[], waits: { id, on: { kind: "item" | "external" | "author", id, label }[] }[],   // on.id: null outside the plan; the label of "author" is the level
  left_out: { id, reason: "shelved" | "no_text" | "delivered_outside" | "finished" }[],
  overlaps: Overlap[], merge_rule, level_before
}
GoAnswer {
  complete,
  step,               // GoStep | null; the step that stopped
  error,              // { code, message, id } | null
  status_error,       // the first status that GitHub did not take (FOR-FR-AXWL), or null
  state: FactoryState
}
GoStep = "package" | "tasks" | "holds" | "merge_rule" | "approvals" | "level"

StartResult { started: item_id[], queued: item_id[], held: item_id[], refused: { item_id, reason }[] }
Hold = { item_id, until: item_id[] }

QueueChange = QueueStep[]     // applied in list order (FOR-FR-BBHQ)
QueueStep =
  | { kind: "add_edge", from, to }
  | { kind: "remove_edge", from, to }
  | { kind: "add_external_blocker", item_id, url }
  | { kind: "remove_external_blocker", item_id, url }
  | { kind: "set_priority", item_id, priority: "high" | "normal" | "low" }
  | { kind: "set_release", item_id, release: string | null }
  | { kind: "move", item_id, container_id }

QueuePreview { order, overlaps: Overlap[], added_overlaps: Overlap[], removed_overlaps: Overlap[], approvals_reset: item_id[] }

AdhocItem { id, name, draftId, openspec_change, created_at }   // the `adhoc` list of the Factory state (FOR-FR-JZSS); openspec_change: or null

FactorySettings {
  hld_paths,          // project-relative paths, or null while unset (PSS-FR-GIIE gives the default)
  components,         // { name, path }[]
  roles,              // { planning, floor, reconcile, architecture }: agent id | null
  proof_of_delivery,  // boolean
  maintainer_acts,    // boolean (MNT-FR-RWWD)
  autonomy,           // Level
  item_autonomy,      // { item_id, level }[]
  merge_rule          // MergeRule of the project
}
```

Errors are typed: `no_project_open`, `stale_plan`, `scope_changed`, `go_in_progress`, `waits_for_left_out`, `note_too_long`, `date_invalid`, `not_approvable`, `no_text`, `unknown_item`, `unknown_change`, `unknown_task`, `task_already_adhoc`, `task_locked_by_graduation`, `blank_name`, `invalid_change_name`, `paused`, `cost_gate`, `not_held`, `hold_cycle`, `flow_invalid` with the report of `FGV-flow-graph-validation.md`, `unknown_proposal`, `not_a_feature`, `delivered_outside`, `nothing_to_create`, `order_cycle`, `factory_settings_invalid`, and every error of `GDP-github-delivery-plan.md`, `WKS-work-streams.md`, and `RPR-run-pull-request.md` that an operation passes on.

This module reads the plan through `DSR-delivery-source.md`, `GDP-github-delivery-plan.md`, and `FDL-flow-delivery.md`; starts runs through `GRD-graduation.md` and `OCR-openspec-change-runs.md`; makes task branches through `WKS-work-streams.md`; reads the pull request state of each run through `RPR-run-pull-request.md`; reads and writes its settings through `PSS-project-settings-storage.md`; and writes its state through `FSA-filesystem-access.md`.

## Non-functional requirements
- The status function reads no file and contacts no network. It answers for a plan of several hundred items fast enough to run on each event without a delay that the author sees.
- The Factory state holds no plan item name, description, prompt, or agent message. The name of an ad-hoc item is the one name it holds.
- One project has one orchestrator in one process at a time.
