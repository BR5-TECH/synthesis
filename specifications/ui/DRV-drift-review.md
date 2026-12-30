# Drift review

**Spec code:** `DRV`
**HLD:** FA-22

## Intent
Where the author decides about the differences of a drift check (per `../core/DRF-drift-checks.md`). The page sorts them by what they need from the author, and not by where they are. Each of its steps asks one kind of question and has one primary act: confirm the old text, choose what to build, answer what only the author can say, and confirm the small corrections. The author sees a statement in plain words and what follows from an answer. The texts of the HLD, the specification, and the code stand behind one click. The page is short, and the conversation beside it takes each question and each wish that the page has no button for.

## Functional requirements
### Where it is
1. **DRV-FR-EFCV** The review is a thing of the Dashboard side (per `DSD-dashboard-side.md` DSD-FR-CBFB) and also has a tab of its own. Both show one state. It opens from the card of a check (per `DCC-decision-cards.md` DCC-FR-LSPZ), and from its entry in what waits (per `INB-decision-inbox.md` INB-FR-VRUM). It never opens by itself.
2. **DRV-FR-DZUI** **Check for drift** in the menu of the project line (per `PRL-project-line.md` PRL-FR-OGVE) puts the text `Check for drift: ` into the composer of the Dashboard conversation and moves the focus there. It starts nothing.
3. **DRV-FR-PFOO** The header shows the steps `Old text`, `Missing work`, `Your call`, and `Small corrections`, in this order, with a mark on each one that has no open difference. A step with no difference in this check is not shown. The page opens at the first step with an open difference, and the author can open each step at any time.
4. **DRV-FR-SHCD** A step shows at most 10 differences at a time, in the order of the backend. After an act on them it shows the next ones. The title counts all the open differences of the step, and one line says how many of them show.

### Old text
5. **DRV-FR-ZACW** Each difference is one row with its statement, the name of the decision that explains it, and the count of the sentences that change where there is more than one. Activating the row opens the edits in place, with the removed and the added words marked. The first row is open at first.
5. **DRV-FR-SQHV** An edit of a diagram, and an edit with more than 800 characters, is one line, `A diagram changes too.` or `A long text changes too.`, with **Show it**.
6. **DRV-FR-ZDSK** The primary act names the count of the edits that show, for example `Update the HLD in 5 places`, and answers `built` for each row that shows. Where an answer also makes work, one line says so.
7. **DRV-FR-QITE** **This is not right** in an open row invokes `"question drift (check_id, id)"`. The row then says `Moved to Your call` and leaves the act of the step.

### Missing work
8. **DRV-FR-GNRR** Each difference is one row with its statement, the reason of the recommendation, and the choices **Build**, **Drop**, and **Later**. The recommended one is selected at first. `Build` is the answer `design`, and `Drop` is `built`. The title counts the promises that are not built and the parts with untested behaviors, and leaves out a count that is zero.
8. **DRV-FR-OJYY** The muted line of a promise starts with `The feature is closed.` where its gap is `closed`, and with `No task holds it.` where it is `no_task` (per `../core/DRF-drift-checks.md`). It has no badge and no colour of its own.
   - *Why:* the author believes that a closed feature is done, so these rows tell the most. The core puts them first.
8. **DRV-FR-PZRR** A missing test is a suggestion, and one row for a part of the product, after the promises. Its choices are **Add tests** for `design`, **Not needed** for `built`, and **Later**. Activating its statement opens the behaviors that have no test, each one with its quote and the link of DRV-FR-ZLVO.
9. **DRV-FR-UKJH** The primary act **Continue** sends the choices of the rows that show. One line beside it counts what is built, dropped, tested, and left for later, for example `2 to build, 1 to drop, tests for 1 part`.

