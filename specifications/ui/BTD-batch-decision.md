# Go window

**Spec code:** `BTD`
**HLD:** FA-5, FA-6

## Intent
The **Go window**: the one page where the author decides that work starts (per `docs/HLD.md` FA-5). It opens for a package that an agent proposed, a feature, a milestone, a release, or a selection of items. The author sees what the Go covers, reads each change request in place, and gives one **Go**. The Go approves exactly what the window shows, creates the tasks, and lets the work run to the next gate. The author can also start only the items that are ready. The window shows known facts only: what starts now, what waits and for what, the merge rule, the spend against the limit, the concurrency, the pass budget, the agents, and the overlaps. It shows no forecast of cost or time. Only the click of the author starts work: no agent can. Out of scope: the start dialog of a single draft outside the Factory, which stays `GSD-graduation-start-dialog.md`.

## Functional requirements
1. **BTD-FR-ZBAB** The window opens from **Choose…** on the card of a go (per `DCC-decision-cards.md`), from **Go…** and **Start** in the work queue (per `WQU-work-queue.md`), on a start card (per `FFL-factory-floor.md`), in the change request tab (per `CRA-change-request-approval.md`), in the feature view (per `RMP-roadmap-proposal.md`), and on a package of a plan proposal (per `MPV-map-proposal-review.md`). It shows over the active tab.
2. **BTD-FR-GKYS** The modal is a floating overlay of the main window, built on the `modal` class, and is mutually exclusive with every other floating overlay (per `SNV-shell-navigation.md` SNV-FR-56).
3. **BTD-FR-UKLN** The title reads `Go: <name>` for a scope, with `new feature` or `new defect` after it for a package. It reads `Start N approved change requests?` or `Start <title>?` where the window opened with ready items alone.
4. **BTD-FR-UXFX** Under the title, one line states in words what the Go does, from `"preview factory go (scope, order)"`: `Approves 1 feature and 2 change requests, creates 2 tasks, starts 1 now.` A part with a zero count is left out. A second line states: `Work that is ready later in this scope starts on its own. New items still need your approval.`
5. **BTD-FR-YTRB** A row of four **fact cells** shows: spend so far for the scope of the milestone, with tokens and the money where it is known; the limit of that scope, or `no limit`; the concurrency limit of the project with the slots in use; and the pass budget of the project.
6. **BTD-FR-ONVV** The spend cell reads `"load factory spend (scope)"`. Where some runs report no money, the cell says how many runs count in tokens alone.
7. **BTD-FR-PLJR** The concurrency cell reads `get_graduation_capacity` and the pass budget cell reads `load_project_config`.
8. **BTD-FR-LYVK** A **change request table** shows one row for each change request: the HLD citation and title, the implementation profile, the review profiles, when it starts, and its areas.
9. **BTD-FR-MICJ** The **Starts** cell reads `now` where the item is `ready`, `after <task> merges` where the item waits on another item, `after <issue title> closes` for an external blocker, and `held` where the author holds it in this decision. Where the concurrency limit is reached, it reads `when a slot is free`. Where a level of its own is nearer than the one of the Go, it reads `when you start it`.
9. **BTD-FR-KNVT** Each row opens and closes the text of its change request in place, read-only, as `CRA-change-request-approval.md` renders it. The row of a feature that the Go approves opens its stories. **Edit** on a row opens the change request where it is written and closes the window.
9. **BTD-FR-NBJL** A package of a defect shows one row with the name of the defect, which opens the text of its change request.
9. **BTD-FR-SKQS** Each row that the Go approves has a checkbox, which is selected at first. A row that the author clears is not approved, creates no task, and does not start. To clear a change request with no task also clears each one that waits for it, and to select one selects what it waits for. A row that is approved already has a mark in place of the checkbox, because it starts with the scope.
9. **BTD-FR-GKVX** A row of a change request with no task yet offers **Waits for** with the choices of the create dialog of `CRA-change-request-approval.md`. A change reads the preview again.
9. **BTD-FR-HPYA** Items of the scope that the Go leaves out show as one muted line for each reason, for example `2 on the shelf`, and `3 features have no change request yet`. The line opens the names.
9. **BTD-FR-PFYA** For a feature or a package of a feature, a **Merge** row offers **Project rule** with its name, **Ask me**, and **Merge when green**. The choice goes with the Go. Other scopes show the rule of the project as text.
10. **BTD-FR-DASO** The modal shows each overlap between two rows with no edge between them as one line: the two tasks and the areas that both change. The overlaps are the `overlaps` of `"preview queue change (change)"` invoked with an empty change.
11. **BTD-FR-TGXF** Each overlap line offers two choices: **Hold <later task> until <earlier task> merges**, selected by default, and **Run both, resolve in the pull requests**. The choice sets whether the later task goes in the `hold` list of the start.
12. **BTD-FR-VXTV** The foot of the modal shows the line "Spend is reported after each turn." Where runs of the scope reported tokens alone (`runs_without_money` of `SPL-spend-and-limits.md`), the spend cell names their count.
13. **BTD-FR-YIZK** The action row holds **Cancel**, **Start ready only** where at least one item is `ready`, and the primary action **Go**. Where the window opened with ready items alone, the primary action reads `Start N now, hold M`, `Start N now`, or `Start`, and there is no **Go**.
14. **BTD-FR-VGSF** **Go** invokes `"go factory (scope, plan_revision, seen, order, hold, merge_rule)"` once, with what the shown preview answered less the cleared rows. A start invokes `"start factory runs (item_ids, hold)"` once with every row and the held rows. The window closes where the answer is complete and nothing is refused. An item of `queued` is accepted and not refused.
15. **BTD-FR-XZFB** Each refused item of the answer renders under its row, in words, and the modal stays open. Items that started close nothing else.
15. **BTD-FR-FWGD** A `scope_changed` or `stale_plan` refusal reads the preview again, marks each row that changed with `changed`, and says that nothing was approved. The author gives the Go again. Where a Go stops in the middle with one of these codes, the window does the same, and says that what is done stays done.
15. **BTD-FR-LIFP** An answer of a Go that is not complete keeps the window open. It marks each finished row with `done`, states the error in words, and offers **Continue**, which invokes the same Go again.
16. **BTD-FR-IPIW** While the Factory is paused, a start is disabled, and a line says that new runs are paused and names who paused them. **Go** stays available, and the line adds `Nothing starts until you resume.` The window offers no **Resume**.
17. **BTD-FR-SCMZ** Where the spend of the scope reached its limit, a start is disabled, and a line names the limit that was reached (per `FRT-factory-run-tab.md`). **Go** stays available, and nothing starts until the limit is raised.
18. **BTD-FR-FXAZ** The modal header carries the discussion toggle of `DDS-draft-discussion.md` DDS-FR-XQMF. With the discussion shown, the modal widens and hosts the docked Factory discussion of the surface `batch` beside its content (per `FFL-factory-floor.md`).
19. **BTD-FR-ACUE** The modal is operable by keyboard alone. **Escape** cancels, and **Enter** on the primary action starts.
20. **BTD-FR-ICUG** The window re-reads its facts on `"factory changed"` while it is open. It keeps the cleared rows, the hold choices, the order, and the merge choice of the author.
21. **BTD-FR-TNHE** The window logs each Go and each start with the counts of approved, created, started, held, and refused items, through `LOG-logs.md`.

