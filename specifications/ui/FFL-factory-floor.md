# Factory discussion column

**Spec code:** `FFL`
**HLD:** FA-14, FA-20

## Intent
The discussion that stands beside the content of each Factory tab: the roadmap proposal, the feature view, the task approval tab, the Go window, the run and failure tab, the merge decision, the Reconcile tab, and the request tab. The author talks there about that one thing, with an agent that knows its context. It is a thread beside the one conversation of the Dashboard (per `DSH-dashboard.md`). The same default agent answers in both, unless the author chose another one, and what is said here becomes a part of its memory. The column is the discussion column of `DDS-task-discussion.md`, so the author learns one discussion surface. This spec also holds the cards of the proposals that only the Factory has: a queue change, a focus, and a start of runs. They render in the same way in the Dashboard conversation. The agent proposes, and it takes a few small actions alone (per `../core/MNT-maintainer.md`). Out of scope: a second discussion engine, a choice of a persona in the column, and the phone surfaces.

## Functional requirements
1. **FFL-FR-JDKN** Each Factory surface of this group docks the column beside its content: `RMP-roadmap-proposal.md`, `CRA-task-approval.md`, `BTD-batch-decision.md`, `FRT-factory-run-tab.md`, `MGD-merge-decision.md`, `RCT-reconcile-tab.md`, and `RQT-request-tab.md`.
2. **FFL-FR-KCTY** The column is the discussion column of `DDS-task-discussion.md`: its message rendering, its composer, its question sets, its pending contribution, its context indicator, and its tail following, on the terms of that spec.
3. **FFL-FR-OOPM** The split of the column holds the presets and the accelerator of `DDS-task-discussion.md` DDS-FR-PNXR. The ratio is restored per surface kind.
4. **FFL-FR-GXXV** One control hides and shows the column, on the terms of `DDS-task-discussion.md` DDS-FR-XQMF. It stands at the trailing end of the surface's tab strip row or action row, and in a modal it stands in the modal header. Whether the column is hidden is restored per surface kind. In the batch modal it lasts while the modal is open.
5. **FFL-FR-WCIE** The column opens its discussion through `"open factory discussion (target)"`, with the surface's `factory` target: the surface kind and its subject.
6. **FFL-FR-KFHW** The column header names the agent that answers by its nickname. The agent is the one that `roles` of `"get factory state"` names for the slot of the target. The header names no role.
7. **FFL-FR-ECZA** The header carries a tab pair where the surface has a second view of the same discussion, such as **Discussion** and **Coverage** in the roadmap proposal. The second view belongs to the host surface's spec.
9. **FFL-FR-FKUE** The selection of the author in the host surface is the subject of the next message. It stands as a chip in the composer, on the terms of `DSH-dashboard.md` DSH-FR-ODRO. The column shows no list of what the turn reads.
9. **FFL-FR-NFED** The comment that a focus proposal names shows one card with the title `Set the goal`, the proposed text, **Accept**, and **Reject…**, which invoke `"decide focus proposal (proposal_id, decision)"`. **Reject…** asks for the reason first (per `DCC-decision-cards.md` DCC-FR-FMRI).
10. **FFL-FR-GOPF** A message that the author posts goes to the agent of the role slot through the comment and turn operations that the discussion column uses, with the selection of the host surface as the context of the turn.
11. **FFL-FR-KHTZ** An agent comment that carries a **queue proposal** renders one proposal card below its body: the `proposal` chip, a title that names the change, one line of the edges, the priority, and the areas, and **Accept**, **Reject…**, and **Discuss**.
12. **FFL-FR-AQVJ** **Accept** on a queue proposal card invokes `"preview queue change (change)"` and shows the effect on the order and the new overlaps in the card. **Confirm** then accepts the proposal through `"decide queue proposal (proposal_id, decision, plan_revision)"`, which applies all its steps.
13. **FFL-FR-ZZHR** **Reject…** asks for the reason (per `DCC-decision-cards.md` DCC-FR-FMRI), and then rejects the proposal through `"decide queue proposal (proposal_id, decision, plan_revision)"` and writes nothing to the plan. A refusal with `stale_plan` shows on the card and keeps the proposal. **Discuss** focuses the reply composer with a quote of the card's title.
14. **FFL-FR-UJEJ** A comment that carries a plan proposal row for a new feature, task, or defect (FFL-FR-PAJG) carries the line "Accept adds it as proposed. It still needs approval before a run." once, under its rows. The Dashboard conversation shows no such line, because its card says what each act does (per `DPR-dashboard-proposal-review.md`).
15. **FFL-FR-PAJG** An agent comment that carries a plan proposal of `../tools/PPT-propose-plan-changes-tool.md` renders its summary row and review on the terms of `MPV-map-proposal-review.md`, and in the Dashboard conversation its card on the terms of `DPR-dashboard-proposal-review.md`.
16. **FFL-FR-OWSW** An agent comment that reports a pause of new runs renders one state row: a dot in the `--warn` tone, the word `paused`, who paused, and **Resume new runs**, which invokes `"resume factory"`. After new runs run again, the row is one line with no action, which says who paused and that they run again.
16. **FFL-FR-MFIK** An agent comment that carries a `run_start_proposal` renders one card below its body: the `proposal` chip, the title `Start <item>` or `Start N tasks`, one line for each item with its label and its status word from `"get factory state"`, **Review start…**, and **Discuss**.
16. **FFL-FR-WXOM** **Review start…** opens the Go window (per `BTD-batch-decision.md`) with the items of the card that are `ready` now. The card itself starts no run. **Discuss** focuses the reply composer with a quote of the card's title.
16. **FFL-FR-LGYS** Where no item of the card is `ready`, one line stands in place of the card: its title, `none of them is ready now` (or `it is not ready now` for one item), and **Discuss**. The card keeps no decision: its status words follow `"factory changed"`.
17. **FFL-FR-SBBE** An agent reply that refuses an action the agent has no tool for, such as an approval or a merge, renders as an ordinary message. The column has no card that approves, merges, or starts a run. Such a decision is a control of the host surface here, and a card of `DCC-decision-cards.md` in the Dashboard conversation.
19. **FFL-FR-AUNT** The composer's placeholder reads `Ask about` and the subject of the surface, such as `Ask about T-2` in the task approval tab, or `Ask about this pull request` in the merge decision.
20. **FFL-FR-FYTI** The voice area of `VOM-voice-mode.md` works in this column as in the task's discussion column.
21. **FFL-FR-SQHX** Each surface shows the thread of its own target. A new target starts with no messages and the composer focused when the author opens it with **Discuss**. The Dashboard conversation never shows in this column.
22. **FFL-FR-NPYF** The column logs each open of a factory discussion and each decision on a queue proposal through `LOG-logs.md`, with the target kind and the outcome, and with no message text.
22. **FFL-FR-LJHT** The comment that starts an event turn (per `../core/MNT-maintainer.md` MNT-FR-RXLH) renders as one muted row with the word `Event` and its text, and not as a message of a person. The reply of the agent stands under it.
22. **FFL-FR-DWCR** An event with nothing to do (per `../core/MNT-maintainer.md` MNT-FR-OLPG) is that one row with the text of the reason, and no message stands under it.
23. **FFL-FR-PLMV** An ad-hoc item (per `../core/FOR-factory-orchestrator.md` FOR-FR-VSBY) is the subject of the surfaces `run`, `failure`, and `merge` as a planned task is. Its chip in the composer reads `AH-<n>`.

