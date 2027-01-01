# Factory run tab

**Spec code:** `FRT`
**HLD:** FA-6, FA-8, FA-10

## Intent
The tab where the author follows the runs of the Factory and decides what happens when one stops (per `docs/HLD.md` FA-6, FA-8, FA-10). It shows the runs of one milestone beside the selected run, and it wraps the run region of the Runs panel (per `GRU-graduation-runs.md`) so a run reads and is answered here as it is there. When a run asks a question, the author answers through the answering surface of `GEA-graduation-escalation-answering.md`. When a run fails, or its review does not end inside the pass budget, the tab shows the verdict of each pass and four ways on. When the spend of a milestone or a release reaches its limit, the tab shows the cost gate. Out of scope: a second run state machine or a second answering form; the tab adds Factory context around the existing ones.

## Functional requirements
1. **FRT-FR-RMCU** The tab opens for one run from its card and the side of the Dashboard (per `DCC-decision-cards.md`, `DSD-dashboard-side.md`), and from the work queue (per `WQU-work-queue.md`). A second open of the same run focuses the open tab.
2. **FRT-FR-BJFY** The tab's label is `Run` and the task's HLD mark and id. Its label is `Run … · failed` while the run is `failed` or rests on a spent pass budget.
3. **FRT-FR-VPNQ** The **runs rail** at the leading edge lists the Factory runs of the selected run's milestone, from `"get factory state"`. Its header names the milestone and the slots in use of the concurrency limit, from `get_graduation_capacity`.
4. **FRT-FR-RXBH** Each rail row shows a state badge, the task's HLD mark and id, its title, and one line with the pass, the phase, and the time in that phase. The badge reads `asks you`, `working`, `reviewing`, `proving`, `failed`, or `pull request`.
5. **FRT-FR-TTJR** A **Waiting** group under the rows lists the items of the milestone that wait, each with its reason in words: `held`, `held by <agent>`, `starts after <task> merges`, `waits for <task>`, `waits for a slot`, or `paused`.
6. **FRT-FR-MZIA** Selecting a rail row shows that run in the main column. The rail and the tab re-read on `"factory changed"`, `"graduation queue changed"`, and `"graduation run changed"`.
7. **FRT-FR-GMSZ** The main column's header names the task's title, its HLD mark, its id, and its task branch, and holds **Pause**, **Restart**, and **Discard** for the run.
8. **FRT-FR-AYNV** **Pause** invokes `pause_graduation_run`, and **Discard** invokes `discard_graduation_run` after the confirmation of `GRU-graduation-runs.md`. The confirmation of **Discard** also says that the task then waits until the author starts it again (per `../core/FOR-factory-orchestrator.md` FOR-FR-GCCA), or, for a send-back run, that it waits for its merge again.
9. **FRT-FR-LVGG** **Restart** starts a new run of the same task on its task branch through `"restart factory item (item_id)"`, after a confirmation. The confirmation says that the branch with its work and the task stay, and that the current run is discarded where it is not `completed` and not `discarded`.
9. **FRT-FR-WPNA** A restart that is refused after the discard says that the earlier run is discarded.
9. **FRT-FR-IJQX** **Restart** is disabled, with its reason, where the status of the task is not `ready`, `running`, `awaiting_author`, or `failed`.
10. **FRT-FR-KFTA** The run region of the tab holds the pass strip of `RTL-run-timeline.md`. The tab gives it a **Merge** box as its end (RTL-FR-FDNN), which reads `no pull request yet`, `pull request open`, `pull request merged`, or `pull request closed`. Where the task waits for its merge, the box opens the merge decision (per `MGD-merge-decision.md`). The tab draws no strip of its own.
11. **FRT-FR-LNLO** A run in `awaiting_author` with an escalation, and a run that holds an open tool-form escalation (per `GRU-graduation-runs.md` GRU-FR-TWVA), renders the answering surface of `GEA-graduation-escalation-answering.md` in the run timeline, at the step that asked (per `RTL-run-timeline.md` RTL-FR-HJEI).
12. **FRT-FR-HBBT** The answering surface carries **Ask @agent**, which shows the docked discussion and posts nothing. The question is then the subject of the next message (per `FFL-factory-floor.md` FFL-FR-FKUE).
13. **FRT-FR-BJLJ** Where the newest agent message of the docked discussion names an option of the open question, the composer shows **Put option N in my answer**. It selects that option in the answering surface and adds the message as the note of the question. It submits nothing.
14. **FRT-FR-ZYLZ** Under the answering surface, a line says that the run continues from its checkpoint and that the answer is saved in the run record.
15. **FRT-FR-QSTC** The main column shows the **live output** of the run with the sandbox kind of the project (from `load_isolation_settings`) and the task branch it writes. Its rows are the messages, the calls, and the events of `GLW-graduation-log-window.md` GLW-FR-KHGP, for the newest page of the current phase, with no step group and no protocol event.
16. **FRT-FR-VESF** A run that is `failed`, or that rests in `awaiting_author` because the pass budget was spent, shows the **failure view** above the run region, in place of the live output.
17. **FRT-FR-PZXM** The failure view's headline states in words why the run stopped, that the work stays on its branch, that nothing is merged, and which tasks wait for it. It states that other runs continue.
18. **FRT-FR-XAWL** The review verdicts of a stopped run are those of the run timeline under the failure view: each pass with its verdict, its findings, and where each one stands (per `RTL-run-timeline.md`). The tab gives the timeline the review profile of the item (RTL-FR-MHOG), and the failure view repeats no verdict.
19. **FRT-FR-JAYF** The failure view offers four actions, each with one line that says what it does: **Answer and continue**, **Restart the run**, **Re-plan the task**, and **Amend the HLD**.
20. **FRT-FR-BAOS** **Answer and continue** opens the answering surface of the run where the run rests in `awaiting_author`. It is disabled with a reason for a run in `failed`.
21. **FRT-FR-TEHT** **Restart the run** is the **Restart** of FRT-FR-LVGG. **Re-plan the task** opens the task in `CRA-task-approval.md` and says that an edit of its text resets its approval. **Amend the HLD** opens the linked HLD part in `HLE-hld-editor.md`.
22. **FRT-FR-HQHM** While the spend of the run's milestone or release reached its limit, a **cost-gate banner** stands at the top of the tab. It names the scope, the spend, the limit that was reached, and the count of runs in flight that continue.
23. **FRT-FR-RITP** The cost-gate banner offers **Keep paused** and **Raise limit…**. **Keep paused** collapses the banner for this tab and changes nothing.
24. **FRT-FR-LXBY** **Raise limit…** asks for a new money limit, a new token limit, or both, and invokes `"set factory limit (scope, limit)"`. After a raise that clears the gate, the banner offers **Resume new runs**, which invokes `"resume factory"`.
25. **FRT-FR-RQTO** The banner reads `"load factory spend (scope)"` when the tab opens and on `"factory changed"`.
26. **FRT-FR-VCUS** The tab hosts the docked Factory discussion of the surface `run`, or `failure` while the failure view shows, with the run as its subject (per `FFL-factory-floor.md`).
27. **FRT-FR-WNWQ** The tab logs each restart, discard, limit change, and resume through `LOG-logs.md`, with the run id and the outcome, and with no agent text.
27. **FRT-FR-IONJ** Where the default agent acted on the selected run alone (per `../core/MNT-maintainer.md`), a list under its nickname stands above the live output or the failure view, from `"list maintainer actions (run_id, since)"`. Each row shows the time and `message` or `restart`, and the text, escaped, on a line under them. A restart with the outcome `stopped_only` shows `stopped, not started again`. An action with the cause `external` also shows `by a remote agent`. It reads again on `"maintainer actions changed"`. With no action, nothing is shown.
28. **FRT-FR-AHWO** A run of an ad-hoc item (per `../core/FOR-factory-orchestrator.md` FOR-FR-VSBY) shows `AH-<n>` and the mark `off-HLD` in place of the HLD mark (per `CRA-task-approval.md` CRA-FR-VKDE) and id, in the tab label, the rail row, and the header.

