# Factory orchestrator

**Spec code:** `FOR`

## Intent
The Factory orchestrator is the deterministic code in the core that decides when approved work may start. It keeps the approval of each feature and each change request, the link from each plan item to its change request, runs, and task branch, the autonomy level, and the pause. From these and the delivery plan it computes the status of each item, and it gives the eligible change requests to the run queue of `GRD-graduation.md`. It is not an AI agent, and it never runs an agent. The desktop, the Factory tools of agents (`../tools/FTL-factory-tools.md`), and a remote client call the same operations, so each one obeys the same rules. Out of scope: how a run executes (`GRD-graduation.md`), the HLD index (`HLI-hld-index.md`), the decision inbox (`DIB-decision-inbox.md`), and spend and limits (`SPL-spend-and-limits.md`).

## Functional requirements
1. **FOR-FR-SREF** The orchestrator reads the project's delivery plan through `DSR-delivery-source.md`: a Flow file, or a GitHub Project through `GDP-github-delivery-plan.md`. It keeps no copy of the plan. Items, edges, priorities, releases, and HLD citations come from the plan alone.
2. **FOR-FR-UTFO** The **plan revision** is the sha256 of the plan's Flow document as the orchestrator read it. `get_factory_state` returns it. Each operation that names a `plan_revision` compares it with the current revision first, and refuses with `stale_plan` where they differ. A refused operation writes nothing.
3. **FOR-FR-NBWQ** The **Factory state** of a project is one file in the folder of the project in `~/.synthesis`, beside the run store of `GRS-graduation-run-log-storage.md`. Each write replaces the whole file atomically through `FSA-filesystem-access.md`. The state survives a restart of the application.
4. **FOR-FR-KXZU** The Factory state holds the approvals, the recorded HLD hashes, the change request links of OpenSpec changes, the unpublished change requests, the agent profile overrides, the task records, the pause, the holds, and the queue proposals. It holds no plan item, no edge, no priority, and no setting.
5. **FOR-FR-NYEM** An **approval** records the item id, the **scope fingerprint** of the item at the time of approval, the text hash of each HLD feature the item cites (per `HLI-hld-index.md`), and the instant. Only `approve_factory_item` writes an approval.
6. **FOR-FR-MKHV** The scope fingerprint of a feature is the sha256 of its name, its description, its stories, and its HLD citation. The stories of a Flow feature are the text of its first Markdown artifact, or its description where it has none. The stories of a GitHub feature are its issue body, which is its description.
7. **FOR-FR-PGML** The scope fingerprint of a task or a defect is the sha256 of its name and the text of its change request: the prompt checksum of its draft, or the sha256 of the files of its OpenSpec change.
8. **FOR-FR-NUES** The order of items, the edges, the priority, the milestone or release of an item, and the agent profiles of an item are not part of its scope fingerprint. A change to them keeps the approval.
9. **FOR-FR-LPTX** An item's **approval state** is `approved` where an approval exists and its fingerprint equals the current fingerprint, `scope_changed` where an approval exists and the fingerprints differ, and `proposed` where no approval exists.
10. **FOR-FR-QIHM** `approve_factory_item(item_id, plan_revision)` approves a feature, a task, or a defect. It refuses a milestone or an epic with `not_approvable`, and a task or a defect with no change request with `no_change_request`. An approval of an item in the state `scope_changed` replaces the old approval.
11. **FOR-FR-WGVT** `revoke_factory_approval(item_id)` removes the approval of the item. A run of the item that already started continues. A task or a defect of a feature whose approval is revoked cannot start a new run.
12. **FOR-FR-VZGN** The **change request** of a task or a defect is its draft, by the draft link of `FDL-flow-delivery.md` FDL-FR-TTZZ, or the OpenSpec change that the Factory state links to it. An OpenSpec change link takes the place of a draft link.
13. **FOR-FR-SDXP** `link_change_request(item_id, change_request)` links a draft by the plan's own draft link: a `draftId` written to the Flow file through `PST-project-storage.md`, or the `link_draft` edit of `GDP-github-delivery-plan.md` GDP-FR-YBHD. It links an OpenSpec change in the Factory state. It refuses a container item with `not_approvable`.
13. **FOR-FR-KZHC** An **unpublished change request** is a draft that the Factory state records for one feature and that no plan item links yet. `record_unpublished_change_request(feature_id, draft_id)` records one, and records a pair only once.
13. **FOR-FR-OBVS** `get_factory_state` returns the unpublished change requests as `unpublished`. It leaves out a record whose draft does not exist or is not `active`, and a record whose draft a plan item links as its change request.
13. **FOR-FR-NVRM** `publish_change_request(feature_id, draft_id)` refuses with `unknown_item` where the plan has no such item, with `not_a_feature` where the item is not a feature, and with `unknown_draft` where the draft is not an unpublished change request of that feature. On a plan in a Flow file it refuses with `publish_unsupported`. A refusal writes nothing.
13. **FOR-FR-EWIO** On a GitHub plan, `publish_change_request` creates a task through `create_item` of `GDP-github-delivery-plan.md` GDP-FR-UDOL: the draft name as the title, the prompt as the body, the feature as the parent, and the HLD ids that the feature cites. It then links the draft to the new task on the terms of FOR-FR-SDXP, removes the record, and returns the new `FactoryItem`.
13. **FOR-FR-JWAH** Where the task is created and its draft link fails, `publish_change_request` removes the record and refuses with `link_failed`, which names the item id of the new task.
13. **FOR-FR-HUXS** `link_change_request` refuses an OpenSpec change whose name names no change in `openspec/changes/` of the project with `unknown_change`, and a draft id that names no draft with `unknown_draft`. A refused link writes nothing.
13. **FOR-FR-KNKB** `set_factory_item_profile(item_id, role, profile)` stores the agent profile of one role, `implementation` or `review`, for one task or defect. A `null` profile removes the override, and the item then uses the project stage integration of `AIC-agentic-integrations.md`. It refuses a feature or a container item with `not_approvable`.
13. **FOR-FR-TFKN** A profile change keeps the approval of the item and adds no marker and no gate. The next run of the item uses the profile that is stored when the run starts.
13. **FOR-FR-EXVF** `load_feature_stories(item_id)` returns the stories of a feature (FOR-FR-MKHV) with their `source`: `file` and the path for a Markdown artifact, `file` and no path for the description of a Flow feature, and `issue` and no path for an issue body. A feature with no stories returns empty text. It refuses an item that is not a feature with `not_a_feature`.
13. **FOR-FR-ZNDW** In-process `record_hld_review(item_ids)` stores, for each named item, the current text hash of each HLD feature it cites (per `HLI-hld-index.md`). It keeps the approval of the item and changes no scope fingerprint. `HLI-hld-index.md` compares each feature with the latest hash recorded for the item, by approval or by review.
14. **FOR-FR-BUXI** Each item that is not a milestone or an epic has one **status**, computed by a pure function of the plan, the delivery states of `FDL-flow-delivery.md`, the Factory state, the run states of `GRD-graduation.md`, the autonomy levels, the pause, and the cost gate. The same inputs always give the same statuses.
    - *Why:* the desktop, the phone, and the Factory tools show the same status only when one function computes it from data alone.
