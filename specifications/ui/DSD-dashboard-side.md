# Dashboard side

**Spec code:** `DSD`
**HLD:** FA-11, FA-13, DR-4, FA-22

## Intent
The right side of the Dashboard shows the thing that the author and the agent talk about: a document with its edits, a proposal, a feature, a milestone, a run, or everything that waits. It is closed at first, because the conversation is the page. The author opens it with a click, and closes it again. It opens on its own in two cases: the author asked the agent to change a document, or to plan work, and the answer is there. The side reuses the content of the tabs, so one thing looks the same in both places, and one click opens the full tab. Out of scope: an editor of its own, and a second conversation.

## Functional requirements
1. **DSD-FR-PXZR** The side is closed when the Dashboard opens for the first time. While it is open, it stands at the trailing edge, and the split between it and the conversation can be moved with the pointer and the keyboard. The split is restored per project.
2. **DSD-FR-FQJN** The side shows one thing at a time. Opening another one replaces it in the same place. **Back** in the header returns to the one before, for the things that were opened since the side opened.
3. **DSD-FR-FXZT** The header shows the name, one muted fact, **Open in a tab** where the thing has a tab, and **Close**. `Escape` in the side closes it where nothing inside takes the key, and the focus returns to where it was opened.
4. **DSD-FR-CBFB** The side shows: a **document**, a **feature** (per `RMP-roadmap-proposal.md` RMP-FR-VHAE), a **task** (per `CRA-task-approval.md`), a **run** (per `FRT-factory-run-tab.md`), a **merge** (per `MGD-merge-decision.md`), a **milestone** (per `WQU-work-queue.md`), the **implementation queue** (per `IMQ-implementation-queue.md`), **all features** (per `AFT-all-features.md`), **what waits** (per `INB-decision-inbox.md`), the **conflicts** (per `CFP-conflict-panel.md`), the **differences** of a drift check (per `DRV-drift-review.md`), or a **proposal** or a **follow-up** of a run (per `DPR-dashboard-proposal-review.md`).
5. **DSD-FR-YRMU** The content of a feature, a task, a run, or a merge is that of its tab with no discussion column, no list of the other changes or runs, and no page ruler. The thread of that surface stays on its tab.
6. **DSD-FR-NDVV** The side opens on its own only where a turn that a message of the author started records edits of a document, makes a new document, records a new plan proposal, or shows the work queue (per `../tools/FTL-factory-tools.md` FTL-FR-JMPA), and the Dashboard is on screen. It then shows the document at its first edit, the proposal, or the implementation queue. Where a turn records a document and a proposal, it shows the proposal. While a turn that the author asked for a change works, a side that the author closed stays closed.
7. **DSD-FR-POHR** A document renders as the document column of its Editor tab renders it, with the review in place (per `PCR-prompt-change-review.md`), its find, and its zoom. It has no toolbar row and no discussion column.
8. **DSD-FR-UUQS** While edits wait, the document is read-only, and one line says so with the count of the edits. Otherwise the author can type in it, and the text is saved as in its tab. One edit session serves the side and the tab.
9. **DSD-FR-JRMR** The review bar with the previous and the next edit, the destination line (per `PCR-prompt-change-review.md` PCR-FR-KDGK), **Reject all**, and **Accept the rest** stands at the foot of the document.
10. **DSD-FR-OWCO** **Discuss** on an edit puts the edit in the composer of the Dashboard conversation as the subject, and marks it as discussed. It opens no thread.
11. **DSD-FR-KJJD** An answer that changes an edit changes the same edit in place, with its number. It adds no second proposal.
12. **DSD-FR-NELW** A selection of text in the side offers **Ask** with the name of the agent. It puts the text in the composer as a quote with the name of its section, or of the thing that shows. The menu of a row of a milestone offers **Ask** with the name of the row.
13. **DSD-FR-RKKA** **Open in a tab** for a document opens its Editor tab at the same place, with the Dashboard conversation in its column (per `DDS-task-discussion.md` DDS-FR-BYRP). The text that is not sent comes along, because both show one conversation.
14. **DSD-FR-UVLB** Where the comment holds edits of several documents, the header shows `1 of 2`, with the next and the previous document. The next one opens after the last edit of the shown one is decided.
15. **DSD-FR-BRPV** A thing that no longer exists closes the side with one line in the conversation that says so.
16. **DSD-FR-ZBAK** The side keeps what it shows while the author works on another tab and after a restart, per project. A document with no more edits stays open until the author closes it.
17. **DSD-FR-VBZO** Each open and each close logs the kind of the thing through `LOG-logs.md`, with no name.

## User stories
- As an author, I want to see the edits in the document while I talk about them, so that I judge them in their text.
- As an author, I want the side to be closed while I only talk.
- As an author, I want to go from the side to the full tab and lose nothing.

## Wireframes
```
│ payments-hld.md   4 edits                        1 of 2 ‹ ›  ↗  ✕ │
│ 4 edits wait. The text is read-only until you decide them.       │
│                                                                   │
│  ## Refunds                                                       │
│  − A shop can refund a payment.                                   │
│  + A shop can refund a payment in parts, up to 60 days.           │
│    [1/4  Accept  Reject  Discuss]                                 │
│ ───────────────────────────────────────────────────────────────── │
│ Goes to the branch of Refund in parts · Change…                   │
│ edit 1 of 4   ‹ Previous   Next ›        Reject all  Accept the rest│
```
- Layout notes: the header is 40px high, with a 1px `--border-1` line under it. The split starts at 40% of the width for the side. The document uses the type and the measure of its tab.

## UI contract boundary
- **Owned by the UI**: what the side shows with its kept state and its way back, the split, the header, the subject that a selection makes, and focus.
- **Delegated to backend (abstract)**: the operations of each content belong to the spec that DSD-FR-CBFB names for it.

## Non-functional requirements
- The side has no copy of the content of a tab. A change of a tab is a change of the side.
