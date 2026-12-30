# Dashboard proposal review

**Spec code:** `DPR`
**HLD:** FA-2, FA-4, FA-14

## Intent
Where the author reads and decides the work that the agent proposes in the Dashboard conversation. A proposal is a card in the conversation and one page in the side: the feature with its stories, and each task with its full text, with nothing folded and no list to click through. One act decides all of it. The author reads the page while the talk stays in view, so a doubt becomes a message and not a second visit. After the decision the same page stays one click away, read-only. A follow-up that a run proposed has the same page and the same acts, so it takes one decision too. Out of scope: the review sheet of the other tabs, which is `MPV-map-proposal-review.md`'s, the Go window with its choices for each row, which is `BTD-batch-decision.md`'s, and the rules of a decision, which their modules own.

## Functional requirements
### The card
1. **DPR-FR-QMTA** A comment that carries a plan proposal renders one card below its body in the Dashboard conversation. The newest comment of a proposal holds the card. An earlier comment of the same proposal shows one quiet line (per `DSH-dashboard.md` DSH-FR-YDRX), whose name opens the page.
2. **DPR-FR-HWSE** The title names the work: `New feature: <name>`, `New defect: <name>`, `New milestone: <name>`, `New task: <name>`, `Existing feature: <name>`, `Existing defect: <name>`, or `Existing task: <name>` for a row that takes a ticket, or `Change of <what>: <name>` where the proposal is about one thing, else `Plan proposal`. Under it stands the value line of the feature, or the first paragraph of its text.
3. **DPR-FR-ZKRB** The card shows the facts **You decided** and **Touches** where the proposal carries them (per `../core/MPR-map-plan-proposals.md` MPR-FR-XWDC).
4. **DPR-FR-UVNO** The card lists the parts of the proposal in the order of the work: the tasks of one feature, or the features of a milestone with the count of their tasks. Each row states what it waits for, and `left out`, `changed`, or its result.
5. **DPR-FR-JXFI** Activating the title or a row opens the page in the side at that part. The complete card is no button.
6. **DPR-FR-BPCL** While the page of the proposal does not show, the card holds **Read it all** and the acts of the page (DPR-FR-ESGD). While the page shows, one line in their place says that the author decides at the right.
   - *Why:* the same primary action two times on one screen makes the author ask if they differ.
7. **DPR-FR-OTYM** A card with no row that waits becomes one quiet line: the result in one word, the name, what was approved, added, and started in words, and the time. The name opens the page. A proposal with a failed row, or with a task that is not in the plan, keeps its card open and says so.
7. **DPR-FR-ZGNI** The card also shows a proposal of another discussion, where the agent brings its item (per `DCC-decision-cards.md` DCC-FR-QUUO). It then has the fact **From** with the place of the proposal. The reason of **Reject…** goes to the discussion of the proposal, as on its page (DPR-FR-WVMJ).

### The page
8. **DPR-FR-VDGK** The page is the kind **proposal** of the side (per `DSD-dashboard-side.md` DSD-FR-CBFB). Its header shows the name of the work and its counts. It has no tab.
9. **DPR-FR-SEAJ** The page shows each part in full, in the order of the work: a milestone, then each feature with its tasks after it, then each other row. A feature stands after the features that its tasks wait for. No text is folded, and one scroll shows all of it.
10. **DPR-FR-NFQX** A part shows what it is, when it starts or what it waits for, its name, its fields, and its text as rich text. A Gherkin scenario shows as a card with its name and its steps.
11. **DPR-FR-WLRU** Where the proposal has more than one part, a row of buttons under the header goes to each part, and marks the one in view. A milestone lists its features before their text.
12. **DPR-FR-IYHP** A part that changes a thing of the plan shows the old and the new value of each field, and marks the added and the removed words in its text.
12. **DPR-FR-EMTW** A part that takes a ticket (per `../core/MPR-map-plan-proposals.md` MPR-FR-XTPU) shows `Ticket #N` as a link that opens the issue in the browser of the system. Its text is the text of the ticket.
12. **DPR-FR-AWMC** Where such a part changes a field of the ticket, one line names each field that changes on GitHub, also a line that the plan writes into its text, such as the HLD line. The part shows the old and the new value on the terms of DPR-FR-IYHP.
12. **DPR-FR-YFJU** **Keep the ticket as it is** on that line takes the title and the text of the ticket back, as an edit of the author. The line then names what still changes, or says that the ticket stays as it is, and offers **Take the change**. The task text and the fields that the plan needs do not change.
13. **DPR-FR-CMZE** When the agent changes the proposal, the page shows the new text in place with marks against the text that the author saw before. One line says how many parts changed, and offers the text without marks. A part that is new or that has another title, order, or value has a mark too.
14. **DPR-FR-GOTB** **Edit** on a part opens its name, its fields, and its text for editing in place, on the terms of `MPV-map-proposal-review.md` MPV-FR-FLED and MPV-FR-LCDR. The edit goes with the decision.
15. **DPR-FR-KDNW** **Discuss** on a part makes it the subject of the next message, and moves the focus to the composer.
16. **DPR-FR-XRAV** **Leave out** on a part other than a milestone rejects its row, and the row of each task that waits for it or belongs to it. **Take it back** opens them again, with what they wait for. A part has no **Leave out** where nothing else would wait after it.
17. **DPR-FR-FHLS** `Escape` closes the page. The focus goes to a part when the author opened the page, and stays where it was when the page opened on its own.

