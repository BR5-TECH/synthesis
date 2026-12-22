# Batch decision

**Spec code:** `BTD`
**HLD:** FA-5, FA-6

## Intent
The modal where the author starts approved change requests (per `docs/HLD.md` FA-5). At the level **Batch**, one decision starts a group of approved change requests; at **Step by step**, the same modal starts one. The modal shows what the author needs to decide with known facts only: the spend so far against the limit, the concurrency, the pass budget, the agents of each change request, when each one starts, and the overlaps between them. It shows no forecast of cost or time. Only the author's click starts runs: no agent can start them (per `docs/HLD.md` FA-14). Out of scope: the start dialog of a single draft outside the Factory, which stays `GSD-graduation-start-dialog.md`.

## Functional requirements
1. **BTD-FR-ZBAB** The modal opens from a `batch start` item of the decision inbox (per `INB-decision-inbox.md`), from **Start…** on a selection of the work queue (per `WQU-work-queue.md`), from **Start** on one ready item, and from the start card of a Factory discussion (per `FFL-factory-floor.md` FFL-FR-WXOM). It holds the change requests that the open names.
2. **BTD-FR-GKYS** The modal is a floating overlay of the main window, built on the `modal` class, and is mutually exclusive with every other floating overlay (per `SNV-shell-navigation.md` SNV-FR-56).
3. **BTD-FR-UKLN** The title reads `Start N approved change requests?`, or `Start <title>?` for one change request.
4. **BTD-FR-UXFX** Under the title, an **autonomy line** names the autonomy level of the decision. Where the project or the milestone is at **Step by step** and the modal holds more than one change request, the line says that the level is Batch for this decision alone and that the project stays at its level.
5. **BTD-FR-YTRB** A row of four **fact cells** shows: spend so far for the scope of the milestone, with tokens and the money where it is known; the limit of that scope, or `no limit`; the concurrency limit of the project with the slots in use; and the pass budget of the project.
6. **BTD-FR-ONVV** The spend cell reads `"load factory spend (scope)"`. Where some runs report no money, the cell says how many runs count in tokens alone.
7. **BTD-FR-PLJR** The concurrency cell reads `get_graduation_capacity` and the pass budget cell reads `load_project_config`.
8. **BTD-FR-LYVK** A **change request table** shows one row for each change request: the HLD citation and title, the implementation profile, the review profiles, when it starts, and its areas.
9. **BTD-FR-MICJ** The **Starts** cell reads `now` where the item is `ready`, `after <task> merges` where the item waits on another item, and `held` where the author holds it in this decision. Where the concurrency limit is reached, it reads `when a slot is free`.
10. **BTD-FR-DASO** The modal shows each overlap between two rows with no edge between them as one line: the two tasks and the areas that both change. The overlaps are the `overlaps` of `"preview queue change (change)"` invoked with an empty change.
11. **BTD-FR-TGXF** Each overlap line offers two choices: **Hold <later task> until <earlier task> merges**, selected by default, and **Run both, resolve in the pull requests**. The choice sets whether the later task goes in the `hold` list of the start.
12. **BTD-FR-VXTV** The foot of the modal shows the line "Spend is reported after each turn." Where runs of the scope reported tokens alone (`runs_without_money` of `SPL-spend-and-limits.md`), the spend cell names their count.
13. **BTD-FR-YIZK** The action row holds **Cancel** and the primary action `Start N now, hold M`, or `Start N now` where nothing is held. With one change request, the primary action reads `Start`.
14. **BTD-FR-VGSF** The primary action invokes `"start factory runs (item_ids, hold)"` once with every row and the held rows. It closes the modal where nothing is refused.
15. **BTD-FR-XZFB** Each refused item of the answer renders under its row, in words, and the modal stays open. Items that started close nothing else.
16. **BTD-FR-IPIW** While the Factory is paused, the primary action is disabled, and a line says that new runs are paused and names who paused them. The modal offers no **Resume**.
17. **BTD-FR-SCMZ** Where the spend of the scope reached its limit, the primary action is disabled, and a line names the limit that was reached (per `FRT-factory-run-tab.md`).
18. **BTD-FR-FXAZ** The modal header carries the discussion toggle of `DDS-draft-discussion.md` DDS-FR-XQMF. With the discussion shown, the modal widens and hosts the docked Factory discussion of the surface `batch` beside its content (per `FFL-factory-floor.md`).
19. **BTD-FR-ACUE** The modal is operable by keyboard alone. **Escape** cancels, and **Enter** on the primary action starts.
20. **BTD-FR-ICUG** The modal re-reads its facts on `"factory changed"` while it is open, and keeps the hold choices of the author.
21. **BTD-FR-TNHE** The modal logs each start with the count of started, held, and refused items, through `LOG-logs.md`.

## Wireframes
```
┌ Start 4 approved change requests? ──────────────────────────────────────── [⌘\] ┐
│ Autonomy: Batch for this decision only. The project stays at Step by step.        │
│ ┌ Spent · M2 ──┐ ┌ Limit · M2 ──┐ ┌ Concurrency ─┐ ┌ Pass budget ─┐                │
│ │ <money>      │ │ <limit>      │ │ N parallel   │ │ N each       │                │
│ │ <tokens>     │ │ new runs     │ │ project      │ │ then it asks │                │
│ └──────────────┘ └──────────────┘ └──────────────┘ └──────────────┘                │
│ Change request        Implementation   Review          Starts         Areas        │
│ FA-5 CR-2 …           <backend·model>  <backend>, …    now            <area>       │
│ FA-5 CR-3 …           <backend·model>  <backend>       after CR-2 …   <area>       │
│ ⚠ 1 overlap. CR-2 and CR-3 have no edge, but both change <area>.                   │
│   (•) Hold CR-3 until CR-2 merges   ( ) Run both, resolve in the pull requests     │
│ Spend is reported after each turn.            [Cancel] [Start 3 now, hold 1]       │
└────────────────────────────────────────────────────────────────────────────────────┘
```
- Layout notes: the modal uses `modal`, `modal__head`, `modal__body`, and `modal__actions`, with the flex column of a capped modal so the action row stays visible. Fact cells use `dash-widget` surfaces. The overlap line uses the `--warn` tone and states the overlap in words, not in colour alone. Values are in the mono type token.

## UI contract boundary
- **Owned by the UI**: the rows, the hold choices, the wording of each cell and line, button enablement, focus, and the open and close of the modal.
- **Delegated to backend (abstract)**:
  - `"get factory state"`, `"start factory runs (item_ids, hold)"`, `"preview queue change (change)"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"load factory spend (scope)"` — owned by `../core/SPL-spend-and-limits.md`.
  - `get_graduation_capacity` — owned by `../core/GRD-graduation.md`.
  - `load_project_config` — owned by `../core/PSS-project-settings-storage.md`.
  - `"get project agentic stage integrations"` — owned by `../core/AIC-agentic-integrations.md`.
  - The docked discussion's operations are those of `FFL-factory-floor.md`.

## Non-functional requirements
- The modal shows no estimate of cost, tokens, or time. Every number it shows is a count or a sum that the backend reports.
- The modal starts nothing by itself. Only the primary action invokes a start.
