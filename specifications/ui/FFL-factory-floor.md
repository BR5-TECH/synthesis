# Factory Floor

**Spec code:** `FFL`
**HLD:** FA-14, FA-20

## Intent
The docked agent discussion of the Factory (per `docs/HLD.md` FA-14). On the Dashboard it is the **Factory Floor**: one thread where the author drives the Factory by talking to an agent, in text or by voice. Each other Factory surface — the roadmap proposal, the feature view, the change request tab, the Go window, the run and failure tab, the merge decision, and the Reconcile tab — docks the same column, with an agent that knows the context of that surface. The column is the discussion column of `DDS-draft-discussion.md`, so the author learns one discussion surface. On the Dashboard the **brief** stands at the top of the column and answers "where are we?" before the author asks. The column adds a **"Sees" line** that shows what the agent reads, and it follows the selection of the author. The agent proposes: it reads the HLD, the specifications, the plan, the state of the runs, and the spend, and it has no source code and no shell. The agent of the `floor` slot is the **Maintainer** (per `../core/MNT-maintainer.md`), which also takes a few small actions with no confirmation. The brief shows them. Out of scope: a second discussion engine, a persona picker in the column, and the phone surfaces.

## Functional requirements
1. **FFL-FR-JDKN** The Dashboard's Factory region (per `FRG-factory-region.md`) docks the Factory Floor column at its trailing edge. Each Factory surface of this group docks the same column beside its content: `RMP-roadmap-proposal.md`, `CRA-change-request-approval.md`, `BTD-batch-decision.md`, `FRT-factory-run-tab.md`, `MGD-merge-decision.md`, and `RCT-reconcile-tab.md`.
2. **FFL-FR-KCTY** The column is the discussion column of `DDS-draft-discussion.md`: its message rendering, its composer, its question sets, its pending contribution, its context indicator, and its tail following, on the terms of that spec.
3. **FFL-FR-OOPM** The split of the column holds the presets and the accelerator of `DDS-draft-discussion.md` DDS-FR-PNXR. The ratio is restored per surface kind.
4. **FFL-FR-GXXV** One control hides and shows the column, on the terms of `DDS-draft-discussion.md` DDS-FR-XQMF. It stands at the trailing end of the surface's tab strip row or action row, and in a modal it stands in the modal header. Whether the column is hidden is restored per surface kind. In the batch modal it lasts while the modal is open.
5. **FFL-FR-WCIE** The column opens its discussion through `"open factory discussion (target)"`, with the surface's `factory` target: the surface kind and its subject. The Dashboard's target is the surface `floor` with no subject.
6. **FFL-FR-KFHW** The column header names the agent of the target's role slot as `@nickname`, and the slot's role: `Maintainer` for `floor`, `Planning` for `planning`, and `Reconcile` for `reconcile`. The agent is the one that `roles` of `"get factory state"` names for that slot.
7. **FFL-FR-ECZA** The header carries a tab pair where the surface has a second view of the same discussion, such as **Discussion** and **Coverage** in the roadmap proposal. The second view belongs to the host surface's spec.
8. **FFL-FR-MSIG** Under the header, a **"Sees" line** shows the label `Sees` and one chip for each entry of `"get factory discussion context (target, selection)"`, in the order of the answer. The line always ends with the chip `no source code`.
9. **FFL-FR-FKUE** The column re-reads the "Sees" line each time the author's selection in the host surface changes, and on `"factory changed"`. A chip whose entry names an item, a run, or an HLD feature opens it on activation.
9. **FFL-FR-VFDN** On the Dashboard, the **brief** stands between the "Sees" line and the thread. It renders `"get factory brief (since)"` and is no comment of the thread. One control folds it to its headline, and the folded state is restored per project.
9. **FFL-FR-KXTI** The headline states the counts that are not zero, in this order: `N changed`, `N running`, `N wait for you`, `N stuck`. With all of them zero it reads `Nothing changed.` While the first read is outstanding, it reads `Loading…`.
9. **FFL-FR-RLGR** Under the headline, the brief shows these parts in this order, each one only where it has an entry: **Focus**, **Waits for you**, **Stuck**, **Next**, **Running**, **Maintainer**, **Changed**, **Merged outside the Factory**, and **Reminders**. A part shows at most five rows and then `N more`, which shows the rest in place.
9. **FFL-FR-LFSD** A row names its item by its name and states its fact in words, for example `ready → merged`, `waits for <item>: failed`, or `waits for <issue title>`. A row of **Waits for you** states the kind of its inbox item. Activating a row opens the surface of the status of the item, on the terms of `WQU-work-queue.md` WQU-FR-KKBS. A row of an external blocker opens the issue in the browser.
9. **FFL-FR-AQAJ** **Maintainer** shows one line with the count of its actions of each kind, for example `1 message, 1 restart, 1 hold`. It opens the list in place: each action with its time, its item, its kind, and its reason. A row opens the run tab of its run, or the item.
9. **FFL-FR-UBNR** A row of **Next** has one action: **Start…** and **Go…** open the Go window with the item (per `BTD-batch-decision.md`), and **Plan this** does what `HLE-hld-editor.md` states for a feature.
9. **FFL-FR-RNUD** The brief states since when it counts, with a menu of **Last visit**, **Today**, and **Last 7 days**. A visit starts with the first answer that the window shows. During it, the brief counts from one instant. Each answer that is on screen invokes `"mark factory brief seen (at)"` with its instant, so the next visit counts from the last one. **Mark as read** ends the visit.
9. **FFL-FR-CAZG** **Focus** shows the text and its items. **Edit** makes the text editable in place, with the items: each one can be removed, and a menu adds a milestone or a feature of the plan. **Save** invokes `"set factory focus (focus)"`. With no focus, the part shows `Set the goal for the next days…`, which opens the same field. An empty text removes the focus.
9. **FFL-FR-NFED** The comment that a focus proposal names shows one card with the proposed text, **Accept**, and **Reject**, which invoke `"decide focus proposal (proposal_id, decision)"`.
9. **FFL-FR-VDUV** **Merged outside the Factory** shows the count, the newest commits, and the HLD features that they concern. **Update the plan…** opens the roadmap discussion and posts a request of the author that names these commits and features and asks for the corrections of the plan.
9. **FFL-FR-OLMZ** **Reminders** shows one row for each kind with its count: the HLD gaps, the change requests with no task, the notes of run agents, and the shelf entries whose date came. Each row opens its place. No row asks for a decision.
9. **FFL-FR-AGJN** Where a role slot is unset, the brief shows one muted line that names the agent that answers now, with **Choose agent…**, which opens the Factory section of the project settings. **Dismiss** hides the line for the project on this machine.
9. **FFL-FR-ACQY** The brief reads again on `"factory changed"`, `"factory inbox changed"`, `"factory brief changed"`, and `"hld index changed"`. The shown answer stays until the new one arrives. A part that is `null` shows `Not available now.`
10. **FFL-FR-GOPF** A message that the author posts goes to the agent of the role slot through the comment and turn operations that the discussion column uses, with the selection of the host surface as the context of the turn.
11. **FFL-FR-KHTZ** An agent comment that carries a **queue proposal** renders one proposal card below its body: the `proposal` chip, a title that names the change, one line of the edges, the priority, and the areas, and **Accept**, **Reject**, and **Discuss**.
12. **FFL-FR-AQVJ** **Accept** on a queue proposal card invokes `"preview queue change (change)"` and shows the effect on the order and the new overlaps in the card. **Confirm** then accepts the proposal through `"decide queue proposal (proposal_id, decision, plan_revision)"`, which applies all its steps.
13. **FFL-FR-ZZHR** **Reject** rejects the proposal through `"decide queue proposal (proposal_id, decision, plan_revision)"` and writes nothing to the plan. A refusal with `stale_plan` shows on the card and keeps the proposal. **Discuss** focuses the reply composer with a quote of the card's title.
14. **FFL-FR-UJEJ** A comment that carries a plan proposal row for a new feature, task, or defect (FFL-FR-PAJG) carries the line "Accept adds it as proposed. It still needs approval before a run." once, under its rows.
15. **FFL-FR-PAJG** An agent comment that carries a plan proposal of `../tools/PPT-propose-plan-changes-tool.md` renders its summary row and review on the terms of `MPV-map-proposal-review.md`.
16. **FFL-FR-OWSW** An agent comment that reports a pause of new runs renders one state row: a dot in the `--warn` tone, the word `paused`, and who paused. It offers **Resume new runs**, which invokes `"resume factory"`.
16. **FFL-FR-MFIK** An agent comment that carries a `run_start_proposal` renders one card below its body: the `proposal` chip, the title `Start <item>` or `Start N change requests`, one line for each item with its label and its status word from `"get factory state"`, **Review start…**, and **Discuss**.
16. **FFL-FR-WXOM** **Review start…** opens the Go window (per `BTD-batch-decision.md`) with the items of the card that are `ready` now. The card itself starts no run. **Discuss** focuses the reply composer with a quote of the card's title.
16. **FFL-FR-LGYS** Where no item of the card is `ready`, **Review start…** is disabled and the card shows the line `No item of this proposal is ready.` The card keeps no decision: its status words follow `"factory changed"`.
17. **FFL-FR-SBBE** An agent reply that refuses an action the agent has no tool for, such as an approval or a merge, renders as an ordinary message. The column offers no control that approves, merges, or starts a run on the agent's behalf. Only the primary action of the Go window starts the items of a card.
19. **FFL-FR-AUNT** The composer's placeholder reads `Ask about` and the subject of the surface, such as `Ask about the plan` on the Dashboard, `Ask about CR-2` in the change request tab, or `Ask about this pull request` in the merge decision.
20. **FFL-FR-FYTI** The voice area of `VOM-voice-mode.md` works in this column as in the draft's discussion column.
21. **FFL-FR-SQHX** On the Dashboard, the column shows the Factory Floor thread of the project. Each other surface shows the thread of its own target, and a new target starts with no messages and the composer focused when the author opens it with **Discuss**.
22. **FFL-FR-NPYF** The column logs each open of a factory discussion and each decision on a queue proposal through `LOG-logs.md`, with the target kind and the outcome, and with no message text.
22. **FFL-FR-LJHT** The comment that starts an event turn (per `../core/MNT-maintainer.md` MNT-FR-RXLH) renders as one muted row with the word `Event` and its text, and not as a message of a person. The reply of the agent stands under it.
23. **FFL-FR-PLMV** An ad-hoc item (per `../core/FOR-factory-orchestrator.md` FOR-FR-VSBY) is the subject of the surfaces `run`, `failure`, and `merge` as a planned task is. Its chip in the "Sees" line reads `AH-<n>`, and it opens the run tab or the merge decision tab of the item.
24. **FFL-FR-SMBD** On the Dashboard, the `runs` chip and the spend of the "Sees" line count the runs and the spend of ad-hoc items together with those of planned items. The column offers no control that creates an ad-hoc item.

