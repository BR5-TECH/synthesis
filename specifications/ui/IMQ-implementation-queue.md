# Implementation queue

**Spec code:** `IMQ`
**HLD:** FA-11, FA-13

## Intent
The implementation queue answers "what is being built now, and what comes next?" across all milestones. It opens in the side of the Dashboard (per `DSD-dashboard-side.md`) only when the author asks for it: with the **Queue** button of the project line (per `PRL-project-line.md`), or through the default agent, which shows it when the author asks. No part of it stands on the page all the time, because the page belongs to the conversation. **Next** holds approved work alone, so what it shows is what the Factory builds with no further approval. The queue is a view of the plan and computes no order of its own. Changing the order, the approval, and the shelf stay in the milestone view (per `WQU-work-queue.md`).

## Functional requirements
1. **IMQ-FR-YUPT** The header of the side reads `Work queue` and states `N run · M next`, then the spend of the current milestone against its limit where `"load factory spend (scope)"` answers money or a limit.
2. **IMQ-FR-GWIV** The queue shows, in this order: **Running now**, **Next, in this order**, one row **Waits for you, not in the queue**, one row **Merged today**, and the muted line `Order comes from dependency edges, then priority. Change it in the milestone view.`
3. **IMQ-FR-ULZM** A row of the queue is one task, defect, or ad-hoc item of `"get factory state"`. It shows the mark of `PRL-project-line.md` PRL-FR-PFQB, the name of the item, under it the feature and the milestone where the plan has them, and at its trailing end what is next in words.
4. **IMQ-FR-IKVE** **Running now** holds each item whose mark is an agent that works (per PRL-FR-SAQH), in queue order. A running item states `pass N` and `builds`, `review`, or `proof` from its latest run. An item that merges by itself states `merges when green`.
5. **IMQ-FR-QKIJ** The head of **Running now** states `N of M slots` from `"get graduation capacity"`: the held slots and the limit. A run that is not of the Factory holds a slot too, so N can be higher than the count of the rows.
6. **IMQ-FR-YWSR** With no running item, the group says `Nothing runs now.`
7. **IMQ-FR-LRHZ** **Next, in this order** holds each item with the status `ready`, `waiting`, or `held`, in queue order. These are the approved items that are not started. An item that is not approved, has no text, or is on the shelf is never in **Next**.
8. **IMQ-FR-AVOC** A row of **Next** has its position, from 1. It states why it waits in the words of `WQU-work-queue.md` WQU-FR-VPYW and of the project line: `after <name>`, `waits for a free slot`, `starts soon`, `start it`, `held`, or `waits`. `start it` has the accent tone, because the author starts that item.
9. **IMQ-FR-DQBT** **Next** shows its first 10 rows, then `N more`, which shows the others in place. The same button then says `Show fewer` and hides them again. With no row, the group says `No approved work waits.`
10. **IMQ-FR-KWXD** **Waits for you, not in the queue** states the counts of what the author must do before more work starts: `N to approve`, `N to merge`, `N failed`, and `N ask you`, each only where it is more than zero. Activating it opens what waits (per `INB-decision-inbox.md`) in the side, and **Back** returns to the queue. With no such item the row is not shown.
11. **IMQ-FR-XEJP** **Merged today** states the count of the items that the brief of the local day reports as merged, from `"get factory brief (since)"` with the start of that day. It is closed at first. Activating it shows one row for each. With none the row is not shown.
12. **IMQ-FR-OCRV** Activating a row of **Running now** or of **Next** opens the place of its status in the side, on the terms of `WQU-work-queue.md` WQU-FR-KKBS.
13. **IMQ-FR-NHUB** The head of **Running now** holds **Pause new runs**, or **Resume new runs** while new runs are paused, on the terms of `PRL-project-line.md` PRL-FR-SYJN.
14. **IMQ-FR-EGYM** The queue reads again on `"factory changed"`, `"delivery source changed"`, and `"github delivery plan changed"`. What is on screen stays until the new answer arrives. A part that cannot be read says so in one line, with **Try again**.
15. **IMQ-FR-CZAF** A component that the author selected (per PRL-FR-YHJH) filters the queue as it filters the line.
16. **IMQ-FR-FDOV** Each operation of the queue logs its outcome under the `frontend` domain through `LOG-logs.md`, with no item name.

## User stories
- As an author, I want to see what agents build now, so that I know that the work moves.
- As an author, I want to see the approved work in the order that it starts, so that I know what comes next and why it waits.
- As an author, I want to ask the agent for the plan and see it beside its answer.

## Wireframes
```
┌ Work queue   3 run · 10 next · $41.20 of $120.00                    ✕ ┐
│ Running now   3 of 3 slots                            Pause new runs  │
│ ■ Refund API                                          pass 1 · builds │
│   Refunds · Beta                                                      │
│ Next, in this order                                                   │
│ 1 ┆ Card form                              after Tokenize card numbers│
│ 2 ┆ Ledger export                                waits for a free slot│
│ 4 more                                                                │
│ › Waits for you, not in the queue     3 to approve · 1 to merge       │
│ › Merged today 4                                                      │
│ Order comes from dependency edges, then priority. …                   │
└───────────────────────────────────────────────────────────────────────┘
```
- Layout notes: a row has a 1px `--border-1` line above it. The position is in monospace `--fg-3`. A group head is `--fs-ui-md` with weight 600, and its count is `--fg-2`.

## UI contract boundary
- **Owned by the UI**: the groups, the rows and their words, the fold of **Next**, the closed rows, and focus.
- **Delegated to backend (abstract)**:
  - `"get factory state"`, `"pause factory (reason)"`, `"resume factory"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"get graduation capacity"` — owned by `../core/GRD-graduation.md`.
  - `"get factory brief (since)"` — owned by `../core/FBR-factory-brief.md`.
  - `"load factory spend (scope)"` — owned by `../core/SPL-spend-and-limits.md`.
  - The event `"delivery source changed"` — owned by `../core/DSR-delivery-source.md`.
  - The event `"github delivery plan changed"` — owned by `../core/GDP-github-delivery-plan.md`.

## Non-functional requirements
- The queue order is the order that the core returns. The UI computes no order.
- The queue holds no timer and no polling loop.
