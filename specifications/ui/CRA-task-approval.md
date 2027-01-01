# Task approval

**Spec code:** `CRA`
**HLD:** FA-4, FA-17

## Intent
The tab where the author approves the tasks of one feature (per `docs/HLD.md` FA-4). A planning agent plans the tasks of a feature. The text of each task is its prompt, or an OpenSpec change when OpenSpec mode is on. No run starts without an approved task, so this tab is the gate between Plan and Build. The planning agent first proposes the tasks of the feature, usually one to three, and each accepted one is a task that is not in the plan. The author refines the text of each one in its New Artifact tab, and reworks the set with the agent in this tab. When the author agrees with the scope, one action adds the tasks to the plan, sets their order, and approves them. The tab shows the tasks of the feature in one list, the dependency edges and the overlaps between them, and the full text of the selected task, with the agents that will implement and review it. The planning agent discusses and proposes in the docked Factory discussion (per `FFL-factory-floor.md`), and only the author approves. Out of scope: the text editor of a task or an OpenSpec change, which stays the one of `NAW-new-artifact.md` and `OCW-openspec-change-workspace.md`; the start of a run, which is `BTD-batch-decision.md`'s.

## Functional requirements
1. **CRA-FR-TSGD** The tab opens for one feature of the plan from the decision inbox (per `INB-decision-inbox.md`), from the work queue (per `WQU-work-queue.md`), from the feature tab (per `RMP-roadmap-proposal.md` RMP-FR-NTCR and RMP-FR-YVXU), and from the failure view of `FRT-factory-run-tab.md`. A second open of the same feature focuses the open tab and selects the task the open names.
2. **CRA-FR-QZWS** The tab's label is the feature's HLD mark and name. Its header chip is `TSK`.
2. **CRA-FR-VKDE** An **HLD mark** is the requirement IDs of the link of an item (per `../core/HLI-hld-index.md` HLI-FR-BTMZ), and nothing where the link has none. Each surface of the Factory that names an item by its HLD link shows its HLD mark.
3. **CRA-FR-MNRU** The tab reads `"get factory state"` when it opens and on each `"factory changed"`. It renders the tasks of the feature that are in the plan, in the order of the work queue.
4. **CRA-FR-OHWR** The **task list** shows one row for each of these tasks: a state badge, the id of its plan item, and its title. The badge reads `approved`, `to approve`, `scope changed`, or `no text` from the item's `approval` and `task_text`.
4. **CRA-FR-RCBB** After these rows, the list shows one row for each unpublished task of the feature (per `../core/FOR-factory-orchestrator.md` FOR-FR-KZHC): the badge `not in the plan` in the `--warn` tone, the name of the task, and the line `after <names>` where it has an order.
5. **CRA-FR-DICC** The list header shows the feature's HLD mark, its name, and the count line `N tasks in the plan · N approved`, then `· N not in the plan` where the feature has an unpublished task.
5. **CRA-FR-GXCS** After the rows and the plan button, the list column shows the coverage card of the feature (per `TCC-task-coverage-card.md`).
6. **CRA-FR-MNJU** A row whose task overlaps another task with no edge between them carries an `overlap` mark that names the other task. The overlaps are the `overlaps` of `"preview queue change (change)"` invoked with an empty change.
7. **CRA-FR-VPAG** Under the list, an **edge diagram** draws each task as a node and each `blocks` edge as an arrow, in queue order. An overlap with no edge is drawn as a dashed line between the two nodes, and a legend line names the dashed line.
8. **CRA-FR-WGYA** A dependency edge that an agent proposed and the author has not decided is drawn in the diagram as a proposed edge, with **Accept** on it. **Accept** invokes `"apply queue change (change, plan_revision)"` for that one edge with the plan revision the tab read.
9. **CRA-FR-NZCT** **Accept edges** accepts every proposed edge of the feature by one `"apply queue change (change, plan_revision)"` call.
10. **CRA-FR-TENW** **Add edge…** asks for a `from` task and a `to` task of the feature, invokes `"preview queue change (change)"`, and shows the new order and the overlaps that remain before the author confirms. Confirm invokes `"apply queue change (change, plan_revision)"`.
11. **CRA-FR-XXEZ** A refusal with `stale_plan` reads the state again and says in words that the plan changed since the author read it. It applies nothing.
12. **CRA-FR-BMKK** Selecting a row shows the task in the **document column**: its path, its kind (`task` or `OpenSpec change`), its link entries, and its title. The text is read-only in this tab.
13. **CRA-FR-KRXA** The document column renders the text of a task as its prompt on the page of `DDS-task-discussion.md` DDS-FR-TGBX, and an OpenSpec change as the reading pane of `OCW-openspec-change-workspace.md`.
13. **CRA-FR-ZKUH** On each `"tasks changed"` and `"task prompt changed"`, the tab reads the text of the selected task and the names of the unpublished tasks again. The text and the names shown stay until the new ones arrive.
14. **CRA-FR-HVEH** **Edit** opens the text of the task where it is written: the prompt in its New Artifact tab, or the OpenSpec change in its change workspace tab.
15. **CRA-FR-WIVJ** The document column shows a **profile block** under the text. It names the implementation profile and the review profiles of the task, the areas of the task, and the pass budget of the project.
16. **CRA-FR-KTEJ** A profile shows its backend, and its model where the profile names one as `<backend>:<model>`. A profile that the task does not override reads `project default`. The project defaults come from `"get project agentic stage integrations"`.
17. **CRA-FR-CSWJ** Where the review profile uses the same vendor and model as the implementation profile, the profile block shows a warning line in the `--warn` tone (per `docs/HLD.md` FA-17).
18. **CRA-FR-QIDW** **Change…** on a profile line sets the profile of that role for this task through `"set factory item profile (item_id, role, profile)"`. A change of profile keeps the approval, and the row shows no marker for it.
19. **CRA-FR-XQME** The decision bar at the foot of the document column holds **Discuss with @agent**, **Reject**, and **Approve task**, at the trailing end. The agent named is the agent of the `planning` role slot.
20. **CRA-FR-FNIK** **Approve task** invokes `"approve factory item (item_id, plan_revision)"` with the revision the tab read. On success, the row shows `approved` and the selection moves to the next row that waits for approval.
21. **CRA-FR-BMYQ** A refusal of approval renders inline in the decision bar, in words: `stale_plan` as in CRA-FR-XXEZ, `no_text` as "This task has no text yet", and `not_approvable` as "This item cannot be approved".
22. **CRA-FR-MBBV** **Reject** on an approved task invokes `"revoke factory approval (item_id)"`. On one that is not approved, it opens the docked discussion with the composer focused and a quote of the task title, and writes nothing.
22. **CRA-FR-GJSP** An approval or a revoke whose answer has `status_error` is made. The tab shows the toast of `RMP-roadmap-proposal.md` RMP-FR-MLJB for it.
23. **CRA-FR-VFUY** **Discuss with @agent** shows the docked discussion where it is hidden and focuses its composer, on the terms of `DDS-task-discussion.md` DDS-FR-JWNC.
24. **CRA-FR-BBIN** The decision bar carries the line "A change of scope resets the approval. A change of order keeps it." in the quieter text tone.
25. **CRA-FR-TQQS** A row whose approval is `scope_changed` shows, in the document column, a line that the text changed after approval and that the author approves it again. It shows no diff of the change.
26. **CRA-FR-WOSI** A task in the plan with no text shows, in the document column, the line "No text yet", **Choose the text…**, and **Discuss with @agent**, which asks the planning agent. It shows no **Approve task**.
26. **CRA-FR-DBOX** Selecting an unpublished task shows its text in the document column, on the terms of CRA-FR-KRXA, with **Edit** of CRA-FR-HVEH. Its decision bar shows **Discuss with @agent**, and no **Reject** and no **Approve task**.
26. **CRA-FR-RFPI** While the feature has an unpublished task, the foot of the list shows the plan button: **Add task to the plan…**, or **Add N tasks to the plan…** for more than one. Where one of them has a plan item already, the button reads **Finish adding to the plan…**. It opens the **plan dialog**.
26. **CRA-FR-UZPE** The plan dialog lists each unpublished task with its name and, under **Waits for**, one checkbox for each other one and for each open task of the feature in the plan. The checkboxes start with the stored order. The dialog holds **Approve the tasks**, which is on when the dialog opens.
26. **CRA-FR-PPQR** While **Approve the tasks** is on, the dialog states each effect that is true: `The feature is not approved. This approves it too.`, and, at the level `next_gate` with no pause, that the tasks that wait for nothing start at once.
26. **CRA-FR-KQLN** The primary action of the dialog invokes `"create feature tasks (feature_id, plan_revision, order, approve)"` with the plan revision that the tab read. A complete answer closes the dialog, shows one Info toast with the count of the tasks, and selects the first new task.
26. **CRA-FR-DKZS** An answer that is not complete keeps the dialog open. The dialog marks each task whose plan item exists with `in the plan`, states the error in words, and offers **Continue**, which invokes the same operation with the plan revision that the tab read again.
26. **CRA-FR-IVNM** A refusal renders inline in the dialog, in words: `stale_plan` as in CRA-FR-XXEZ, `order_cycle` as "These tasks wait for each other.", `nothing_to_create` as "All tasks of this feature are in the plan.", and `delivered_outside` as "GitHub reports this feature as done."
26. **CRA-FR-IOHG** Beside the plan button, the foot of the list shows the primary action **Go…** while the feature has a task that waits for the plan, an approval, or a start. It opens the Go window with the feature as its scope (per `BTD-batch-decision.md`). The plan dialog stays the way to add tasks to the plan and start nothing.
26. **CRA-FR-JPVI** A feature with no task, in the plan or not, shows `This feature has no task yet.` in the document column, with **Plan with @agent…**. It shows the docked discussion, focuses its composer, and puts a text in an empty composer that asks for the tasks of the feature. It sends nothing.
26. **CRA-FR-ZDRY** The tab shows the review sheet of a plan proposal of its discussion over the document column, on the terms of `MPV-map-proposal-review.md` MPV-FR-ZQRE.
26. **CRA-FR-HCKK** **Choose the text…** opens a small dialog that offers the active tasks of the project, from `"list tasks"`, and, in OpenSpec mode, a field for the name of an OpenSpec change. **Link** invokes `"link task text (item_id, task_text)"` with the choice.
26. **CRA-FR-GIPY** A refused link keeps the dialog open and names the refusal in words: `unknown_task`, `unknown_change`, or `not_approvable`. A link that lands closes the dialog, and the row shows the text with **Approve task**.
27. **CRA-FR-SHLH** The tab hosts the docked Factory discussion of the surface `change_request`, with the feature as its subject, on the terms of `FFL-factory-floor.md`. Selecting a row, also the row of an unpublished task, makes that task the subject of the next message (per `FFL-factory-floor.md` FFL-FR-FKUE).
28. **CRA-FR-WMAS** **J** and **K** move the selection to the next and the previous row, and **A** approves the selected task, while the focus is in the list or in the document column and not in a text field.
29. **CRA-FR-TKQW** The tab logs each approval, revoke, addition to the plan, and edge decision through `LOG-logs.md`, with the item ids and the outcome, and with no title and no text.