15. **FOR-FR-PASU** A feature's status is `not_approved` while its approval state is not `approved`, `dropped` where its delivery state is `dropped`, `merged` where each task and defect under it is `merged` or `dropped`, and `waiting` in every other case.
16. **FOR-FR-LAQQ** A task or a defect is `dropped` where its delivery state is `dropped`. It is `not_approved` where it, or the feature that holds it, is not `approved`. It is `no_change_request` where it has no change request. These take precedence, in this order, over every status of FOR-FR-WXPU.
17. **FOR-FR-WXPU** An approved task or defect with a change request is: `running`, `awaiting_author`, or `failed` from its latest run (FOR-FR-BMDX); `awaiting_merge` where that run is `completed` and its branch is not merged; `merged` where its branch is merged; `waiting` while an item it waits on is not `merged` or `dropped`; `held` while it is held; and `ready` otherwise.
17. **FOR-FR-AZFH** A task or a defect whose delivery state is `done` and that has no task record is `merged`. The orchestrator never starts a run for it.
18. **FOR-FR-BMDX** A run in `queued`, `working`, `reviewing`, `proving`, `blocked`, or `interrupted` makes its item `running`. A run in `awaiting_author` makes it `awaiting_author`, except where the run rests on a spent pass budget, which makes it `failed`. A run in `failed` makes it `failed`. A `discarded` run counts as no run.
18. **FOR-FR-YIZH** Each task and defect carries its **latest run**: the run id, the run state, the pass number, the phase (`work`, `review`, or `proof`), and the proof state of `POD-proof-of-delivery.md` (`attached`, `missing`, or none). An item with no run has no latest run.
19. **FOR-FR-LNWX** An item **waits on** each item at the `from` end of a `blocks` edge that makes it wait, by the waiting rule of `FGV-flow-graph-validation.md` FGV-FR-PMTY. `waits_on` lists them in edge document order. A task with no edge waits on nothing.
20. **FOR-FR-TXHL** The **queue order** is the order of all tasks and defects: an item comes after each item it waits on, then a higher priority comes first (`high`, `normal`, `low`), then the plan's document order. `get_factory_state` returns it as `order`.
21. **FOR-FR-SPOQ** The **autonomy level** is `step`, `batch`, or `next_gate`. The project level is in the Factory settings and is `step` where unset. A milestone can have its own level. An item takes the level of its nearest milestone ancestor that has one, and the project level otherwise.
22. **FOR-FR-MSQP** `set_factory_autonomy(scope, level)` stores the level of the project or of one milestone in the Factory settings, and returns the state. A milestone scope with a level of `null` removes the milestone's own level. Only the author's surface calls it: no agent tool reaches it.
23. **FOR-FR-OCNE** At the levels `step` and `batch`, no run starts unless the author starts it through `start_factory_runs`. The two levels differ only in what the surfaces offer: one item per start, or a group in one batch decision.
24. **FOR-FR-KOML** At the level `next_gate`, the orchestrator starts each `ready` item of that level as soon as it is `ready`, in queue order, while the Factory is not paused. It starts nothing that is not `ready`, so it stops at each gate: an approval, a run question, a failure, a merge, the cost gate, and the pause.
25. **FOR-FR-OEMA** `start_factory_runs(item_ids, hold)` starts each named item that is `ready`, in queue order. It refuses each other item with its status as the reason, and refuses each item with `paused` while the Factory is paused, and with `cost_gate` while a limit of its milestone or release is reached (per `SPL-spend-and-limits.md`).
26. **FOR-FR-RGWB** Each entry of `hold` names an item and the items it is held for. A held item is `held` until each of those items is `merged` or `dropped`. Then the hold ends and the item starts as `start_factory_runs` would start it.
    - *Why:* the batch decision lets the author hold one overlapping item until the other merges, and that one decision covers the later start.
