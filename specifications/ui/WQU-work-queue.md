# Work queue

**Spec code:** `WQU`
**HLD:** FA-13, FA-15

## Intent
The work queue is the view of the delivery plan on the Dashboard (FA-13). It shows the features, tasks, and defects of one milestone in compact lanes, in the order that dependency edges and then priority set, with the state of each task. It also shows the ad-hoc items that the author added with no plan item. The author reads what runs, what waits, and on what. A feature that GitHub reports as done is not work: the queue counts it, and shows it only on request. The author also moves an item, adds an edge, or changes a priority, and sees the effect of the move before confirming it. The queue is a view of the plan, not a second list: each change goes to the plan through the Factory, and a stale change is refused. Out of scope: the full Flow graph, which the Map tab shows, and the phone lanes.

## Functional requirements
1. **WQU-FR-PEJC** The queue shows the items of the milestone selected on the Delivery widget (per `DSH-dashboard.md` DSH-FR-DFDW), or of the current milestone where none is selected (per `../core/DSR-delivery-source.md` DSR-FR-FQZD). The header shows `Work queue`, the milestone name, and the spend of that milestone against its limit (per `load_factory_spend`).
2. **WQU-FR-MKVU** The queue shows one lane for each feature of the milestone that is not delivered outside the Factory (WQU-FR-JGTA), in queue order from `get_factory_state`. A lane shows the cited HLD feature IDs in monospace, the feature name, and one chip for each task of the feature, in queue order.
3. **WQU-FR-AOPS** A task chip shows its label and its status word from `get_factory_state`: `to approve`, `no change request`, `waits <task>`, `waits <issue title>`, `blocked`, `on the shelf`, `ready`, `waits for a slot`, `held`, `held by Maintainer`, `pass N`, `asks`, `failed`, `review`, `PR open`, `PR closed`, `no PR`, `merged`, or `dropped`. `asks` and `failed` use the danger tone, the `PR` words the accent, `merged` the ok tone.
4. **WQU-FR-LWBU** A lane whose feature is not approved shows `to approve` in place of its task chips. A lane whose feature is approved but holds tasks to approve shows the chip `N to approve` at its trailing end.
5. **WQU-FR-TNAY** Defects of the milestone, and defects of its release that name no milestone, show as lanes after the features, with the `defect` kind chip. An item that cites no HLD feature shows the mark `off-HLD` in its lane. A lane in the `scope_changed` approval state shows the mark `scope changed`.
6. **WQU-FR-KKBS** Activating a task chip opens the surface of its status: `to approve` opens the change request tab (per `CRA-change-request-approval.md`); `asks` and `failed` open the run tab (per `FRT-factory-run-tab.md`); `PR open`, `PR closed`, and `no PR` open the merge decision tab (per `MGD-merge-decision.md`); any other status opens the run tab where the task has a run, else the change request tab.
7. **WQU-FR-PBWO** The header holds a **Lanes** and **Graph** switch with **Lanes** selected. **Graph** opens the Map tab on its Delivery lens with the milestone selected (per `MDL-map-delivery-lens.md` MDL-FR-JIKK), and the switch stays on **Lanes**.
8. **WQU-FR-HFMJ** The **Add…** action offers **Feature**, **Task**, and **Defect**. It opens the Map Delivery lens and adds one item of the chosen kind under the selected milestone, with its default name, by `MDL-map-delivery-lens.md` (MDL-FR-RPXW). The new item enters the plan unapproved.
8. **WQU-FR-MSPQ** The name of a feature lane is a button. It opens the full feature view of that feature (per `RMP-roadmap-proposal.md` RMP-FR-VHAE).
8. **WQU-FR-QVED** The queue header has **Go…**, which opens the Go window (per `BTD-batch-decision.md`) with the selected milestone as its scope, or with the release of that milestone where the author chooses it in the menu of the button. Each `ready` chip has **Start**, which opens the same window with that one item, except where the item waits for a slot. Each lane whose feature has a change request to approve or a task to start has **Go…** with its feature.
9. **WQU-FR-SHRU** The header holds a menu **Autonomy for this milestone** with **Project level** and the three levels of `FRG-factory-region.md`. The menu of a lane holds the same entries for its item, with **Milestone level** first, and the menu of a chip for its task, with **Feature level** first. Selecting an entry invokes `set_factory_autonomy` with that item as the scope. An item with its own level shows the level name.
9. **WQU-FR-NRBJ** The menu of a feature lane also holds the merge rule of the feature: **Merge: project rule**, **Merge: ask me**, and **Merge: when green**. Selecting one invokes `"set factory merge rule (scope, rule)"` of `../core/FMR-factory-merge-rule.md`, also while work of the feature runs.
9. **WQU-FR-MMNV** The menu of a lane and of a chip offers **Put on the shelf…** and **Take off the shelf**, on the terms of `RMP-roadmap-proposal.md` RMP-FR-XJCP.
9. **WQU-FR-UOQY** A chip that is held has **Release** in its menu, and a chip `held by Maintainer` also shows it beside the chip. It invokes `"release factory hold (item_id)"`. The tooltip of the chip names the items that it is held for.
9. **WQU-FR-PZSF** Items on the shelf leave the lanes. After the last lane, one closed group **On the shelf · N** lists them with the note, the date, and the time since they are there. The group counts the shelved items of the shown milestone.
9. **WQU-FR-LVUN** The menu of a chip and of a lane offers **Waits for another project…**, which asks for the address of an issue and adds an external blocker through `"apply queue change (change, plan_revision)"`. A chip that waits for an external blocker shows its title, with **Open issue** and **Remove** in its menu.
9. **WQU-FR-LFBP** Where the plan is a Flow file, **Waits for another project…** is disabled, and its tooltip says that the plan must be a GitHub Project.
10. **WQU-FR-XQVZ** The author moves a lane or a task chip by drag-and-drop, or by `Alt+↑` and `Alt+↓` on the focused lane or chip. A move to a new position sets a priority, and a drop on another item proposes a dependency edge from that item.
11. **WQU-FR-EVWW** Before a move is confirmed, the queue invokes `preview_queue_change` and shows the result in place: the new order with the moved item marked, and each new overlap as a warning line that names both items and the shared area. The queue writes nothing during the preview.
12. **WQU-FR-UHFJ** The preview shows **Confirm** and **Cancel**. **Confirm** invokes `apply_queue_change` with the change and the plan revision of the shown answer. **Cancel** and `Escape` restore the order before the move.
13. **WQU-FR-UDUT** Where `apply_queue_change` refuses with `stale_plan`, the queue reloads, restores the new order of the plan, and shows the inline notice `The plan changed. Make the move again.` Other refusals show their error text inline and keep the order before the move.
14. **WQU-FR-SVRZ** Under the lanes the queue shows the muted line `Order comes from dependency edges, then priority. A move shows its effect before you confirm it.`
15. **WQU-FR-LGEC** The queue re-invokes `get_factory_state` on `"factory changed"` and `"delivery source changed"`, and on a change of the selected milestone. A preview that is open when a refresh arrives closes, and the queue shows the stale notice of WQU-FR-UDUT.