## Wireframes
```
┌ FA-5 Autonomy levels ──────────┐ ┌ openspec/changes/<name> · OpenSpec change · cites FA-5 ┐ ┌ Discussion · @agent ──┐
│ 4 tasks in the plan · 1 appro… │ │ Title of the task                              [Edit]  │ │ [T-2 ×]                │
│ ● approved   T-1 …             │ │ What the system must do                                │ │ edges · no source code │
│ ○ to approve T-2 …             │ │ …                                                      │ │ …                      │
│ ○ to approve T-3 …  overlap    │ │ Qualities                                              │ │                        │
│ ○ to approve T-4 …             │ │ …                                                      │ │                        │
│                                │ │ Not in scope                                           │ │                        │
│ Dependency edges · proposed    │ │ ─────────────────────────────────────────────────────  │ │                        │
│  T-1 → T-2     T-3             │ │ Implementation  <backend · model>   project default    │ │                        │
│    ╲    ┄┄┄┄┄┄┄┄               │ │ Review          <backend · model>, <…>  [Change…]      │ │                        │
│     T-4         dashed: overlap│ │ Areas  <paths>                     pass budget N       │ │                        │
│ [Accept edges] [Add edge…]     │ │ Scope change resets approval. Order change keeps it.   │ │                        │
│ [Add 2 tasks to the plan…]     │ │         [Discuss with @agent] [Reject] [Approve task]  │ │ [Ask about T-2      ]  │
└────────────────────────────────┘ └────────────────────────────────────────────────────────┘ └────────────────────────┘

┌ Add 2 tasks of Autonomy levels to the plan ─────────┐
│ Task one                                            │
│   Waits for  [ ] Task two                           │
│ Task two                                            │
│   Waits for  [x] Task one                           │
│ [x] Approve the tasks                               │
│ The feature is not approved. This approves it too.  │
│               [Cancel]  [Add 2 tasks to the plan]   │
└─────────────────────────────────────────────────────┘
```
- Layout notes: three columns. The list column has a fixed width from the design system's rail width token. The document column and the discussion column use the split of `DDS-task-discussion.md` DDS-FR-PNXR, and the discussion toggle stands at the trailing end of the tab's action row (per `FFL-factory-floor.md`). State badges use the `badge` classes, `approved` in the `--ok` tone, `to approve` in the `--accent` tone, and `not in the plan` in the `--warn` tone. **Go…** is `btn--primary`, and **Add N tasks to the plan…** is `btn--default`. The plan dialog uses the `modal` parts, and its actions row stays in view while its list scrolls. The overlap mark uses `badge--warn`. Primary action is `btn--primary`; **Reject** is `btn--ghost`.