27. **FOR-FR-EHHU** A start creates the item's **task branch**: a temporary work stream of `WKS-work-streams.md`, made from the head of the base branch at the moment of the start. The task branch is not listed as a work stream of the author, and the Factory uses no stream of the author.
28. **FOR-FR-XJBO** A start enqueues one graduation run of the item's change request on its task branch, dispatched at once: `start_graduation` for a draft, and the apply run of `OCR-openspec-change-runs.md` for an OpenSpec change. The run queue and the project slot limit of `GRD-graduation.md` decide when it works.
29. **FOR-FR-BIPY** A **task record** holds the item id, the task branch, each run id of the item in start order, and the merge commit once merged. `restart_graduation_run` and a new start of a `failed` item add to the same record and keep its task branch.
30. **FOR-FR-QJMR** `pause_factory(reason)` sets the pause with its reason (`author`, `agent`, `cost_gate`, or `failure`) and its instant. While paused, the orchestrator starts no run and `start_factory_runs` starts nothing. Runs in flight continue. A pause while paused keeps the first reason.
31. **FOR-FR-CEUR** `resume_factory()` clears the pause. Only the author's surface calls it: no agent tool reaches it.
32. **FOR-FR-FASX** `merge_factory_task(item_id, publication)` merges an `awaiting_merge` item's task branch into the base branch through `merge_work_stream` of `WKS-work-streams.md` WKS-FR-GKPX, with its main branch write check. It refuses each other item with its status.
33. **FOR-FR-OANR** A merge that returns `merged` records the merge commit in the task record and removes the task branch. A merge that returns `conflicted` keeps the item `awaiting_merge` and returns the id of the merge run. A refused write returns `main_branch_write_unconfirmed` and changes nothing.
33. **FOR-FR-UXLQ** The refusal `main_branch_write_unconfirmed` carries the guard of the branch that needs the confirmation, in the form of `../ui/MBW-main-branch-write.md` MBW-FR-YSMC. After the author confirms, the same call merges again and skips each write that is already `merged`.
33. **FOR-FR-CIIC** Each merge answer and each merge refusal carries `writes`: one entry for each main branch that the merge writes, in merge order, with the repository, the branch, the count of changed files, and the state `pending`, `merged`, or `failed` with its reason. A merge of no submodule has one entry.
33. **FOR-FR-QWBR** A failure in a member write refuses the merge with `member_conflict`, `member_not_checked_out`, `member_commits_missing`, `detached_head`, or `base_not_checked_out`, with its reason and the `writes` rows. It starts no merge run and reverts nothing. A conflict in the main repository starts a merge run, as FOR-FR-OANR says.
33. **FOR-FR-HWCT** A merge that returns `nothing_to_merge` records the item as merged with no merge commit and removes the task branch, because the base branch already holds its work.
34. **FOR-FR-DBTP** `preview_queue_change(change)` applies the change to a copy of the plan and returns the new queue order, the overlaps that it adds and removes (per `FOA-flow-overlap-analysis.md`), and the items whose approval it resets. It writes nothing.
34. **FOR-FR-TNQM** The preview also returns `overlaps`: every overlap of the plan after the change. A preview of an empty change therefore returns the overlaps of the current plan, and no added or removed overlap.
35. **FOR-FR-BBHQ** A queue change is a list of steps, applied in list order. A step adds or removes a `blocks` edge, sets the priority of an item, sets the release of a milestone or a defect, or moves a task, defect, or feature to another container. A change whose result `FGV-flow-graph-validation.md` refuses is refused whole with `flow_invalid` and its report.
35. **FOR-FR-DFYJ** A queue change never creates or removes a plan item. A new feature, task, defect, or milestone enters the plan through a plan proposal of `MPR-map-plan-proposals.md`, which the author accepts row by row.
36. **FOR-FR-TCQT** `apply_queue_change(change, plan_revision)` writes all steps of the change to the plan: to the Flow file through `PST-project-storage.md` in one write, or through the edits of `GDP-github-delivery-plan.md` in step order. A queue change resets no approval, because it changes no scope fingerprint.
37. **FOR-FR-STSU** A **queue proposal** is a queue change that an agent proposes through `../tools/FTL-factory-tools.md`. The Factory state keeps each one with its agent, the comment that carries the agent's reason, and the plan revision it was made against. `get_factory_state` returns the proposals that wait for a decision.
38. **FOR-FR-JNZO** `decide_queue_proposal(proposal_id, decision, plan_revision)` accepts or rejects one proposal. An accept applies the change as `apply_queue_change` does, and a reject writes nothing to the plan. Each decision removes the proposal. Only the author's surface calls it.
38. **FOR-FR-NZVU** `get_factory_state` returns the **role slots** `planning`, `floor`, `reconcile`, and `architecture`, each resolved to an agent id: the agent that the Factory settings name, or the default agent of `FDS-factory-discussions.md` FDS-FR-DIKX where the slot is unset. A slot with no available agent is `null`.
39. **FOR-FR-MDXF** On project open and on each `"graduation run changed"`, `"delivery source changed"`, `"github delivery plan changed"`, `"drafts changed"`, and change of the plan's Flow file, the orchestrator computes the statuses again, starts what FOR-FR-KOML and FOR-FR-RGWB start, and emits `"factory changed"` where a status or the revision changed.
40. **FOR-FR-VCOV** After a restart, the orchestrator reads the Factory state and the run records, and continues: a run that was in flight belongs to its task record again, and the orchestrator starts no run of an item twice.
41. **FOR-FR-PSZE** No operation of this module approves, starts, or resumes on behalf of an agent. `pause_factory` with the reason `agent` is the one operation an agent tool calls that changes the Factory state.
42. **FOR-FR-KQRA** `get_factory_settings()` returns the Factory settings of `PSS-project-settings-storage.md` PSS-FR-MOQI with defaults applied. `set_factory_settings(settings)` stores the HLD files, the components, the role slots, and the proof setting, and refuses with the error of PSS-FR-YIKN where a value is not valid.
43. **FOR-FR-HWEL** Each operation logs its start, its outcome, its counts, and every error, handled ones included, through `LGC-logging.md`. No record carries an item name, a description, a prompt, or an agent message.
44. **FOR-FR-AXZY** Each operation refuses with `no_project_open` when no project is open, and logs the refusal.