## Wireframes
```
┌ Runs · M2   3 of 3 slots ─┐ ┌ <task title>   FA-16 · T3 · task/<branch>  [Pause][Restart][Discard] ┐ ┌ Discussion ─┐
│ ● asks you FA-16 T3 …     │ │ Pass 1 ✓ work · revise │ Pass 2 · awaiting author │ Review │ Proof │ Merge no pull request yet │ │             │
│   pass 2 · work · 12 min  │ │ ┌ question · implementation agent ───────────────────────────────┐   │ │ question ·  │
│ ● working  FA-5 CR-2 …    │ │ │ <question>                                                     │   │ │ no source   │
│ ● reviewing FA-5 CR-4 …   │ │ │ (1) <option>   (2) <option>                                    │   │ │ code        │
│ Waiting                   │ │ │ [Add a reason]         [Ask @agent] [Answer and continue]      │   │ │ …           │
│ ○ held FA-5 CR-3 · after… │ │ └────────────────────────────────────────────────────────────────┘   │ │ [Put option │
│ ○ blocked FA-11 T3 · waits│ │ The run continues from its checkpoint. The answer is saved.          │ │  2 in my    │
│                           │ │ Live output · pass 2 work · sandbox: docker · writes task/<branch>    │ │  answer]    │
└───────────────────────────┘ └───────────────────────────────────────────────────────────────────────┘ └─────────────┘

┌ ⚠ Cost gate: M2 has spent <money> of its <limit> limit. <tokens>. New runs are paused. 2 runs continue. [Keep paused][Raise limit…] ┐
│ failed  <task title> · FA-7 · T2 · task/<branch> · 3 of 3 passes                                                                     │
│ The review did not end inside the pass budget. The work stays on its branch. Nothing is merged. 2 tasks wait. Other runs continue.   │
│ What next   [Answer and continue] [Restart the run] [Re-plan the task] [Amend the HLD]                                               │
└──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────┘
```
- Layout notes: the rail has the fixed rail width of the design system. The main column and the discussion column use the split of `DDS-task-discussion.md` DDS-FR-PNXR. The cost-gate banner spans the tab's full width in the `--warn` tone and states the gate in words. State badges use the `badge` and `dot` classes in the tones of `GRU-graduation-runs.md`. The answering block keeps the measure of `GEA-graduation-escalation-answering.md` GEA-FR-DPTT.

