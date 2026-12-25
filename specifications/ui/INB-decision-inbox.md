# Decision inbox

**Spec code:** `INB`
**HLD:** FA-7

## Intent
The decision inbox is the one list on the Dashboard of everything that waits for a decision of the author in the Factory (FA-7): run questions, failed runs, the cost limit, work that waits for a Go, merges, HLD hunks, queue and focus proposals, and follow-ups of run agents. It puts first what blocks work. A decision that needs its context opens the place where the author decides. A small decision that the author can undo shows a recommended answer with its reason, and the author accepts all of them in one step. The author moves through the list with the keyboard. Out of scope: the phone inbox, reminders, which the brief shows, and the approval of work, a merge, or an answer to a run from the list itself.

## Functional requirements
1. **INB-FR-OGRH** The inbox shows the items of `list_factory_inbox` in the order of the answer, under the group headings **Blocks work**, **Approvals**, and **Merges**. A group with no item is not shown.
2. **INB-FR-JHVC** The inbox header shows `Decision inbox`, the count of items, and the key hints `J K move` and `A open`.
3. **INB-FR-SIYJ** Each row shows the kind badge, the title, a muted line with the cited HLD feature IDs, the plan item where the title is not its name, the agent that asked where there is one, the waiting tasks where there are some, and the age, and one action button at the trailing end.
3. **INB-FR-FBQS** The muted line of a run question whose agent waits (per `../core/DIB-decision-inbox.md` DIB-FR-VRDP) also shows `agent waits · N min left`, with the whole minutes left until `live_until`, updated each minute.
3. **INB-FR-OYWQ** The muted line of a merge row also shows why it needs the author: `green, ready to merge`, or the first reason of its merge state in words with `+N` for the others. After it stand the review verdict, `proof attached` or `no proof`, and `PR open`, `PR closed`, or `no PR`.
4. **INB-FR-LRMQ** The kind badge reads `question`, `failed`, `cost limit`, `go`, `HLD hunks`, `queue`, `focus`, `follow-up`, or `merge`. `question` and `failed` use the danger tone, `cost limit` the warning tone, `go` and `merge` the accent tone, and the others the neutral tone. Each badge holds its word.
5. **INB-FR-AFJU** The action button reads **Answer** for a run question, **Open** for a failed run and for the cost limit, **Review and go** for a go, and **Review** for each other kind. A go item of the rows outside each package reads **Review** and opens the roadmap proposal tab (per `RMP-roadmap-proposal.md`).
6. **INB-FR-MMGR** A row or its button opens the surface of its kind: a run question opens the run tab (per `FRT-factory-run-tab.md`); a failed run opens its failure view; the cost limit opens its cost gate; a go opens the Go window with the scope of the item (per `BTD-batch-decision.md`).
7. **INB-FR-LFYP** A merge opens the merge decision tab (per `MGD-merge-decision.md`); HLD hunks open the HLD file (per `HLE-hld-editor.md`); a queue or a focus proposal focuses its card in the Factory Floor (per `FFL-factory-floor.md`).
7. **INB-FR-PJWW** A go row shows the name of the feature, and a muted line with its counts that are not zero: `N change requests to approve`, `N with no task yet`, and `N can start`. A row of a package also shows `new feature`.
7. **INB-FR-XMNU** A follow-up opens the run tab of its run (per `FRT-factory-run-tab.md`), with the follow-up in view.
8. **INB-FR-NGPZ** While the inbox has focus, `J` selects the next row and `K` the previous one, across groups, and `A` or `Enter` activates the selected row. The selected row shows the hover ground and a focus ring. The keys do nothing while a text field has focus.
9. **INB-FR-XWKE** A group of more than five items shows its first five and a line `N more`, which shows the rest in place when activated.
10. **INB-FR-VBTJ** A filter set by the HLD line (per `FRG-factory-region.md`) shows only the items of one kind, with a chip that names the kind and clears the filter when activated. The component filter of the region applies to the inbox as well.
10. **INB-FR-ZXGB** A kind filter that matches no item while other items wait shows the single line `No item of this kind waits.`
11. **INB-FR-CEOB** An inbox with no item shows the single line `Nothing waits for you.` and stays visible.
12. **INB-FR-KSJG** The inbox re-invokes `list_factory_inbox` on `"factory inbox changed"` and `"factory changed"`. A selected row that is still in the new answer stays selected. Otherwise the row at the same position is selected.
13. **INB-FR-REIS** The inbox invokes one decision operation alone: `"accept inbox recommendations (items)"`, for the items that carry a recommendation. Each other decision is made on the surface that the row opens.
   - *Why:* the approval of work, a merge, and an answer to a run need their full context, and a thinner second place to decide them would invite a wrong click.
13. **INB-FR-YOZS** A row with a recommendation shows one more muted line: `Recommended: accept` or `Recommended: dismiss`, and the reason.
13. **INB-FR-FGTX** While at least two rows carry a recommendation, the header shows **Accept N recommendations…**. It opens the **recommendation list**: one row for each of them with its title, its recommended answer, its reason, and a checkbox, which is selected at first. **Open** on a row opens its surface.
13. **INB-FR-CCXN** The list holds **Cancel** and the primary action **Accept N**, which invokes `"accept inbox recommendations (items)"` once with the selected rows and the answer that each one shows. A row that is refused stays in the list with its reason in words. Where nothing is refused, the list closes.
13. **INB-FR-EHLV** The recommendation list is a floating overlay on the terms of `SNV-shell-navigation.md` SNV-FR-56. It is operable by keyboard alone: `Space` changes a checkbox, `Escape` cancels, and the focus returns to the header action, or to the list of the inbox where that action is gone.

## Wireframes
```
┌ DECISION INBOX  8 ─────────────────────────────── J K move · A open ┐
│ BLOCKS WORK                                                         │
│ [question] <run question title>                          [Answer]  │
│            FA-n · T3 · implementation agent · 4 min                 │
│ [failed]   <run title>: review did not end in N passes   [Open]    │
│ APPROVALS                             [Accept 3 recommendations…]  │
│ [go]       <feature name>                         [Review and go]  │
│            FA-n · 2 change requests to approve · 1 can start       │
│ [follow-up] <title>                                      [Review]  │
│            Recommended: accept · <reason>                          │
│ MERGES                                                              │
│ [merge]    <task title>                                  [Review]  │
│ N more                                                              │
└─────────────────────────────────────────────────────────────────────┘
```
- Layout notes: the group headings use the `eb` eyebrow style. Rows use the `dash-row` layout with the `badge` classes for the kind badge and `btn btn--ghost btn--sm` for the action. The muted line uses `--fg-3` and the monospace face for IDs.

## UI contract boundary
- **Owned by the UI**: the groups, the rows, the badges, the key handling and the selection, the five-item cut with `N more`, the kind and component filters, and the routing of each kind.
- **Delegated to backend (abstract)**:
  - `"accept inbox recommendations (items)"`, `"list factory inbox"`, and the event `"factory inbox changed"` — owned by `../core/DIB-decision-inbox.md`.
  - The event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.

## Non-functional requirements
- The order of the items is the order that the core returns. The UI sorts nothing, so the desktop and the phone show one order.
- No row text is written to a log record.