18. **DPR-FR-WVMJ** The page opens for a proposal of each discussion of the project. For one that is not of the Dashboard conversation, a line says where the agent proposed it. **Discuss** then opens a field on the page, and its text and the reason of **Reject** go to the discussion of the proposal, so that the agent that proposed it answers with a changed proposal.

### The decision
19. **DPR-FR-ESGD** The foot of the page stays in view. It holds one sentence that says what the primary act does, in counts of what it adds, approves, and starts, and the acts: the primary one, **Add to the plan only** where the primary act is **Go**, and **Reject…**.
20. **DPR-FR-YBQI** For a proposal with a package, or with a new task of a feature of the plan, the primary act is **Go**. For each package in the order of the work it invokes `"go factory (scope, plan_revision, seen, order, hold, merge_rule)"` with what `"preview factory go (scope, order)"` answered. Then it accepts each other row that waits, and adds and approves their new tasks with `"go feature tasks (feature_id, task_ids, approve)"`. It covers the parts that waited when the author gave it, and no task of an earlier decision. Where the feature of a new task is in the plan and not approved, the sentence says that nothing of it starts before that approval.
21. **DPR-FR-PNJU** Where a preview names an overlap, the primary act is **Go…**, which opens the window of `BTD-batch-decision.md`.
22. **DPR-FR-TLXD** An act takes only what the author read. Before each later package and before the rows outside the packages, it reads the proposal again, and it stops where a part that waits is new or different now. **Try again** after a changed part or a changed edit does not repeat the old call: the author reads the page again and gives a new one.
23. **DPR-FR-MCWG** **Add to the plan only** accepts each row that waits, and then adds the new tasks of each feature with `"go feature tasks (feature_id, task_ids, approve)"` and no approval. Nothing starts.
24. **DPR-FR-AZKO** For each other proposal, the primary act is **Accept**, which accepts each row that waits. Where a row changes an approved item, it is **Accept and approve**, which approves the item again, and **Accept only** stands beside it.
24. **DPR-FR-PCHJ** Where each waiting row is a new task with no feature and no plan item, the sentence of the foot reads `Accept adds 1 task to the project.`, or `Accept adds N tasks to the project.`, and it names no plan.
25. **DPR-FR-RVEH** **Reject…** opens the form of `INB-decision-inbox.md` INB-FR-CUIJ, whose reason is optional (INB-FR-CEUV). **Reject** rejects each row that waits with `"reject map plan rows (discussion id, proposal id, row keys)"`. A text goes with the decision as its reason (per `../core/CTL-conversation-timeline.md` CTL-FR-YLZL), and into the conversation as a message of the author, so the agent answers it.
26. **DPR-FR-DQSY** An act is single-flight on the card and the page together. A refusal, and an act that stops, keeps the page open, and says what is done and what is not. A **Go**, an **Add to the plan only**, and an **Accept** that stopped offer **Try again**, which continues that act and no other one, also where each part is accepted and only an approval is left. After a **Reject…**, a **Leave out**, or a **Take it back** that stopped, the usual acts stay.
26. **DPR-FR-GLLQ** An act with more than one call opens with `"hold map plan follow up (proposal id)"` and ends, also where it stops, with `"release map plan follow up (discussion id, proposal id)"`. The answer of the agent then follows the complete act.
27. **DPR-FR-LWFN** A decided page is read-only. Each part shows its state now, such as `in the plan`, `an agent works on it`, or `merged`, with the way to it. While a task of the proposal is not in the plan, the foot offers **Go** and **Add to the plan only** for it, and this **Go** also approves the new feature of the proposal that holds it.
### A follow-up of a run
28. **DPR-FR-OZTN** A follow-up in the state `proposed` (per `../core/RNF-run-notes-and-follow-ups.md`) has a page in the side with one part: its title, the run that proposed it, the reason, its full text, and after which task it starts. It has **Discuss** and no **Edit**. Where the agent changes the text after a message of the author, the page shows it with marks, as DPR-FR-CMZE says, and the card offers the page in place of its acts.
29. **DPR-FR-LKQE** The foot says what **Go** does, for example `Go adds the task to the plan, approves it, and starts it after <task> merges.` The acts are **Go**, **Add to the plan only**, and **Dismiss…**, which asks for the reason as DCC-FR-FMRI of `DCC-decision-cards.md` says, with the decisions `go`, `plan`, and `dismiss`, and the revision that the page shows. A `follow_up_changed` refusal says that the text changed, and the page shows the new one.
30. **DPR-FR-SVAH** Each item of the kind follow-up in **Waits for you** opens this page and its card. A decided follow-up shows its state as DPR-FR-LWFN says.
31. **DPR-FR-HGPC** Each act logs its kind, its counts, and its outcome through `LOG-logs.md`, with no name and no text.

