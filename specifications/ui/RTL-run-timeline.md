# Run timeline

**Spec code:** `RTL`
**HLD:** GR-4

## Intent
The part of the run region that shows how one pass of an implementation run leads to the next. A **pass strip** gives the passes of the run, and what is left of its budget, at a glance. The **timeline** under it opens the current pass into its steps and shows its review as the review works. The **findings ledger** beside it says where each review finding stands, from the review that raised it to the review that found it fixed. In a pull run, a **conflicts ledger** does the same for the paths that Git could not merge. The author reads one account of the run in the Runs panel (per `GRU-graduation-runs.md`) and in the Factory run tab (per `FRT-factory-run-tab.md`). Out of scope: the state and the actions of a run, the answers to its questions, the logs, and the wording of a stop, which other specs own; and a PR summary run, which has no pass.

## Functional requirements

### The whole
1. **RTL-FR-GIHW** The run region of every run but a PR summary run holds the pass strip at its full width. Under it, the timeline stands beside a side column with the conflicts ledger, the findings ledger, the path lists, the line of an open question, and the Escalations log, in this order. A part with nothing to show takes no space.
2. **RTL-FR-YTEV** The timeline takes the width that the side column leaves, and at least 600px. The side column takes at least 340px. Where the region cannot hold both, the side column goes below the timeline.
3. **RTL-FR-JGVW** A run whose observability record is at a version this build does not recognise shows no strip, no timeline, and no findings ledger. Everything else about the run still renders (per `GRU-graduation-runs.md` GRU-FR-CKOB).
4. **RTL-FR-RLOW** The user-visible text of these parts says **step** for a milestone and for an item of `../tools/MLT-milestone-tool.md`.
    - *Why:* In the Factory, a milestone is a group of features of the plan, and the same tab shows both.
5. **RTL-FR-BJWX** Every text that an agent wrote is escaped plain text (per `GRU-graduation-runs.md` GRU-FR-MRPE): a title, a `now` line, a `plan_change`, a description, a correction, a note, and a rationale. No path is read out of it. A finding ID and an entry of `affected_files` are set in the meta mono style.
6. **RTL-FR-UEBR** Each state is in words beside its mark, and a mark or a colour never carries it alone. For a step that waits, is active, or is done, whose marks differ in shape, that word is for assistive technology alone. The strip, the timeline, the steps of a milestone, and the rows of a ledger are lists. A control that folds states if it is open.
7. **RTL-FR-AEKL** The live mark is the only motion of these parts, and it stops under the reduced motion setting.

### The words of a run
8. **RTL-FR-GZJJ** The two phases of a pass have the words of the kind of run, from the stage labels of `../core/GOB-graduation-observability.md`: **work** and **review** for a task run, **reconciling** and **reviewing** for a pull run, **tasks** and **verify** for an apply run, and **reworking** and **reviewing** for a rework run.
9. **RTL-FR-AALI** The end of a run has the `done` label of the same stage labels. A pull run ends as **Pulled**, or as **Updated** where its source is the default branch. A run that ended without its result reads the label of those stage labels for it, and a pull run reads **Not pulled** or **Not updated**. Where the label is **Done**, a run that failed or was discarded reads **Ended**.

### Pass strip
10. **RTL-FR-OREM** The pass strip shows one box for each pass from the floor of the run's budget window to the pass the run is on, and always that pass. It shows no box for a later pass. Before the first dispatch it shows one box for pass 1. The last pass of a window of two or more says that it is the last.
    - *Why:* A pass that the run may never make is no part of the run, so it has no box.