## Wireframes
```
┌ Factory Floor ──────────── @agent · Maintainer ┐
│ Sees [plan R1] [inbox 8] [3 runs] [spend M2]   │
│      [no source code]                          │
│ ┌ BRIEF  4 changed · 2 running · 1 waits ── ▾ ┐ │
│ │ Focus  <goal of the author>          [Edit] │ │
│ │ Changed  FA-7 T1  ready → merged            │ │
│ │ Stuck    FA-7 T2  waits for <issue title>   │ │
│ │ Next     FA-9 <name>                  [Go…] │ │
│ │ since last visit ▾           [Mark as read] │ │
│ └─────────────────────────────────────────────┘ │
│ ──────────────────────────────────────────────  │
│ Author 13:02                                   │
│ │ Add a defect: …                              │
│ agent · Factory 13:02                          │
│ It belongs to M2. …                            │
│ ┌ PRP Add D-4 to M2 ─────────────────────────┐ │
│ │ defect · edge FA-7 T2 → D-4 · priority high│ │
│ │ areas: <area>                              │ │
│ │ [Accept] [Reject] [Discuss]                │ │
│ │ Accept adds it as proposed. It still needs │ │
│ │ approval before a run.                     │ │
│ └────────────────────────────────────────────┘ │
│ ● reading the plan                             │
│ ┌──────────────────────────────────────────┐  │
│ │ Ask about the plan                       │  │
│ └──────────────────────────────────────────┘  │
└────────────────────────────────────────────────┘
```
- Layout notes: the column takes the geometry of `DDS-draft-discussion.md` in both themes. "Sees" chips use the `chip-type` class with a mono label and wrap to a second row. The proposal card uses the card rules of `DDS-draft-discussion.md` DDS-FR-BRHN and the three-letter chip of DDS-FR-MCUP. The `no source code` chip uses the quieter text tone.