### Your call
10. **DRV-FR-JBEV** This step shows one difference at a time: its position, its question as the title, its statement, and its two answers, each one with its label and what follows from it. Activating an answer decides the difference and shows the next one.
11. **DRV-FR-ZRJK** A recommendation stands under the answers as one sentence of the agent with its reason. No answer is selected at first.
12. **DRV-FR-ZLVO** **Show what each one says** opens the quotes of the HLD, the feature, the specification, the code, and the test, each one with a link that names its file and its line and opens the file, and an HLD file at its feature. The link of a feature names its plan item and opens it. It is closed at first. An open row of `Old text` has the same link. In `Missing work`, activating the statement of a row opens its quotes.
13. **DRV-FR-BCEY** The foot holds **Decide later** and **Both can stay…**, which asks for a reason that can stay empty and answers `keep`.

### Small corrections
13. **DRV-FR-IYWP** This step shows its differences as rows, each one with its statement and the recommended answer in a few words, such as `correct the specification`. Activating a row opens the quotes, the other answer with what follows from it, and **This is not right**, on the terms of DRV-FR-QITE. Activating the other answer decides this row alone.
13. **DRV-FR-DROF** The primary act **Take these N** sends the recommended answer of each row that shows. One line beside it says what follows, in counts.
13. **DRV-FR-AOIG** The step comes last, and its rows never stand in `Your call`. The author can leave it open: the differences then wait, as each other one, and its foot offers **Plan the work** where work is to plan.

### The end
14. **DRV-FR-ZFRP** When the run of the check ended, no difference is open, and work is to plan, the page has the title `Everything is decided`, and one sentence counts the updated places of the HLD and the things that are left to build. Its primary act **Plan the work** invokes `"plan drift work (check_id)"`, and nothing else starts the plan. The proposal of the agent then opens in its place (per `DPR-dashboard-proposal-review.md`). The tab says that the proposal comes in the conversation of the Dashboard. Where the turn of the agent ends with no proposal, the page says so and offers **Plan the work**. With no work to plan, the page says that the HLD is true again for what was checked.
   - *Why:* planned work cannot be taken back, so the author can correct the last answer first.
15. **DRV-FR-VPAJ** Where differences are left for later and work is to plan, the foot of the last step offers **Plan the work**.
16. **DRV-FR-TJEM** Where parts are left, the end of the page and the folded card offer **Check the next part**, which invokes `"start drift check (request, continues)"` with this check and opens the page of the new one. Where a check continues this one already, it opens that check. On the page it stands after **Plan the work** where work is to plan. One line says how many parts are checked and how many are left. For a check whose run stopped and can go on, **Continue** stands in its place, on the terms of `DCC-decision-cards.md` DCC-FR-NWSK.
16. **DRV-FR-PUZE** Where the check found again only what earlier checks know (`known_open` of `../core/DRF-drift-checks.md`), the page has the title `Nothing new`, or `Everything new is decided` where it also had differences of its own, and says `N known differences are still open.` with a link that opens the check that holds them (`known_in`). It never says then that the HLD is true.
16. **DRV-FR-LAHW** Where open tasks hold promises (`planned`), the end of the page says `N more promises are in open tasks.` in one muted line, which asks for nothing.
16. **DRV-FR-VSMC** For a check of the area `design`, **Check the next part** starts the default agent, and the page waits for its first result on the terms of DRV-FR-CFBP. The line for the running part names the agent.
17. **DRV-FR-APTU** After each act, one line says what was done and holds **Undo**, which invokes `"undo drift (check_id, ids)"` for that act. A difference that the author left for later is open in the core, so its **Undo** invokes nothing. After **Plan the work** the page shows no such line.

### Other states
18. **DRV-FR-CFBP** While the check runs, the page shows the differences that are found already, and one line with the part that the agent compares now. The act of a step waits for no other part.
19. **DRV-FR-WSFY** Where something was not checked, the end of the page says `N things were not checked.` in one muted line with **Show them**, which opens them by their part, each one with its reason. A part that was not checked counts as one thing, with the reason of the agent, or else with its cause. The steps show nothing of it.
   - *Why:* a real check names about 20 of them, and they help with no decision.