11. **RTL-FR-GVKW** After the pass boxes, the strip states in words how many passes the budget still holds after the pass the run is on, for example "3 passes left". It states nothing where none is left, before the first dispatch, after a `ready` review or an advisory end, and for a run that has ended.
11. **RTL-FR-FDNN** After the passes, the strip shows a **Proof** box where the run's proof step is not off, and one end box. The end box has the label of RTL-FR-AALI. A host can give a **Merge** box in its place for a run that is not a pull run and that did not end as failed or discarded (per `FRT-factory-run-tab.md` FRT-FR-KFTA).
12. **RTL-FR-FZHV** The box of a pass that has started shows the pass number, its duration, a bar with a work part and a review part, and one line under the bar. A pass that has not started, a proof, and an end that is not reached are dashed boxes with no bar.
13. **RTL-FR-FWCT** The work part of the bar is complete where the work turn ended, live while it works, and stopped where the run stopped in it. While the pass is the current one and its steps are known, that part is divided by the done, the active, and the waiting steps.
14. **RTL-FR-IXYY** The review part of the bar is complete for `ready` and for an advisory end, a warning for `revise`, live while the review works, and stopped where the run stopped in it.
15. **RTL-FR-LNPK** The line under the bar states the work as `<done>/<total>` steps where they are known, with the state after it where the work stopped, and the review: `next`, `<n>/<total> checked` while it re-checks, `<n> findings` with the new and the unresolved ones together, or `ready`. A phase that asked the author reads `question open`.
16. **RTL-FR-AVJR** The step count of a turn counts each item, and each milestone that has no item. A skipped one is in neither number.
17. **RTL-FR-PEZC** The box of the current pass has the accent edge. Each box of a pass that has started is a control that opens that pass in the timeline and brings it into view, with its content under its header and nothing over it. Its accessible name states the pass, its state, and its counts in words.

### Timeline
18. **RTL-FR-LPTR** The timeline is one ordered list: the queue, each earlier pass, the work and the review of the current pass, what comes next, the proof, and the end. One line joins the marks. Each entry has one state in words: waiting, working, done, asked for a revision, waiting for you, stopped, blocked, or failed. The queue reads **started** once the run left it, and **stopped** for a run that ended in it. An end that is reached reads as its label alone, for example **Done** or **Merged**, and the end of a run that the author discarded reads **discarded**.
19. **RTL-FR-JMEL** The phase a run stands in is the current stage of its observability record, or, for a run that failed or was discarded, the stage it left last. A run that is not working shows no phase and no step as working.
20. **RTL-FR-YXWK** A phase that the run stopped in names the short cause of the stop. While the run is `interrupted`, that is the cause its interruption reason names, also for a stop in the proof step. A run at rest on its total time limit, on checks that did not pass, or on its plan names that. A blocker, a failure, and a question have their own statement in the region, so the phase names none.
21. **RTL-FR-CSZH** An earlier pass is folded to its number, its verdict in words, one sentence that counts its new findings by severity and those of them that are still open, the ID of each new finding, and its duration. A resolved ID has the resolved style and a check mark. The sentence is made from counts alone.
22. **RTL-FR-NVFD** An open earlier pass shows its steps and its review as they ended. The current pass is always open. When the author opens or folds a pass and its header is then outside the visible part of the region, the region scrolls that header into view.
23. **RTL-FR-HGAS** The work and the review of each open pass offer **Log**, which opens the log window for that phase and that pass (per `GLW-graduation-log-window.md` GLW-FR-ALZI). The queue and the end offer it too. **Log** is enabled by GRU-FR-TQJW of `GRU-graduation-runs.md` alone, and a disabled one says that the phase holds no log yet.
24. **RTL-FR-MVQK** An open pass offers two disclosures, closed by default: what the pass was asked to do, and, where the review gave one, what the next turn was told. Each shows the whole text of the pass record.
24. **RTL-FR-BUPD** An open pass lists each branch update of the pass (`../core/RBU-run-branch-update.md` RBU-FR-MZEC): the source branch and, in words, that it merged, that nothing was new, or that it failed with the reason. A merge with conflicts names the conflicting paths.
25. **RTL-FR-SFJU** While the review of the current pass has given no verdict and the run has not ended, the entry after it says what comes next: the next pass or the end, by the verdict; or, on the last pass of the budget, that the run comes to the author if the review asks again.
26. **RTL-FR-GJAC** A run that rests on a spent pass budget shows an entry that says so and counts the findings that stand. The entry of the proof holds the proof line of `GRU-graduation-runs.md`. A run with no findings ledger counts those of its last review. The entry of the end holds the commits of the run or, for a pull run, its result.