## UI contract boundary
- **Owned by the UI**: the column's placement on each surface, the "Sees" line rendering, the proposal cards and their wording, the suggestion chips, the composer placeholder, the persisted ratio and hidden state per surface kind, and focus.
- **Delegated to backend (abstract)**:
  - `"open factory discussion (target)"` and `"get factory discussion context (target, selection)"` — owned by `../core/FDS-factory-discussions.md`.
  - `"get factory state"`, `"preview queue change (change)"`, `"decide queue proposal (proposal_id, decision, plan_revision)"`, `"resume factory"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"get factory brief (since)"`, `"mark factory brief seen (at)"`, `"set factory focus (focus)"`, `"decide focus proposal (proposal_id, decision)"`, and the event `"factory brief changed"` — owned by `../core/FBR-factory-brief.md`.
  - `"read discussion"`, `"add comment to discussion (discussion, body, quotes, attachments)"`, and the event `"discussion changed"` — owned by `../core/CMS-comments-storage.md`.
  - `"dispatch agent turn"` and `"dispatch agent group"` — owned by `../core/AGC-agent-conversations.md`.
  - The plan proposal review is `MPV-map-proposal-review.md`'s, with its own operations.

## Non-functional requirements
- The column never shows a control that approves, starts a run, sets the autonomy level, raises a limit, or merges on behalf of the agent. Each such action stays a control of its host surface.
- The conversation stays on the machine. The column sends no message text to the team server.