## UI contract boundary
- **Owned by the UI**: the selection, the list order on screen, the plan dialog with its choices until the author confirms, the draft text of **Plan with @agent…**, the edge diagram layout, the wording of each badge and refusal, the keyboard accelerators, button enablement, and the rendering of the task text.
- **Delegated to backend (abstract)**:
  - `"get factory state"`, `"approve factory item (item_id, plan_revision)"`, `"revoke factory approval (item_id)"`, `"preview queue change (change)"`, `"apply queue change (change, plan_revision)"`, `"link task text (item_id, task_text)"`, `"create feature tasks (feature_id, plan_revision, order, approve)"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"list tasks"` — owned by `../core/DRS-task-storage.md`.
  - `"set factory item profile (item_id, role, profile)"` (owned by `../core/FOR-factory-orchestrator.md`).
  - `"get project agentic stage integrations"` — owned by `../core/AIC-agentic-integrations.md`.
  - `"read openspec change"` — owned by `../core/OSM-openspec-mode.md`, through `OCW-openspec-change-workspace.md`.
  - The docked discussion's operations are those of `FFL-factory-floor.md`.

## Non-functional requirements
- The tab holds no copy of the plan across a project change. What it renders is what the last `"get factory state"` returned.
- The tab renders all agent text, task text, and tracker text as escaped text, never as markup.