### The work of a pass
27. **RTL-FR-NTFC** The work of a pass shows the steps of the newest milestone snapshot of its work turn, in snapshot order. While the turn works, it also states the time since that snapshot, as "updated 4 min ago".
28. **RTL-FR-PDYN** The work of a pass that started with open findings names them in one line: the ID and the severity of each. They are the findings that the latest review before it left open.
29. **RTL-FR-GJOL** A milestone shows its state, its title, the ID of each finding and conflict that its items address, once each in ID order, and its step count where it has items. A milestone whose items are all done or skipped is folded, and the author can open it.
30. **RTL-FR-QHCK** An item shows its state, its title, and the IDs it addresses. An active item, and an active milestone with no active item, shows how long it has been active, in whole minutes, with "under 1 min" below one minute.
31. **RTL-FR-MQEN** The states of a step are **waiting**, **active**, **done**, and **skipped**. Where the turn has ended, a step that was active reads **not finished**, and a step that was waiting reads **not started**. The step at the anchor of a question is the exception (RTL-FR-NXED).
32. **RTL-FR-UHIU** In a list of more than 8 milestones, the leading done and skipped ones fold into one row: "N done", or "N done or skipped" where one is skipped. The row is a control that opens and closes them, and it stays as set while the run stays selected.
33. **RTL-FR-BEPU** While the current turn works and no question of it waits, its **now line** stands under its first active item, else under its first active milestone, else under the title of its phase. The text of the line is that of `GRU-graduation-runs.md` GRU-FR-NPQY.
34. **RTL-FR-EUKG** From revision 2 on, the work states the revision of its steps and the `plan_change` that made it. A step whose title is not in the revision before has the mark "new in revision N". A step of the revision before that is gone shows once, struck, with "dropped in revision N".
35. **RTL-FR-MMTM** The marks of RTL-FR-EUKG compare the newest snapshot with the newest one of an earlier revision among the 20 newest snapshots of the turn. Where none of them is of an earlier revision, no step has a mark.
36. **RTL-FR-DARU** The work of the current pass of an apply run also shows the task sentence and the check state of `GRU-graduation-runs.md` GRU-FR-PXCW and GRU-FR-HZLV.

### The review of a pass
37. **RTL-FR-UUFI** A review that has not started states how many open findings it re-checks and that it then reads the rest of the work. One that ended without a verdict says so. One that asked the author shows the steps of its turn.
38. **RTL-FR-OSCH** A review that works shows one row for each finding that was open when it started: its ID, its description on one line, and **waiting**, **checking**, or **checked**, from the item of the review turn that addresses it. No row says that a finding is resolved.
    - *Why:* The verdict is one answer at the end of the turn, so nothing is known of a result before it.
39. **RTL-FR-HPTU** Under those rows, a review that works shows the other steps of its turn as RTL-FR-GJOL does, and a box that says that the verdict is pending and what each verdict leads to. It shows no new finding.
40. **RTL-FR-ZMDL** A review turn of a protocol agent has no live steps. Its rows show no state, and one line says that this agent reports no live steps.
41. **RTL-FR-QPWG** A review with a verdict shows the verdict in words, the rationale in a disclosure that is closed by default, each re-checked finding as **resolved** or **still open** with the reviewer's note under it, and each new finding as a card.
42. **RTL-FR-OZRE** The card of a finding shows its ID, its description, its severity in words, its first affected path with the count of the others, and its correction. A `plan` finding says that it is about the plan. All affected paths are in the accessible name of the path.
43. **RTL-FR-MHOG** A host can name the review profile of the run, and the review of each pass then shows it.

### Findings ledger
44. **RTL-FR-KNAT** The findings ledger shows every finding of the run's findings ledger (per `../core/GXD-graduation-execution.md` GXD-FR-MCKO), grouped by the review that raised it, the newest review first. Its header states the count of findings and of those reviews, one bar shows the share of each state, and one line counts the states in words.
45. **RTL-FR-PVJR** A row shows the ID, the description on one line, and one state: **verified** for a resolved finding, **advisory**, **fixing**, **fixed**, **in plan**, or **open**. An open finding that a review found unresolved also says "still open after N reviews".
46. **RTL-FR-FZZP** The state of an open finding comes from the steps of the work turn that follows the latest verdict. It is **fixing** while the turn works and an active item addresses it, **fixed** where every item that addresses it is done, **in plan** where another item addresses it, and **open** where none does. A skipped item counts as none.
47. **RTL-FR-LILR** A row is a control. It opens the pass and brings into view the first item that addresses the finding, else the review that raised it. Its accessible name holds the whole description and the state.
48. **RTL-FR-GHQZ** A run with no findings ledger lists the findings of its pass records. A finding with no ID shows `R<pass>.<n>` by its place in the record, and "raised in pass N" in place of a state. That ID is never stored.