## Contract surface
### Tauri commands
- `"get factory state"` → `get_factory_state()` → `FactoryState`. Invoked by `../ui/FRG-factory-region.md`, `../ui/WQU-work-queue.md`, `../ui/BTD-batch-decision.md`, `../ui/HLE-hld-editor.md`, `../ui/RMP-roadmap-proposal.md`, `../ui/FFL-factory-floor.md`, and in-process by `DIB-decision-inbox.md` and `../tools/FTL-factory-tools.md`.
- `"approve factory item (item_id, plan_revision)"` → `approve_factory_item(item_id, plan_revision)` → `FactoryItem`. Invoked by `../ui/RMP-roadmap-proposal.md` and `../ui/CRA-change-request-approval.md`.
- `"revoke factory approval (item_id)"` → `revoke_factory_approval(item_id)` → `FactoryItem`. Invoked by `../ui/RMP-roadmap-proposal.md` and `../ui/CRA-change-request-approval.md`.
- `"link change request (item_id, change_request)"` → `link_change_request(item_id, change_request)` → `FactoryItem`. Invoked by `../ui/CRA-change-request-approval.md`.
- `"publish change request (feature_id, draft_id)"` → `publish_change_request(feature_id, draft_id)` → `FactoryItem`. Invoked by `../ui/CRA-change-request-approval.md`.
- `"set factory autonomy (scope, level)"` → `set_factory_autonomy(scope, level)` → `FactoryState`. Invoked by `../ui/FRG-factory-region.md` and `../ui/SET-project-settings.md`.
- `"start factory runs (item_ids, hold)"` → `start_factory_runs(item_ids, hold)` → `StartResult`. Invoked by `../ui/WQU-work-queue.md` and `../ui/BTD-batch-decision.md`.
- `"pause factory (reason)"` → `pause_factory(reason)` → `FactoryState`. Invoked by `../ui/FRG-factory-region.md`, in-process by `SPL-spend-and-limits.md`, and by `../tools/FTL-factory-tools.md` with the reason `agent`.
- `"resume factory"` → `resume_factory()` → `FactoryState`. Invoked by `../ui/FRG-factory-region.md`.
- `"set factory item profile (item_id, role, profile)"` → `set_factory_item_profile(item_id, role, profile)` → `FactoryItem`. Invoked by `../ui/CRA-change-request-approval.md`.
- `"load feature stories (item_id)"` → `load_feature_stories(item_id)` → `FeatureStories`. Invoked by `../ui/RMP-roadmap-proposal.md`.
- `"merge factory task (item_id, publication)"` → `merge_factory_task(item_id, publication)` → `MergeOutcome`. Invoked by `../ui/MGD-merge-decision.md`.
- `"preview queue change (change)"` → `preview_queue_change(change)` → `QueuePreview`. Invoked by `../ui/WQU-work-queue.md` and `../ui/FFL-factory-floor.md`.
- `"apply queue change (change, plan_revision)"` → `apply_queue_change(change, plan_revision)` → `FactoryState`. Invoked by `../ui/WQU-work-queue.md`.
- `"decide queue proposal (proposal_id, decision, plan_revision)"` → `decide_queue_proposal(proposal_id, decision, plan_revision)` → `FactoryState`. Invoked by `../ui/FFL-factory-floor.md`.
- `"get factory settings"` → `get_factory_settings()` → `FactorySettings`. Invoked by `../ui/SET-project-settings.md`.
- `"set factory settings (settings)"` → `set_factory_settings(settings)` → `FactorySettings`. Invoked by `../ui/SET-project-settings.md`.

