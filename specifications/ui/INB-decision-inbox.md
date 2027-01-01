# Decision inbox

**Spec code:** `INB`
**HLD:** FA-7, FA-22

## Intent
The decision inbox is the one list of everything that waits for a decision of the author in the Factory (FA-7): run questions, failed runs, the cost limit, questions about requests from outside, work that waits for a Go, merges, HLD hunks, queue and focus proposals, and follow-ups of run agents. It opens in the side of the Dashboard as **Waits for you** (per `DSD-dashboard-side.md`), so the author can go through all decisions one after the other beside the conversation. It puts first what blocks work. A row opens the card of its decision in the conversation, where the facts are and where the author decides (per `DCC-decision-cards.md`). A small decision that the author can undo shows a recommended answer with its reason, and the author accepts all of them in one step. The author rejects what is not needed in the list itself, and can say why, so that the agent proposes better work later. The author moves through the list with the keyboard. Out of scope: the phone inbox, and a decision with no card.

## Functional requirements
1. **INB-FR-OGRH** The inbox shows the items of `list_factory_inbox` in the order of the answer, under the group headings **Blocks work**, **Approvals**, and **Merges**. A group with no item is not shown.
2. **INB-FR-JHVC** The side shows the list under the name `Waits for you` with the count of the items. The foot of the list shows the key hints `J K move`, `A open`, and `R reject`.
3. **INB-FR-SIYJ** Each row shows the kind badge, the title, a muted line with the names of the linked HLD parts, the plan item where the title is not its name, the agent that asked where there is one, the waiting tasks where there are some, and the age, and one action button at the trailing end.
3. **INB-FR-FBQS** The muted line of a run question whose agent waits (per `../core/DIB-decision-inbox.md` DIB-FR-VRDP) also shows `agent waits · N min left`, with the whole minutes left until `live_until`, updated each minute.
3. **INB-FR-OYWQ** The muted line of a merge row also shows why it needs the author: `green, ready to merge`, or the first reason of its merge state in words with `+N` for the others. After it stand the review verdict, `proof attached` or `no proof`, and `PR open`, `PR closed`, or `no PR`.
4. **INB-FR-LRMQ** The kind badge reads `question`, `request`, `failed`, `cost limit`, `go`, `edits`, `queue`, `goal`, `follow-up`, `conflict`, `drift`, or `merge`. `question` and `failed` use the danger tone, `cost limit` and `conflict` the warning tone, `go` and `merge` the accent tone, and the others the neutral tone. Each badge holds its word.
5. **INB-FR-AFJU** The action button reads **Answer** for a run question, **Decide** for a failed run and for the cost limit, **Review and go** for a go, **Decide now** for a conflict, and **Review** for each other kind.
5. **INB-FR-QAGA** A row whose item carries `reject` (per `../core/DIB-decision-inbox.md` DIB-FR-XORQ) shows **Reject…** before its action button. It opens the **reject form** below the row, and so does the key `R` on the selected row. One form is open at a time.
5. **INB-FR-CUIJ** The reject form holds the question `Why?`, one field for the reason, the reasons of INB-FR-DXLC, one sentence that says what the rejection does, **Reject**, and **Cancel**. The field takes the focus. `Escape` cancels, and `⌘ Enter` or `Ctrl Enter` rejects.
5. **INB-FR-CEUV** The reason is optional. **Reject** is available with an empty field, and nothing asks a second time. The text in the empty field says that the default agent learns from the reason and proposes better work.
    - *Why:* a reason that the author must give is a wrong reason, so the form makes a true one cheap.