### Conflicts ledger
49. **RTL-FR-BOGV** The conflicts ledger of a pull run shows each path that Git could not merge: its conflict ID (per `../ai/GRL-graduation-loop.md` GRL-FR-TDYL), the path, what each side did to it, and a state. The sides are the local branch and the source ref of the pull. Its header states the count and how many paths the pull changes in all. Where Git settled every path, one line says so.
50. **RTL-FR-XUCR** The state of a conflict is **settling**, **settled**, or **in plan** by the rules of RTL-FR-FZZP over the work turn of the current pass, and **unresolved** where no item of pass 1 addresses it. In a later pass, it shows no state. After a `ready` review it is **reviewed**. Until then, the ledger says that the agent reports these states.

### Reads
51. **RTL-FR-OWMG** The steps of a turn are read as the newest `milestone` record of its phase and pass, through `read_graduation_logs` with `kinds` set to `milestone` and `limit` set to 1. Those of the work turn of the current pass, and of its review turn while that works or its question waits, are read when the run is selected, when its state, phase, or pass changes, and, for the turn that works, on an append event of GRU-FR-QKSY of `GRU-graduation-runs.md`.
52. **RTL-FR-WLNG** The snapshots of RTL-FR-MMTM are one more read with `limit` set to 20, made when the revision of the shown steps changes. The steps of an earlier pass are read when the author opens it, and are kept while the run stays selected.
53. **RTL-FR-COWN** A summary that does not read as a milestone snapshot is ignored and is never an error. A read that fails leaves the view as it was, and a read that returns what is shown changes nothing on screen.
54. **RTL-FR-ATYO** The findings and their states are read from the run record alone. No finding is read from a log.
55. **RTL-FR-QAMA** The times of these parts advance once a minute without a read, only while a turn of the selected run works or its question waits.
56. **RTL-FR-DMRK** When the selection moves to another run, nothing that these parts drew for the run before stays, however often it moves and however many records the activity stream appends.
57. **RTL-FR-STKO** Opening a pass and a read that fails are `DEBUG` log records with the run id, the phase, and the pass. No record holds a title, a finding, or an ID of one.

### The question of a run
58. **RTL-FR-HJEI** A run that waits for an answer, at rest or while its turn still runs (per `GRU-graduation-runs.md` GRU-FR-TWVA), shows the answering surface of `GEA-graduation-escalation-answering.md` in the timeline, in one card at the **anchor** of the question, and at no other place of the region. The anchor is the first active item of the newest snapshot of the turn that asked, else its first active milestone, else the phase of that turn.
    - *Why:* The step that the agent worked on is most of the context of its question.
59. **RTL-FR-NXED** The step at the anchor has the question mark in the place of its own mark, and reads "asked here" with the time since the question. With no such step, the phase states that time. Every other step keeps the state of RTL-FR-MQEN, so a turn that has ended shows none as active.
60. **RTL-FR-WUSB** The milestone that holds the anchor stays open, so no fold hides the card. What a host adds to the answering surface stands in the card, under it. From the moment the author enters the card, it stays where it is until the question goes, so no read takes the focus or a sent answer from it.
61. **RTL-FR-NKIR** While a question waits, one line above the Escalations log shows the first question and the count of the others. It is a control that brings the card into view. The box of the strip whose phase asked does the same.
62. **RTL-FR-THRT** After an accepted answer, the card and the line go, and the answer is in the Escalations log.

