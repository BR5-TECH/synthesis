# Reconcile tab

**Spec code:** `RCT`

## Intent
The tab where the author keeps the HLD true to the delivered work (per `docs/HLD.md` FA-9 and FA-15). After a Factory merge, an agent in the `reconcile` role slot compares the merged work with the HLD and records **findings** (per `../core/RCN-reconcile.md`): a feature that is in sync, a proposed HLD hunk, work built with no HLD feature (off-HLD), and plan items whose HLD text changed after they were planned. The author decides each finding here. HLD hunks are decided with the existing hunk review of `PCR-prompt-change-review.md`, so an HLD edit reads and works as any other document proposal. Nothing here blocks work or pauses the Factory: the tab is a reminder that the author reads when they choose.

## Functional requirements
1. **RCT-FR-TOFZ** The tab opens from a reconcile item of the decision inbox (per `INB-decision-inbox.md`), from the HLD line of the Factory region (per `FRG-factory-region.md`), and from the HLD editor (per `HLE-hld-editor.md`). One Reconcile tab is open at a time.
2. **RCT-FR-NDQZ** The tab's label is `Reconcile`. Its header chip is `HLD`.
3. **RCT-FR-IUFN** The tab reads `"list reconcile findings"` when it opens and on `"reconcile findings changed"`.
4. **RCT-FR-UKBL** The **findings rail** at the leading edge lists each finding with a kind badge, the HLD feature id or the item id, and one line of summary. The badges read `in sync`, `HLD hunk`, `off-HLD`, and `stale`.
5. **RCT-FR-GQJW** The rail header says after how many merges the findings were made. A line under the rail names the agent of the `reconcile` role slot and says that it reads the HLD, the plan, the merged changes, and the run records, and that it only proposes.
6. **RCT-FR-HZEN** Selecting an `HLD hunk` finding shows its **detail**: a title, the HLD feature and the run it comes from, and one sentence from the agent on why the HLD must change.
7. **RCT-FR-YCKS** The detail of an `HLD hunk` finding renders the hunk against the HLD file: the file path, the capability and the feature, and the removed and added lines with their line numbers, in the tones of `DCR-draft-change-review.md` DCR-FR-07.
8. **RCT-FR-CLEH** The detail offers **Accept hunk**, **Reject**, and **Discuss**. They decide the hunk through the operations of `PCR-prompt-change-review.md`, on the same terms as in the HLD file's Editor tab.
9. **RCT-FR-QNMB** **Discuss** opens a hunk discussion in the docked discussion column, on the terms of `PCR-prompt-change-review.md` PCR-FR-HDMC.
10. **RCT-FR-PHBP** The detail of an `HLD hunk` finding shows an **Evidence** row: the commit, the proof of delivery, and the run question and answer that the finding cites. Each opens its own surface: the commit in the History viewer, the proof in `MGD-merge-decision.md`, and the run in `FRT-factory-run-tab.md`.
11. **RCT-FR-EOIB** The detail shows an **Effect of accept** line: which plan items cite the feature, and that an accept changes no approval and no scope.
12. **RCT-FR-NPAW** An `off-HLD` finding names the item and says that it was built with no HLD feature. It offers **Add to HLD…** and **Keep off-HLD**.
13. **RCT-FR-RWLK** **Add to HLD…** posts a request to the agent of the `reconcile` role slot in the docked discussion, which names the item and asks for a proposal of an HLD feature. It writes nothing to the HLD.
14. **RCT-FR-QDRB** **Keep off-HLD** invokes `"dismiss reconcile finding (id)"`. The item keeps its `off-HLD` mark in the plan.
15. **RCT-FR-HLIO** A `stale` finding lists the plan items whose HLD text changed after they were planned, each with **Open**, which opens the change request in `CRA-change-request-approval.md`. It offers **Dismiss**, which invokes `"dismiss reconcile finding (id)"`.
16. **RCT-FR-IMHM** An `in sync` finding shows one line that the feature matches the HLD, and offers **Dismiss**.
17. **RCT-FR-VAAP** **A**, **R**, and **D** accept, reject, and discuss the selected HLD hunk, and **J** and **K** move through the rail, while the focus is not in a text field.
18. **RCT-FR-CEXK** **Reconcile now** in the tab's action row invokes `"start reconcile"`. While a reconcile turn runs, the rail header shows a live dot and the word `reconciling`.
19. **RCT-FR-SCBB** A rail with no finding shows one line that the HLD and the delivered work agree, and **Reconcile now**.
20. **RCT-FR-WHAH** The tab hosts the docked Factory discussion of the surface `reconcile`, with the selected finding as its subject (per `FFL-factory-floor.md`).
21. **RCT-FR-KJIH** The tab logs each dismiss and each start of a reconcile through `LOG-logs.md`, with the finding ids, and with no HLD text.

## Wireframes
```
┌ Reconcile · after 2 merges ─┐ ┌ <finding title>  FA-16 · from run <task> ───────────────────┐ ┌ Discussion ─┐
│ ● in sync  FA-11 …          │ │ <one sentence from the agent>                               │ │ Sees:       │
│ ● HLD hunk FA-16 …     ◀    │ │ docs/HLD.md · Capabilities › Factory › FA-16 · State         │ │ finding ·   │
│ ● HLD hunk FA-7 …           │ │ 914   State. The orchestrator keeps its state on disk.      │ │ commit ·    │
│ ● off-HLD  <item> …         │ │ 915 − <removed line>                                         │ │ proof ·     │
│ ● stale    <items> …        │ │ 915 + <added line>                                           │ │ HLD · no    │
│                             │ │ [Accept hunk] [Reject] [Discuss]                    A R D    │ │ source code │
│ @agent reads the HLD, the   │ │ Evidence  <commit> · Proof of delivery · Run question       │ │             │
│ plan, the merged changes,   │ │ Effect of accept  No plan item changes scope.               │ │             │
│ and the run records.        │ │                                                              │ │             │
└─────────────────────────────┘ └──────────────────────────────────────────────────────────────┘ └─────────────┘
```
- Layout notes: the rail has the fixed rail width of the design system. Kind badges use the `badge` classes: `in sync` in `--ok`, `HLD hunk` in `--accent`, `off-HLD` and `stale` in `--warn`, each with its word. The hunk uses the `diff` and `diff-line` classes. The discussion column uses the split of `DDS-draft-discussion.md` DDS-FR-PNXR.

## UI contract boundary
- **Owned by the UI**: the rail, the selection, the detail layout and its wording, the keyboard accelerators, button enablement, and the request text of **Add to HLD…**.
- **Delegated to backend (abstract)**:
  - `"list reconcile findings"`, `"dismiss reconcile finding (id)"`, `"start reconcile"`, and the event `"reconcile findings changed"` — owned by `../core/RCN-reconcile.md`.
  - `"load prompt change proposal hunks"`, `"accept prompt change hunk"`, `"reject prompt change hunk"`, and `"complete prompt change decision"`, and the event `"prompt change proposals changed"` — owned by `../core/PCP-prompt-change-proposals.md`, through `PCR-prompt-change-review.md`.
  - `"open discussion (target, fragment target, body, attachments)"` — owned by `../core/CMS-comments-storage.md`, for the hunk discussion.
  - The docked discussion's operations are those of `FFL-factory-floor.md`.

## Non-functional requirements
- A finding never blocks a run, an approval, or a merge. The tab only informs and proposes.
- The tab renders agent text and HLD text as escaped text.