## User stories
- As an author, I want to read the whole plan of a feature on one page, so that I decide with no hunt for the texts.
- As an author, I want to ask about a task while I read it.
- As an author, I want one act that adds, approves, and starts the work, and another one that only keeps it in the plan.
- As an author, I want to read a follow-up, talk about it, and start it with one act, after the work that found it.
- As an author, I want to open a decided proposal again, so that I see what I approved.

## Wireframes
```
┌ New feature: Model lists stay current ────────┐│ Model lists stay current  new feature, 2 tasks ↗ ✕│
│ You see a new model without Verify.           ││ [Feature]  1 AI providers   2 Voice providers     │
│ You decided  Refresh at application start.    ││ New feature  in M0                  Edit  Discuss │
│ Touches      4 specifications.                ││ Model lists stay current                          │
│ 1  Refresh the lists of AI providers   at once││ The application reads the model lists …           │
│ 2  Refresh the voices               after 1   ││ ┌ A new model shows after a start ──────────────┐ │
├───────────────────────────────────────────────┤│ │ Given  Anthropic released a model              │ │
│ Read it and decide at the right.              ││ Task 1  starts at once   Edit  Discuss  Leave out │
└───────────────────────────────────────────────┘│ …                                                 │
┌───────────────────────────────────────────────┐│ Go adds the feature and 2 tasks, approves them,   │
│ Go  Model lists stay current  2 tasks    16:12││ and starts task 1.                                │
└───────────────────────────────────────────────┘│ [Go]  Add to the plan only  Reject…               │
```
- Layout notes: the card and its line use the forms of `DCC-decision-cards.md`. The page uses the header of `DSD-dashboard-side.md`, and its foot has the ground `--bg-panel`. A part that is left out has the ground `--bg-panel`, and its name is struck through.

## UI contract boundary
- **Owned by the UI**: the card and its line, the order of the parts, the marks against the text that the author saw, the edits that are not sent, the words of the acts and of each state, and focus.
- **Delegated to backend (abstract)**:
  - `"list map plan proposals (discussion id)"`, the decisions on one row, `"reject map plan rows (discussion id, proposal id, row keys)"`, `"hold map plan follow up (proposal id)"`, `"release map plan follow up (discussion id, proposal id)"`, and the event `"map plan proposals changed"` — owned by `../core/MPR-map-plan-proposals.md`.
  - `"decide follow up (run_id, follow_up_id, decision, revision?)"` and the event `"graduation run changed"` — owned by `../core/RNF-run-notes-and-follow-ups.md`.
  - `"preview factory go (scope, order)"`, `"go factory (scope, plan_revision, seen, order, hold, merge_rule)"`, `"go feature tasks (feature_id, task_ids, approve)"`, `"approve factory item (item_id, plan_revision)"`, `"get factory state"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.

## Non-functional requirements
- The page reads its text from the proposal alone, so it shows when GitHub does not answer.
- The page adds no rule to a decision. The core refuses here what it refuses in the Go window and in the review sheet.
- From the arrival of a proposal, one click gives the Go. From **Waits for you**, two clicks do.
