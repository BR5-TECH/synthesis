# Decision cards

**Spec code:** `DCC`
**HLD:** FA-5, FA-7, FA-14, FA-22

## Intent
A decision in the Dashboard conversation is a card: the question, the facts that the decision needs, and the click of the author. The author decides where the talk is, and does not leave it for another tab. The agent can bring a card and explain it, but it never decides: each button of a card is an act of the author, and it calls the same operation as the tab of that work. After the decision the card becomes one quiet line, so the talk stays easy to read. A box is only for a thing that the author can act on. A card never hides a fact that would stop the author. Where the facts do not fit on it, it opens the full surface. Out of scope: the rules of each decision, which their modules own.

## Functional requirements
### All cards
1. **DCC-FR-WLMH** A card stands in the conversation for each inbox item that a comment names (per `../tools/FTL-factory-tools.md` FTL-FR-BXFR), and for the item that the author opened from the project line, the side, the changes, or the open topics.
2. **DCC-FR-UOJW** A card that the author opened is the **current card**. It stands under the last message, above the composer, and is not stored. Opening another one replaces it, and **Close** removes it. A comment that names the same item shows its card in place of it.
2. **DCC-FR-WYWI** Where more than one comment holds a card of the same item or of the same edits, the newest of them holds the card. Each earlier one shows one quiet line (per `DSH-dashboard.md` DSH-FR-YDRX) whose name goes to the card.
3. **DCC-FR-NGIZ** An open card has the accent border, a title that is a question or an act, its facts as rows of one label and one value, and one row of actions with the primary action first. A decision that only the author can make says so in words at the end of that row.
3. **DCC-FR-JOVB** A card with a border always holds at least one action that works now. A card that has none is one **quiet line** (per `DSH-dashboard.md` DSH-FR-YDRX). An action is disabled only while one works, or until the author enters what it needs. While the page of a card shows, the acts stand there (per DPR-FR-BPCL).
   - *Why:* a box that does nothing looks like work for the author.
4. **DCC-FR-FPVN** A card reads its facts when it shows and again on `"factory changed"`, `"factory inbox changed"`, and `"graduation run changed"`. What the author entered stays.
5. **DCC-FR-RYKK** An action is single-flight: the card shows that it works and refuses a second click until the answer arrives.
6. **DCC-FR-PBFN** A decided card becomes one quiet line in its place: the result in one word, the question or the subject, the answer or the reason of a refusal, and the time. It reads them from its entry (per `../core/CTL-conversation-timeline.md`). The subject is a link that opens it in the side. The decision of a current card shows in the decision row of `DSH-dashboard.md` DSH-FR-SFTB.
7. **DCC-FR-EICT** A refused decision keeps the card open and states the reason in words at its foot, with the action that helps where there is one, such as **Open the merge**.
8. **DCC-FR-XMTY** An item that left the inbox with no decision on this card becomes the quiet line `Closed`, its name, and the reason where it is known, such as `The run stopped before the answer`. So does a proposal, an edit, and a question that is gone. An item that was decided on another surface shows as a decided one.
8. **DCC-FR-KEUL** While the facts of a card are read, it says so in one quiet line. Facts that cannot be read are one quiet line with the reason and **Try again**.
9. **DCC-FR-JRZT** Each decision passes the discussion and the comment of the card to its operation, so that the decision record can name them (per `../core/CTL-conversation-timeline.md` CTL-FR-FCTC). The current card passes the discussion alone.
10. **DCC-FR-BFIX** The decision of a card that a comment of the agent holds starts one turn of the agent, which gets the words of the decision and its reason. A **Go** that also accepts the rows of a proposal starts one turn, and not a second one for the rows (per `../core/MPR-map-plan-proposals.md` MPR-FR-GOKE). The decision of a current card starts none.
10. **DCC-FR-OURQ** The decisions of DCC-FR-BFIX that the author makes in one conversation within 3 seconds after the first one start one turn together, which gets the words of each. A decision while a turn of the agent runs there goes to that turn.
11. **DCC-FR-UYDF** The names of an item, a run, and a file on a card are links that open them in the side.
12. **DCC-FR-BRCY** A card is operable by keyboard alone. When it appears, the focus stays where it is. After a decision the focus goes to the composer.
13. **DCC-FR-TBHD** The agent has no tool that activates an action of a card. No action of a card runs from a spoken word alone.
   - *Why:* a wrong word in a noisy room must not merge a change.

