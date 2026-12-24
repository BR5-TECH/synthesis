# Decision inbox

**Spec code:** `INB`
**HLD:** FA-7

## Intent
The decision inbox is the one list on the Dashboard of everything that waits for the author in the Factory (FA-7): run questions, failed runs, the cost limit, features and change requests to approve, batch starts, follow-ups of run agents, merges, HLD hunks, queue proposals of the Factory Floor, the HLD gaps, and warnings of run agents. It puts first what blocks work. Each item opens the place where the author decides, so the inbox is a route and not a second place to decide. The author moves through it with the keyboard. Out of scope: the phone inbox, and any decision that the inbox makes without the surface of that decision.

## Functional requirements
1. **INB-FR-OGRH** The inbox shows the items of `list_factory_inbox` in the order of the answer, under the group headings **Blocks work**, **Approvals**, **Merges**, and **Reminders**. A group with no item is not shown.
2. **INB-FR-JHVC** The inbox header shows `Decision inbox`, the count of items, and the key hints `J K move` and `A open`.
3. **INB-FR-SIYJ** Each row shows the kind badge, the title, a muted line with the cited HLD feature IDs, the plan item, the agent that asked where there is one, the waiting tasks where there are some, and the age, and one action button at the trailing end.
3. **INB-FR-FBQS** The muted line of a run question whose agent waits (per `../core/DIB-decision-inbox.md` DIB-FR-VRDP) also shows `agent waits · N min left`, with the whole minutes left until `live_until`, updated each minute.
3. **INB-FR-OYWQ** The muted line of a merge row also shows the review verdict, the count of reviews, `proof attached` or `no proof`, and `PR open`, `PR closed`, or `no PR`, from the merge item of `../core/DIB-decision-inbox.md` DIB-FR-OVFP.
4. **INB-FR-LRMQ** The kind badge reads `question`, `failed`, `cost limit`, `features`, `change requests`, `batch`, `follow-up`, `merge`, `HLD hunks`, `queue`, `HLD gaps`, `no task yet`, or `note`. `question` and `failed` use the danger tone, `cost limit` and `note` the warning tone, `merge` the accent tone, and the others the neutral tone. Each badge holds its word.
5. **INB-FR-AFJU** The action button reads **Answer** for a run question, **Open** for a failed run, for the cost limit, and for an agent note, **Review** for features, change requests, follow-ups, merges, HLD hunks, queue proposals, HLD gaps, and a waiting change set, and **Decide** for a batch start.
6. **INB-FR-MMGR** A row or its button opens the surface of its kind: a run question opens the run tab (per `FRT-factory-run-tab.md`); a failed run opens its failure view; the cost limit opens its cost gate; a feature with a plan proposal opens the roadmap proposal tab (per `RMP-roadmap-proposal.md`), and one with none opens the full feature view of its first feature.
7. **INB-FR-LFYP** Change requests open the change request tab (per `CRA-change-request-approval.md`); a batch start opens the batch decision (per `BTD-batch-decision.md`); a merge opens the merge decision tab (per `MGD-merge-decision.md`); HLD hunks open the HLD file (per `HLE-hld-editor.md`); HLD gaps open the HLD file with the gap filter on; a queue proposal focuses its card in the Factory Floor (per `FFL-factory-floor.md`).
7. **INB-FR-PJWW** A waiting change set shows the title `<feature>: N change requests have no task yet`, and opens the change request tab of its feature (per `CRA-change-request-approval.md`).
7. **INB-FR-XMNU** A follow-up and an agent note open the run tab of their run (per `FRT-factory-run-tab.md`), with the follow-up or the note in view.
8. **INB-FR-NGPZ** While the inbox has focus, `J` selects the next row and `K` the previous one, across groups, and `A` or `Enter` activates the selected row. The selected row shows the hover ground and a focus ring. The keys do nothing while a text field has focus.
9. **INB-FR-XWKE** A group of more than five items shows its first five and a line `N more`, which shows the rest in place when activated.
10. **INB-FR-VBTJ** A filter set by the HLD line (per `FRG-factory-region.md`) shows only the items of one kind, with a chip that names the kind and clears the filter when activated. The component filter of the region applies to the inbox as well.
10. **INB-FR-ZXGB** A kind filter that matches no item while other items wait shows the single line `No item of this kind waits.`
11. **INB-FR-CEOB** An inbox with no item shows the single line `Nothing waits for you.` and stays visible.
12. **INB-FR-KSJG** The inbox re-invokes `list_factory_inbox` on `"factory inbox changed"` and `"factory changed"`. A selected row that is still in the new answer stays selected. Otherwise the row at the same position is selected.
13. **INB-FR-REIS** The inbox invokes no decision operation. Each decision is made on the surface that the row opens.
   - *Why:* the author must see the full context of a decision, and one rule for every kind keeps the inbox from becoming a second, thinner place to approve.

## Wireframes
```
┌ DECISION INBOX  8 ─────────────────────────────── J K move · A open ┐
│ BLOCKS WORK                                                         │
│ [question] <run question title>                          [Answer]  │
│            FA-n · T3 · implementation agent · 4 min                 │
│ [failed]   <run title>: review did not end in N passes   [Open]    │
│ APPROVALS                                                           │
│ [features] N features proposed for <milestone>           [Review]  │
│ [batch]    Start N approved change requests              [Decide]  │
│ MERGES                                                              │
│ [merge]    <task title>                                  [Review]  │
│ N more                                                              │
└─────────────────────────────────────────────────────────────────────┘
```
- Layout notes: the group headings use the `eb` eyebrow style. Rows use the `dash-row` layout with the `badge` classes for the kind badge and `btn btn--ghost btn--sm` for the action. The muted line uses `--fg-3` and the monospace face for IDs.

## UI contract boundary
- **Owned by the UI**: the groups, the rows, the badges, the key handling and the selection, the five-item cut with `N more`, the kind and component filters, and the routing of each kind.
- **Delegated to backend (abstract)**:
  - `"list factory inbox"` and the event `"factory inbox changed"` — owned by `../core/DIB-decision-inbox.md`.
  - The event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.

## Non-functional requirements
- The order of the items is the order that the core returns. The UI sorts nothing, so the desktop and the phone show one order.
- No row text is written to a log record.