## Wireframes
```
┌ Pass 1 ────── 14 min ┐ ┌ Pass 2 ───── 9 min ┐               ┌ Done ┄┄┄┄┄┄┐
│ ━━━━━━━━━━━ ━━━━━    │ │ ━━━━ ━━ ┄┄┄ ┄┄┄┄┄  │  1 pass left  ┆ after a    ┆
│ work done 4 findings │ │ work 4/15     next │               ┆ ready      ┆
└──────────────────────┘ └────────────────────┘               └┄┄┄┄┄┄┄┄┄┄┄┄┘
┌ Passes and steps ───────────────────────────────┐ ┌ Findings ── 4 from 1 review ┐
│ ✓ Queued                                  [Log] │ │ ━━━━━━ ━━ ━━━━━━━━          │
│ ↻ Pass 1  asked for a revision           14 min │ │ 1 fixing · 3 in plan        │
│   1 critical, 3 major. 4 still open.            │ │ PASS 1 REVIEW               │
│   R1.1 R1.2 R1.3 R1.4                           │ │ R1.1 Runs start with… fixing│
│ ● Pass 2 · work   working   updated 1 min [Log] │ │ R1.2 Remount drops… in plan │
│   In from the review: R1.1 critical  R1.2 major │ │ …                           │
│   ✓ Read the project rules                  3/3 │ └─────────────────────────────┘
│   ● Add the identity blocker     R1.1       1/3 │ ┌ ▸ Changed · 541 ────────────┐
│     ✓ Add it to the blocker list   R1.1         │ └─────────────────────────────┘
│     ● Describe the gate            R1.1   2 min │ ┌ ▸ Escalations log · 5 ──────┐
│       Now  Writing the remount calls            │ └─────────────────────────────┘
│     ○ Add the scenarios                         │
│   ○ Run the full checks                         │
│ ○ Pass 2 · review   waiting                     │
│   Re-checks 4 open findings, then the rest.     │
│ ○ Pass 3 or done    by the verdict              │
└─────────────────────────────────────────────────┘
```

```
│ ● Pass 2 · review   working               [Log] │
│   ✓ R1.1  Runs start with no identity   checked │
│   ● R1.2  Remount drops the run        checking │
│   ○ R1.3  No test for archived runs     waiting │
│   ┌ Verdict pending ──────────────────────────┐ │
│   │ A revision sends the open findings to     │ │
│   │ pass 3, the last pass.                    │ │
│   └───────────────────────────────────────────┘ │
```

```
│ ↻ Pass 2 · review   asked for a revision  [Log] │
│   ▸ Why the review asked for a revision         │
│   ✓ R1.1  Runs start with no identity  resolved │
│   ! R1.2  Remount drops the run      still open │
│       The region still resets the selection.    │
│   ┌ R2.1  The gate runs twice  major   gate.ts ┐│
│   │ Correction: Call the gate once.            ││
│   └────────────────────────────────────────────┘│
```
```
│ ◇ Pass 2 · work   waiting for you         [Log] │
│   ✓ Read the project rules                  3/3 │
│   ‖ Add the identity blocker     R1.1       1/3 │
│     ✓ Add it to the blocker list   R1.1         │
│     ◇ Describe the gate   R1.1  asked here 3 min│
│     ┌──────────────────────────────────────────┐│
│     │ Work turn            Question 1 of 1     ││
│     │ Should a run with no identity fail?      ││
│     │ ( ) Fail when queued                     ││
│     │ ( ) Wait in the queue           [Submit] ││
│     └──────────────────────────────────────────┘│
│     ○ Add the scenarios             not started │
```
- Layout notes: the timeline and each ledger are cards on the canvas tone with a one-pixel edge, and the strip boxes have the same edge. The boxes of the strip share the width and wrap where they do not fit. Marks sit in one column, and the line that joins them is one pixel. An item is indented under its milestone. Nothing scrolls sideways at any width. All colours and sizes are tokens of the design system, in both themes.

## UI contract boundary
- **Owned by the UI**: which passes and milestones are open, the state each step and each finding shows, the marks and the words of each state, the display ID of a finding that has none, the count sentences, the revision marks, and the control that a strip box and a ledger row are.
- **Delegated to backend (abstract)**:
  - `read_graduation_logs`, `get_graduation_run`, and the event `"graduation log records appended"`, through `GRU-graduation-runs.md`.
  - `branchUpdates` of the run record (`../core/RBU-run-branch-update.md`).

## Non-functional requirements
- An append event costs at most one read of one record for each reader that shows the turn that works, and never two reads of one reader at the same time.
- A run of 10 passes with 30 findings each renders without a pause of the panel.