### One card for each kind
14. **DCC-FR-SJDB** The card of a **run question** holds the question block of `GEA-graduation-escalation-answering.md`, with the item, the pass, and the minutes that are left. Its primary action is **Answer**.
15. **DCC-FR-DRQG** The card of a **merge** has the title `Merge <task> into <branch>?` and the facts **Review** with the verdict and the pass, **Checks**, **Proof** with a link that opens it, **Change** with the count of files and the added and removed lines, and **Merge rule**.
16. **DCC-FR-DNEH** Its actions are **Merge** and **Send back…**, on the terms of `MGD-merge-decision.md` MGD-FR-INYI and MGD-FR-MWJB. While the state is not green, the card names each reason, and **Merge** is replaced by **Open the merge**, which opens the merge decision tab.
17. **DCC-FR-TEVZ** The card of a **go** states what the Go does in the words of `BTD-batch-decision.md` BTD-FR-UXFX. It lists each task that it approves with a link to its text, the overlaps, and the limit of the milestone from 80% of it.
18. **DCC-FR-GZUK** Its primary action **Go** invokes `"go factory (scope, plan_revision, seen, order, hold, merge_rule)"` with what the shown preview answered. **Choose…** opens the Go window. Where the preview holds an overlap or an item that was changed, or names more than 6 tasks, **Choose…** replaces **Go**. **Reject…** stands last (DCC-FR-SEEQ).
   - *Why:* these need a choice for each row, and the window has the room for it.
18. **DCC-FR-SEEQ** **Reject…** on the card of a go shows the reject form in place of the actions, on the terms of `INB-decision-inbox.md` INB-FR-CUIJ, INB-FR-CEUV, and INB-FR-DXLC. **Reject** there invokes `"reject inbox item (id, basis)"` with the reason.
19. **DCC-FR-QYYU** The card of a **failed run** states the cause in words, the passes, and what waits for the item. Its actions are **Start again**, **Send back…** where the run has a pull request, and **Open the run**. **Discard…** stands in its menu and asks one time. The question says that the commits stay on the task branch, and what the task then waits for (per `FRT-factory-run-tab.md` FRT-FR-AYNV).
20. **DCC-FR-LLJC** The card of the **cost gate** states the scope, the spend, and the limit. Its actions are **Raise the limit…**, which opens the dialog of `PRL-project-line.md` PRL-FR-DEIV, and **Resume new runs**.
21. **DCC-FR-UFFJ** The card of **edits** of a document has the title `N edits in <file>`, one numbered row for each edit with its title and its section, and `Diagram` for an edit of a diagram with the count of new and changed steps. Its actions are **Accept all N**, **Reject all**, and **Open the document**.
22. **DCC-FR-FVVS** Activating a row shows that edit in the side. The row of an edit that is decided shows its result, and the title counts the ones that wait. A row has the mark of the edit in review only while its document shows. The row and the edit in the document are one state (per `PCR-prompt-change-review.md` PCR-FR-27).
22. **DCC-FR-PSCY** While an edit waits, the card of **edits** holds the destination line of `PCR-prompt-change-review.md` PCR-FR-KDGK. The quiet line of accepted edits names the branch or the task where they are, where that is not the active worktree. The name of a stream or of the branch of a task opens the file there.
23. **DCC-FR-ALGV** The title of an edit is the one that the agent gave it, else the first words of its new text. Its section is the nearest heading above it.
24. **DCC-FR-XVCS** Edits of several documents in one comment make one card. Its title counts the documents, its rows stand under the name of each document, and the next document opens in the side after the last edit of the one before is decided. One act on all of them starts one turn of the agent, after the last document.
25. **DCC-FR-BVEL** The quiet line of accepted edits holds **Undo** while the file did not change since then (per `../core/PCP-prompt-change-proposals.md` PCP-FR-NTEQ). It takes back the last acceptance, and the card opens again. A refused undo says why.
26. **DCC-FR-QUUO** The card of a **go** for a package or for the rows of a plan proposal is the one of `DPR-dashboard-proposal-review.md`, whatever discussion holds the proposal. The item opens the page of that proposal from each list. A queue, a focus, and a run start proposal have the cards of `FFL-factory-floor.md`.
27. **DCC-FR-ZIOD** The card of a **follow-up** states its title, the start of its text, the run, the reason, and after which task it starts. **Read it all** opens its page (per `DPR-dashboard-proposal-review.md` DPR-FR-OZTN). Its actions are **Go**, **Add to the plan only**, and **Dismiss…**, which invoke `"decide follow up (run_id, follow_up_id, decision)"` with `go`, `plan`, and `dismiss`. For a run of no feature, **Create task** stands in place of the first two.
27. **DCC-FR-XHZO** The card of a **request question** has the title `Questions about <request>`, the fact **From** with the name of the source, and the question block of `DQA-discussion-question-answering.md` for the set of its thread. **Open the request** opens the request tab (per `RQT-request-tab.md`).
27. **DCC-FR-WDHZ** The card of a request question whose set does not wait any more is the quiet line `Closed` with `The questions are answered or closed.` The thread of the request says who answered.
27. **DCC-FR-OGOR** The card of a go shows the fact **From** where its item has `from`.
27. **DCC-FR-NLUZ** The card of a **conflict** has the title `N conflicts with <name>` and one row for each conflict with its question and the answer of the agent. Its actions are **Use the N answers** (per `CFP-conflict-panel.md` CFP-FR-PUSD) and **Open the conflicts**, which is the primary one where no answer exists. A row opens the panel at its conflict.
27. **DCC-FR-LSPZ** The card of a **drift check** shows, while the check runs, its request, its part, its agent, and **Stop**, which discards its run and no other one. After the end it shows one row for each kind that has a difference: the count, `The HLD is behind`, `Work is missing`, `Only you can say`, or `Small corrections`, and one sentence that says what the author does. A missing test counts as work that is missing. Where open tasks hold promises, the foot says `N more promises are in open tasks.`
27. **DCC-FR-VZRU** Its primary action is **Start**, which opens the page of `DRV-drift-review.md`. While the page shows, the card is one line. A decided check becomes a quiet line with the count of its differences and of the changed places of the HLD, with **Undo**, and with **Check the next part** where parts are left (per `DRV-drift-review.md` DRV-FR-TJEM).
27. **DCC-FR-RKJG** The card names what was compared: `HLD and features with the specifications`, or `HLD and specifications with the code and the tests`. A check of the area `design` has no **Stop**: the author stops the turn of the agent.
27. **DCC-FR-MGIY** A check with no difference is one quiet line after its end: `The check found no difference.`, `The check compared nothing.` where no part has a result, or `Nothing new. N known differences are still open.` with a link to the check that holds them (per `DRV-drift-review.md` DRV-FR-PUZE).
27. **DCC-FR-NWSK** A check whose run the author paused, that failed, or that was stopped says so in one sentence with its reason, and says how many parts are checked and how many are left. It offers **Continue**, which goes on in the same run, where the run accepts it, and **Check the next part** otherwise. What it found can be decided before that. A card of a check never goes away without a word.
27. **DCC-FR-FMRI** **Dismiss…** on a follow-up, and **Reject…** on a queue proposal and on a focus proposal, show the same form in place of the actions, with **Dismiss** or **Reject**, and **Cancel**. The reason goes with the decision (per `../core/CTL-conversation-timeline.md` CTL-FR-YLZL).
28. **DCC-FR-PVGX** A question set of the agent (per `DQA-discussion-question-answering.md`) for a topic that was open before (per `../core/TPL-conversation-topics.md` TPL-FR-QHKG) adds the line `From` with the day of the topic, and the action **Not needed any more**, which invokes `"drop conversation topic (topic_id)"` and closes the set.
29. **DCC-FR-DHZH** Each decision on a card logs its kind and its outcome through `LOG-logs.md`, with no name and no text.