## UI contract boundary
- **Owned by the UI**: the rail, the Waiting group, the Merge box of the pass strip, the failure view and its wording, the cost-gate banner and its collapsed state, the option transfer from a message to the answering surface, button enablement, and focus.
- **Delegated to backend (abstract)**:
  - `"get factory state"`, `"restart factory item (item_id)"`, `"resume factory"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"list maintainer actions (run_id, since)"` and the event `"maintainer actions changed"` — owned by `../core/MNT-maintainer.md`.
  - `"load factory spend (scope)"` and `"set factory limit (scope, limit)"` — owned by `../core/SPL-spend-and-limits.md`.
  - `get_graduation_run`, `get_graduation_capacity`, `pause_graduation_run`, `discard_graduation_run`, `read_graduation_logs`, and the events `"graduation queue changed"` and `"graduation run changed"` — owned by `../core/GRD-graduation.md`, through `GRU-graduation-runs.md`.
  - `answer_graduation_escalation` — owned by `../core/GRD-graduation.md`, through `GEA-graduation-escalation-answering.md`.
  - `"load isolation settings"` — owned by `../core/GSS-global-settings-storage.md`.
  - The docked discussion's operations are those of `FFL-factory-floor.md`.

## Non-functional requirements
- The tab renders agent output, findings, and questions as escaped text, on the terms of `GRU-graduation-runs.md`.
- The tab adds no state to a run. A run answered, paused, or discarded here is in the same state in the Runs panel.