5. **INB-FR-DXLC** Buttons below the field give common reasons: **Already done**, **Not needed**, **Not now**, and **Wrong approach**. Activating one puts its words into the field, before the text that is there, and moves the focus to the end of the field. A second activation takes the words out.
5. **INB-FR-LYFU** The sentence of a go of the plan counts the tasks that go to the archive and the ones that go on the shelf. The sentence of each other item says that the proposal, the edits, or the follow-up is rejected.
5. **INB-FR-REOX** **Reject** invokes `"reject inbox item (id, basis)"` once, with the reason. The act is single-flight. A refusal keeps the form with the text, and shows its cause. After `item_changed` the list reads again. After a rejection the form closes, and the focus goes to the list.
6. **INB-FR-MMGR** A row or its button opens the card of its item as the current card of the conversation (per `DCC-decision-cards.md` DCC-FR-UOJW). The row stays selected while its card is open.
7. **INB-FR-LFYP** An item with no card of its own opens its surface: a go item of a proposal opens the page of that proposal in the side (per `DPR-dashboard-proposal-review.md`), for a proposal of each discussion, and HLD hunks also open their file in the side at the first hunk.
7. **INB-FR-PJWW** A go row shows the name of the feature, and a muted line with its counts that are not zero: `N tasks to approve`, `N not in the plan`, and `N can start`. A row of a package also shows `new feature` or `new defect`, or `ticket #N` where it takes a ticket, and `From <name>` where a request from outside made it.
7. **INB-FR-YBGZ** A request question row shows the title of the request, `From <name>`, and `N questions`.
20. **INB-FR-HOTX** A conflict row has the title `N conflicts with <name>`, or `N conflicts` for several persons, and a muted line with the count of the answers of the agent. It opens the panel of `CFP-conflict-panel.md`.
20. **INB-FR-VRUM** A drift row has the request of its check as the title, cut to one line, and a muted line with the counts that are not zero: `N old text`, `N missing work`, `N your call`, `N small`, and `N to plan`. A missing test counts as missing work. It opens the page of `DRV-drift-review.md`.
8. **INB-FR-NGPZ** While the inbox has focus, `J` selects the next row and `K` the previous one, across groups, and `A` or `Enter` activates the selected row. The selected row shows the hover ground and a focus ring. The keys do nothing while a text field has focus.
9. **INB-FR-XWKE** A group of more than five items shows its first five and a line `N more`, which shows the rest in place when activated.
10. **INB-FR-VBTJ** The component that the author selected (per `PRL-project-line.md` PRL-FR-YHJH) filters the list. The list then names the component and the count of the items that it hides.
11. **INB-FR-CEOB** An inbox with no item shows the single line `Nothing waits for you.` and stays visible.
12. **INB-FR-KSJG** The inbox re-invokes `list_factory_inbox` on `"factory inbox changed"` and `"factory changed"`. A selected row that is still in the new answer stays selected. Otherwise the row at the same position is selected.
13. **INB-FR-REIS** The list invokes two decision operations alone: `"accept inbox recommendations (items)"` for the items that carry a recommendation, and `"reject inbox item (id, basis)"`. Each other decision is made on the card that the row opens.
   - *Why:* a row has no room for the facts of an approval, and a rejection can be taken back.
13. **INB-FR-YOZS** A row with a recommendation shows one more muted line: `Recommended: accept` or `Recommended: dismiss`, and the reason.
13. **INB-FR-FGTX** While at least two rows carry a recommendation, the header shows **Accept N recommendations…**. It opens the **recommendation list**: one row for each of them with its title, its recommended answer, its reason, and a checkbox, which is selected at first. **Open** on a row opens its surface.
13. **INB-FR-BSWG** The row of an HLD hunk names where its edit goes. Where that is not known, **Accept N** opens the dialog of `EDR-edit-redirect.md` EDR-FR-VWSD for it first. A cancel leaves that row in the list and accepts the others.
13. **INB-FR-CCXN** The list holds **Cancel** and the primary action **Accept N**, which invokes `"accept inbox recommendations (items)"` once with the selected rows and the answer that each one shows. A row that is refused stays in the list with its reason in words. Where nothing is refused, the list closes.
13. **INB-FR-EHLV** The recommendation list is a floating overlay on the terms of `SNV-shell-navigation.md` SNV-FR-56. It is operable by keyboard alone: `Space` changes a checkbox, `Escape` cancels, and the focus returns to the header action, or to the list of the inbox where that action is gone.

## Wireframes
```
┌ Waits for you  8 ──────────────────────────────────────────────── ✕ ┐
│ BLOCKS WORK                                                         │
│ [question] <run question title>                          [Answer]  │
│            FA-n · T3 · implementation agent · 4 min                 │
│ [failed]   <run title>: review did not end in N passes   [Open]    │
│ APPROVALS                             [Accept 3 recommendations…]  │
│ [go]       <feature name>               [Reject…] [Review and go]  │
│            FA-n · 2 tasks to approve · 1 can start                 │
│ [follow-up] <title>                            [Reject…] [Review]  │
│   Why?                                                             │
│   ┌ Optional. Gerald learns from it and proposes better work. ─┐   │
│   └────────────────────────────────────────────────────────────┘   │
│   (Already done) (Not needed) (Not now) (Wrong approach)           │
│   This dismisses the follow-up.                                    │
│   [Reject]  Cancel                                                 │
│ MERGES                                                              │
│ [merge]    <task title>                                  [Review]  │
│ N more                                                              │
└─────────────────────────────────────────────────────────────────────┘
```
- Layout notes: the group headings use the `eb` eyebrow style. Rows use the `dash-row` layout with the `badge` classes for the kind badge and `btn btn--ghost btn--sm` for the action. The muted line uses `--fg-3` and the monospace face for IDs.

## UI contract boundary
- **Owned by the UI**: the groups, the rows, the badges, the key handling and the selection, the five-item cut with `N more`, the component filter, and the routing of each kind.
- **Delegated to backend (abstract)**:
  - `"accept inbox recommendations (items)"`, `"reject inbox item (id, basis)"`, `"list factory inbox"`, and the event `"factory inbox changed"` — owned by `../core/DIB-decision-inbox.md`.
  - The event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.

## Non-functional requirements
- The order of the items is the order that the core returns. The UI sorts nothing, so the desktop and the phone show one order.
- No row text is written to a log record.