20. **DRV-FR-KMMA** A refused answer keeps its row or its question open and shows the reason in words, with the action that helps, such as **Open the edits** for `proposal_pending`. A `difference_changed` refusal shows the new text.
20. **DRV-FR-DFCK** For `text_changed` the reason is `Another answer of yours changed this sentence.` where the error is by an `answer`, and that the HLD changed after the check otherwise. Its one action is **Ask <agent> for a new text**, which invokes `"rewrite drift (check_id, id)"`. While the agent writes, the row or the question says so and takes no answer, and the act of the step leaves it out. The new text then shows open, with the line `This text is new.`, and the author decides it.
20. **DRV-FR-XYVK** A question and an open row show each text in full, up to 300 characters of a question and 600 of a statement or a consequence. A closed row of `Old text` and of `Small corrections` shows at most 3 lines of its statement. A row of `Missing work` shows all of it, because the author decides it there. A question of more than 85 characters uses 16px. A name between back quotes shows as code.
21. **DRV-FR-ZKWM** The difference that is open or asked is the subject of the composer beside the page, as DSD-FR-OWCO does for an edit. The page has no button for a discussion.
22. **DRV-FR-VWEJ** The page is operable by keyboard alone. After an act the focus goes to the title of what shows next. The count of a step and its mark are not colour alone.
23. **DRV-FR-NKHV** Each act logs its kind, its counts, and its outcome through `LOG-logs.md`, with no text.

## User stories
- As an author, I want the easy differences in one act, so that I keep my attention for the real decisions.
- As an author, I want to read what follows from an answer, so that I choose well with no search in the code.
- As an author of a large project, I want one set of differences at a time, so that I can stop and go on another day.

## Wireframes
```
│ Drift                                                    ↗  ✕ │
│ Old text ────────── Missing work ───────── Your call ──────── │
│                                                               │
│ You decided 5 things later than the HLD                       │
│ The specifications and the code follow your newer decision.   │
│ ───────────────────────────────────────────────────────────── │
│ Work reaches the target branch by pull request.             ⌃ │
│ You decided this in <task>                                    │
│   After a ready review, [-the author selects …-] [+the pull   │
│   request of the stream takes the work …+].                   │
│   This is not right    Show what each one says                │
│ ───────────────────────────────────────────────────────────── │
│ A stream is removed after its pull request merges.          ⌄ │
│                                                               │
│ [Update the HLD in 5 places]  You can undo it.                │
```
```
│ ✓ Old text ──────── ✓ Missing work ─────── Your call ──────── │
│ Question 1 of 2                                               │
│ May Synthesis start a repair run without you?                 │
│ The HLD says that only you start runs. …                      │
│ ┌ Yes, for a repair ───────────────────────────────────────┐  │
│ │ A failed archive repairs itself while you are away. …    │  │
│ └──────────────────────────────────────────────────────────┘  │
│ ┌ No, only I start runs ───────────────────────────────────┐  │
│ │ A failed archive waits until you see it. …               │  │
│ └──────────────────────────────────────────────────────────┘  │
│ ◆ I lean to yes. The run changes only its own stream.         │
│ Show what each one says                                       │
│ Decide later   Both can stay…                                 │
```
- Layout notes: the title of a step uses 20px, a statement 14px, and the muted line 12px. The page has no filled ground, no badge, and no colour for a level. The accent marks the primary act, the steps that are done, and the step that shows.

## UI contract boundary
- **Owned by the UI**: the step that shows, the sets of 10, the open row, the choices that are not sent, the words of each act, and focus.
- **Delegated to backend (abstract)**:
  - `"start drift check (request, continues)"`, `"list drift checks"`, `"read drift check (check_id)"`, `"decide drift (check_id, answers)"`, `"question drift (check_id, id)"`, `"undo drift (check_id, ids)"`, `"plan drift work (check_id)"`, `"rewrite drift (check_id, id)"`, and the event `"drift changed"` — owned by `../core/DRF-drift-checks.md`.
  - `"continue graduation run (run id)"` — owned by `../core/GRD-graduation.md`.

## Non-functional requirements
- A check with 100 differences opens without a noticeable delay, because a step renders one set of 10.