## User stories
- As an author, I want to answer a question of a run where I talk, so that a small decision costs me seconds.
- As an author, I want to see the review, the checks, and the proof on the card, so that a merge in the conversation is no blind click.
- As an author, I want to take back edits that I accepted too early.

## Wireframes
```
┌ Merge Tokenize card numbers into main? ───────────────────────┐
│ Review      Ready, pass 2 of 3                                │
│ Checks      Passed                                            │
│ Proof       Read the proof                                    │
│ Change      6 files +214 −38                                  │
│ Merge rule  Ask me                                            │
├───────────────────────────────────────────────────────────────┤
│ [Merge]  Send back…                         Only you can merge│
└───────────────────────────────────────────────────────────────┘
  Merged Tokenize card numbers                              13:14
┌ 4 edits in payments-hld.md ──────────────── Open the document ┐
│ 1  In parts, up to 60 days                             Refunds│
│ 3  The drawing of the refund steps                     Diagram│
│    1 step new, 3 changed                                      │
├───────────────────────────────────────────────────────────────┤
│ [Accept all 4]  Reject all       Or decide each one in the text│
└───────────────────────────────────────────────────────────────┘
```
- Layout notes: a card uses the card rules of `DDS-task-discussion.md` DDS-FR-BRHN. The row of actions has the ground `--bg-surface`. A quiet line has no border and no ground, and its link is underlined in `--border-3`.

## UI contract boundary
- **Owned by the UI**: the form of each card, the current card, the folding, the texts of the results, focus, and the routing of each link.
- **Delegated to backend (abstract)**:
  - `"list factory inbox"`, `"reject inbox item (id, basis)"`, and the event `"factory inbox changed"` — owned by `../core/DIB-decision-inbox.md`.
  - `"answer graduation escalation"`, `"decide follow up (run_id, follow_up_id, decision)"`, `"discard graduation run (run id)"`, `"continue graduation run (run id)"`, `"list graduation queue"`, and the event `"graduation run changed"` — owned by `../core/GRD-graduation.md`.
  - `"merge factory item (item_id, expected_head, accept_reasons)"` — owned by `../core/FMR-factory-merge-rule.md`.
  - `"go factory (scope, plan_revision, seen, order, hold, merge_rule)"`, `"preview factory go (scope, order)"`, `"send back factory item (item_id, instruction)"`, `"restart factory item (item_id)"`, `"resume factory"`, `"get run change facts (run_id)"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"drop conversation topic (topic_id)"` — owned by `../core/TPL-conversation-topics.md`.
  - The operations on edits are those of `PCR-prompt-change-review.md`.

## Non-functional requirements
- A card adds no rule to a decision. The core refuses on a card what it refuses on the tab.
- No fact of a card is an estimate of the agent. Each one comes from a loader.