## Wireframes
```
┌ Go: <feature name> · new feature ───────────────────────────────────────── [⌘\] ┐
│ Approves 1 feature and 2 change requests, creates 2 tasks, starts 1 now.          │
│ Work that is ready later in this scope starts on its own. New items still need …  │
│ ▸ <feature name>  FA-n · <milestone>                                  stories     │
│ [x] ▸ <change request one>   <backend·model>  review <backend>   now      <area>  │
│ [x] ▸ <change request two>   <backend·model>  review <backend>   after one <area> │
│ ⚠ 1 overlap. …   (•) Hold two until one merges   ( ) Run both                     │
│ Merge   (•) Project rule: Ask me   ( ) Ask me   ( ) Merge when green              │
│ Spent <money> of <limit> · N of M slots in use · N passes each                    │
│                                            [Cancel] [Start ready only] [Go]       │
└───────────────────────────────────────────────────────────────────────────────────┘
```
- Layout notes: the modal uses `modal`, `modal__head`, `modal__body`, and `modal__actions`, with the flex column of a capped modal so the action row stays visible. Fact cells use `dash-widget` surfaces. The overlap line uses the `--warn` tone and states the overlap in words, not in colour alone. Values are in the mono type token.

## UI contract boundary
- **Owned by the UI**: the rows, the hold choices, the wording of each cell and line, button enablement, focus, and the open and close of the modal.
- **Delegated to backend (abstract)**:
  - `"get factory state"`, `"preview factory go (scope, order)"`, `"go factory (scope, plan_revision, seen, order, hold, merge_rule)"`, `"start factory runs (item_ids, hold)"`, `"preview queue change (change)"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"load factory spend (scope)"` — owned by `../core/SPL-spend-and-limits.md`.
  - `get_graduation_capacity` — owned by `../core/GRD-graduation.md`.
  - `load_project_config` — owned by `../core/PSS-project-settings-storage.md`.
  - `"get project agentic stage integrations"` — owned by `../core/AIC-agentic-integrations.md`.
  - The docked discussion's operations are those of `FFL-factory-floor.md`.

## Non-functional requirements
- The modal shows no estimate of cost, tokens, or time. Every number it shows is a count or a sum that the backend reports.
- The modal starts nothing by itself. Only **Go**, **Start ready only**, and **Start** do.