16. **WQU-FR-JGTA** A feature that is delivered outside the Factory (per `../core/FOR-factory-orchestrator.md` FOR-FR-DQWM) has no lane while the filter of WQU-FR-ZVNH is off. It has no chip, no `to approve` mark, no approval action, and no Start action, and it is not counted in `N to approve`. The tasks and defects under it have no chip.
17. **WQU-FR-LMUC** Under the lanes the queue shows the muted line `N delivered outside the Factory`, where N counts the features of the shown milestone that are delivered outside the Factory. The line is not shown where N is zero. It shows with the filter on and with the filter off.
18. **WQU-FR-ZVNH** Where N of WQU-FR-LMUC is more than zero, the header shows the toggle **Delivered outside**, with `aria-pressed`. It is off at first. While it is on, the queue shows each such feature in plan order, as the lane of WQU-FR-BQRD. The choice is restored per project.
19. **WQU-FR-BQRD** A lane that the filter shows carries the badge `delivered outside the Factory`, in words, and no task chip. Its name opens the feature view (WQU-FR-MSPQ). The lane cannot be dragged and has no keyboard move. It accepts no drop, offers no Start and no approval, and is no item of a Go.
20. **WQU-FR-EHRT** A change of the Project `Status` or of the issue state on GitHub changes the queue on the terms of WQU-FR-LGEC: the feature leaves the lanes, or enters them, at the next `"factory changed"`.
21. **WQU-FR-TSFA** Each ad-hoc item (per `../core/FOR-factory-orchestrator.md` FOR-FR-VSBY) shows as one row after the defects, whatever milestone is selected, in queue order. The row shows `AH-<n>` in monospace, the name, the mark `off-HLD`, and the status chip of WQU-FR-AOPS.
22. **WQU-FR-IURY** An ad-hoc row cannot be dragged and has no keyboard move. It accepts no drop. Its chip opens the surface of its status on the terms of WQU-FR-KKBS, except `to approve`, which WQU-FR-OPQG covers.
23. **WQU-FR-OPQG** An ad-hoc row whose approval state is `scope_changed` shows the chip `to approve`, the mark `scope changed`, and the action **Approve again**. The action invokes `"approve factory item (item_id, plan_revision)"` with the plan revision of the shown answer.
24. **WQU-FR-FTNV** The **Add…** action offers no ad-hoc item. An ad-hoc item enters the queue from the start dialog (per `GSD-graduation-start-dialog.md`).

## Wireframes
```
┌ WORK QUEUE  <milestone>   [Lanes|Graph]  [Autonomy ▾]  [Add…]   $x / $y ┐
│ FA-n  <feature name>        [T1 PR open] [T2 pass 2] [T3 waits T1]      │
│ FA-n  <feature name>        [T1 merged] [T2 failed] [T3 waits T2]       │
│ FA-n  <feature name>        to approve                                  │
│ D-n   <defect name> [defect]                   proposed                 │
│ AH-n  <item name> [off-HLD]                    [ready]                  │
│ ─── preview: moved ▸ <item> · new overlap: <a> and <b> share <area> ─── │
│                                             [Cancel] [Confirm]          │
│ Order comes from dependency edges, then priority. …                     │
└─────────────────────────────────────────────────────────────────────────┘
```
- Layout notes: each lane is one row with the `ft` layout: the IDs in monospace `--fg-3`, the name, then the chips. Chips use the `chip-type` shape with the `badge` tones. The preview line uses `--warn` and its own words. A lane name that does not fit is cut with an ellipsis.

## UI contract boundary
- **Owned by the UI**: the Delivered outside toggle with its muted line and its lanes, the lanes, the ad-hoc rows, the chips, the status words and tones, the Lanes and Graph switch, the drag-and-drop and the keyboard move, the preview rendering, the stale notice, and the routing of each chip.
- **Delegated to backend (abstract)**:
  - `"get factory state"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"approve factory item (item_id, plan_revision)"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"preview queue change (change)"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"apply queue change (change, plan_revision)"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"set factory autonomy (scope, level)"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"release factory hold (item_id)"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"set factory shelf (target, entry)"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"load factory spend (scope)"` — owned by `../core/SPL-spend-and-limits.md`.

## Non-functional requirements
- The queue order is the order that the core returns. The UI computes no order and no overlap.
- A move of an item keeps its approval. The queue shows no confirmation for that, because the core keeps the approval.