### In-process
- `record_queue_proposal(proposal)` → `proposal_id`: FOR-FR-STSU. Called by `../tools/FTL-factory-tools.md` only.
- `record_hld_review(item_ids)` → `()`: FOR-FR-ZNDW. Called by `RCN-reconcile.md`.
- `record_unpublished_change_request(feature_id, draft_id)` → `()`: FOR-FR-KZHC. Called by `MPR-map-plan-proposals.md` and `RNF-run-notes-and-follow-ups.md` alone.

### Events
- `"factory changed"` — payload `{ revision }` (FOR-FR-MDXF).

```
FactoryState {
  plan_revision,      // FOR-FR-UTFO
  autonomy: { project: Level, milestones: { item_id, level: Level }[] },
  paused,             // { reason: "author" | "agent" | "cost_gate" | "failure", at } | null
  items: FactoryItem[],
  order,              // task and defect ids in queue order (FOR-FR-TXHL)
  queue_proposals: { id, change: QueueChange, agent_id, comment_ref, plan_revision, at }[],
  unpublished: { feature_id, draft_id }[],   // FOR-FR-OBVS
  roles               // { planning, floor, reconcile, architecture }: agent id | null (FOR-FR-NZVU)
}
Level = "step" | "batch" | "next_gate"

FactoryItem {
  item_id, kind,                 // "feature" | "task" | "defect"
  approval,                      // "proposed" | "approved" | "scope_changed"
  approved_at,                   // or null
  change_request,                // { kind: "draft", draft_id } | { kind: "openspec", change } | null
  task_branch,                   // branch name, or null
  runs,                          // run ids in start order
  status,                        // "not_approved" | "no_change_request" | "waiting" | "ready" | "held"
                                 // | "running" | "awaiting_author" | "failed" | "awaiting_merge"
                                 // | "merged" | "dropped"
  waits_on,                      // item ids (FOR-FR-LNWX)
  held_for,                      // item ids, or empty
  hld,                           // HLD feature ids the item cites, its own or its feature's
  off_hld,                       // true where it cites none
  level,                         // the effective autonomy level
  profiles,                      // { implementation, review }: the item's own override, or null each
  latest_run                     // { run_id, state, pass, phase: "work" | "review" | "proof",
                                 //   proof: "attached" | "missing" | null } | null
}
Role = "implementation" | "review"
FeatureStories { text, source: "file" | "issue", path }   // path is null for "issue"

StartResult { started: item_id[], held: item_id[], refused: { item_id, reason }[] }
Hold = { item_id, until: item_id[] }

QueueChange = QueueStep[]     // applied in list order (FOR-FR-BBHQ)
QueueStep =
  | { kind: "add_edge", from, to }
  | { kind: "remove_edge", from, to }
  | { kind: "set_priority", item_id, priority: "high" | "normal" | "low" }
  | { kind: "set_release", item_id, release: string | null }
  | { kind: "move", item_id, container_id }

QueuePreview { order, overlaps: Overlap[], added_overlaps: Overlap[], removed_overlaps: Overlap[], approvals_reset: item_id[] }

MergeOutcome =
  | { result: "merged", commit, writes: MergeWrite[] }
  | { result: "conflicted", merge_run_id, writes: MergeWrite[] }
  | { result: "nothing_to_merge", writes: MergeWrite[] }
MergeWrite { repository, branch, files, state: "pending" | "merged" | "failed", reason }   // files, reason: or null

FactorySettings {
  hld_paths,          // project-relative paths, or null while unset (PSS-FR-GIIE gives the default)
  components,         // { name, path }[]
  roles,              // { planning, floor, reconcile, architecture }: agent id | null
  proof_of_delivery,  // boolean
  autonomy,           // Level
  milestone_autonomy  // { item_id, level }[]
}
```