## Wireframes
```
┌ Gerald ──────────────────────────────────────┐
│ Author 13:02                                 │
│ │ Add a defect: …                            │
│ Gerald 13:02                                 │
│ It belongs to M2. …                          │
│ ┌ PRP Add D-4 to M2 ───────────────────────┐ │
│ │ defect · edge FA-7 T2 → D-4              │ │
│ │ [Accept] [Reject…] [Discuss]             │ │
│ │ Accept adds it as proposed. It still     │ │
│ │ needs approval before a run.             │ │
│ └──────────────────────────────────────────┘ │
│ ┌──────────────────────────────────────────┐ │
│ │ [T2 ×]                                   │ │
│ │ Ask about T-2                            │ │
│ └──────────────────────────────────────────┘ │
└──────────────────────────────────────────────┘
```
- Layout notes: the column takes the geometry of `DDS-task-discussion.md` in both themes. The proposal card uses the card rules of `DDS-task-discussion.md` DDS-FR-BRHN and the three-letter chip of DDS-FR-MCUP.

## UI contract boundary
- **Owned by the UI**: the column's placement on each surface, the subject chip, the proposal cards and their wording, the suggestion chips, the composer placeholder, the persisted ratio and hidden state per surface kind, and focus.
- **Delegated to backend (abstract)**:
  - `"open factory discussion (target)"` — owned by `../core/FDS-factory-discussions.md`.
  - `"get factory state"`, `"preview queue change (change)"`, `"decide queue proposal (proposal_id, decision, plan_revision)"`, `"resume factory"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"decide focus proposal (proposal_id, decision)"` — owned by `../core/FBR-factory-brief.md`.
  - `"read discussion"`, `"add comment to discussion (discussion, body, quotes, attachments)"`, and the event `"discussion changed"` — owned by `../core/CMS-comments-storage.md`.
  - `"dispatch agent turn"` and `"dispatch agent group"` — owned by `../core/AGC-agent-conversations.md`.
  - The plan proposal review is `MPV-map-proposal-review.md`'s, with its own operations.

## Non-functional requirements
- The column never shows a control that approves, starts a run, sets the autonomy level, raises a limit, or merges on behalf of the agent. Each such action stays a control of its host surface.
- The conversation stays on the machine. The column sends no message text to the team server.