Errors are typed: `no_project_open`, `stale_plan`, `not_approvable`, `no_change_request`, `unknown_item`, `unknown_change`, `unknown_draft`, `paused`, `cost_gate`, `flow_invalid` with the report of `FGV-flow-graph-validation.md`, `main_branch_write_unconfirmed`, `member_conflict`, `member_not_checked_out`, `member_commits_missing`, `detached_head`, `base_not_checked_out`, `unknown_proposal`, `not_a_feature`, `publish_unsupported`, `link_failed` with the item id of the new task, `factory_settings_invalid`, and every error of `GDP-github-delivery-plan.md` and `WKS-work-streams.md` that an operation passes on. A merge refusal also carries `writes` (FOR-FR-CIIC).

This module reads the plan through `DSR-delivery-source.md`, `GDP-github-delivery-plan.md`, and `FDL-flow-delivery.md`; starts runs through `GRD-graduation.md` and `OCR-openspec-change-runs.md`; makes and merges task branches through `WKS-work-streams.md`; reads and writes its settings through `PSS-project-settings-storage.md`; and writes its state through `FSA-filesystem-access.md`.

## Non-functional requirements
- The status function reads no file and contacts no network. It answers for a plan of several hundred items fast enough to run on each event without a delay that the author sees.
- The Factory state holds no item name, description, prompt, or agent message, so a copy of the folder shows nothing of the plan's content.
- One project has one orchestrator in one process at a time.
