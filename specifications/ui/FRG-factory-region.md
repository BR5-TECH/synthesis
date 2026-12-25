# Factory region

**Spec code:** `FRG`
**HLD:** FA-5, FA-10, FA-11

## Intent
The Factory region is the first content of the Dashboard (per `DSH-dashboard.md`). It shows the author the state of the Factory on one surface: how approved work starts, what the Factory spent against the limit, the line from the HLD to merged work, what waits for the author, the milestones and their releases, and the work queue. The Factory Floor discussion docks beside it, so the author can drive the Factory in text or by voice while the region shows the result. The region decides nothing on its own: each decision is a click of the author, sent to the core as one Factory operation. Out of scope: the phone surfaces, a forecast of cost or time, and a Factory tab of its own.

## Functional requirements
1. **FRG-FR-PMVX** The Dashboard shows the Factory region above all other content while the project has at least one HLD file (per `load_hld_index`) or a delivery source that is not `none` (per `../core/DSR-delivery-source.md` DSR-FR-AECK). Otherwise the region is absent and the Dashboard shows its widgets alone.
2. **FRG-FR-FEJR** The region holds, from top to bottom: the header (FRG-FR-POKI), the HLD line (FRG-FR-LYUU), the decision inbox (per `INB-decision-inbox.md`), the Delivery widget (per `DSH-dashboard.md` DSH-FR-AHRJ), and the work queue (per `WQU-work-queue.md`). The widget grid of `DSH-dashboard.md` DSH-FR-03 follows below the region.
3. **FRG-FR-NAOG** The Factory Floor discussion (per `FFL-factory-floor.md`) docks at the trailing side of the Dashboard as a discussion column. The split presets, the accelerator `⌘\` (`Ctrl+\` off macOS), and the splitter of `DDS-draft-discussion.md` DDS-FR-PNXR apply, and the ratio is restored per project.
4. **FRG-FR-ICHO** One toggle hides and shows the Factory Floor column, as `DDS-draft-discussion.md` DDS-FR-XQMF defines. It stands at the trailing end of the region header. While the column is hidden, the region takes the full width. The hidden state is restored per project, and a project whose column was never hidden shows it.
5. **FRG-FR-POKI** The header shows the eyebrow `Factory`, a source line, the autonomy control (FRG-FR-UJCR), the spend line (FRG-FR-DZQO), and the pause control (FRG-FR-SYJN). The source line reads `from <file name> · N features` for one HLD file, and `N HLD files · M features` for several.
6. **FRG-FR-UJCR** The autonomy control is a segmented control with three options in this order: **Step by step**, **Batch**, and **Run to next gate**. It shows the autonomy level of the project from `get_factory_state`. Selecting an option invokes `set_factory_autonomy` with the project scope and that level. The control asks for no confirmation.
7. **FRG-FR-QOFK** A refused `set_factory_autonomy` keeps the option that was shown before the click, and shows the refusal as an error toast. The control shows the level that the core returns, never the level the author clicked.
8. **FRG-FR-DZQO** The spend line shows the spend of the selected milestone (per `DSH-dashboard.md` DSH-FR-DFDW), or of the project where no milestone is selected, read through `load_factory_spend`. It shows money where the answer has money, else tokens, then `of <limit>` where a limit is set, then the scope name.
9. **FRG-FR-QKQU** The tooltip of the spend line shows the tokens, the money where known, the number of runs, and the number of runs whose vendor reports no money. The region shows no forecast and no estimate anywhere.
10. **FRG-FR-WTPW** Where the answer of `load_factory_spend` is `reached`, the spend line takes the danger tone and the word `limit reached`.
10. **FRG-FR-OIFA** The spend line offers **Set limit…**. It opens one small dialog for the selected milestone, or for the project where none is selected, with a scope choice of that milestone or its release, a money field, and a token field.
10. **FRG-FR-DEIV** The dialog shows the stored limit of the chosen scope. **Save** invokes `"set factory limit (scope, limit)"` with the money, the tokens, or both. **Clear limit** invokes it with no limit. An empty field sets no limit in that unit.
10. **FRG-FR-ASPK** A refused write keeps the dialog open and shows the error in it. A saved write closes the dialog and the spend line reads again through `load_factory_spend`. Setting a limit adds no gate and changes no approval.
11. **FRG-FR-SYJN** While new runs are not paused, the pause control reads **Pause new runs** and invokes `pause_factory` with the reason `author`. While they are paused, the header shows `New runs paused` with who paused them (`you`, `the Factory Floor`, or `the cost limit`), and the control reads **Resume** and invokes `resume_factory`.
12. **FRG-FR-LYUU** The HLD line shows six steps in one row, joined by connectors: **HLD features**, **Approved**, **Change requests**, **In runs**, **To merge**, and **Merged**. Each step shows its count and one muted waiting line, from `get_factory_state`, `load_hld_index`, and `load_hld_gaps`.
13. **FRG-FR-LJNN** The waiting lines are: `N not planned` for HLD features, which counts the unplanned features of `load_hld_gaps`, `N to approve` for Approved and for Change requests, `N asks · N failed` for In runs, `N with proof` for To merge, and `N to reconcile` for Merged. A waiting line with a zero count is not shown.
13. **FRG-FR-WKSE** `N to approve` leaves out each item that is delivered outside the Factory (per `../core/FOR-factory-orchestrator.md` FOR-FR-DQWM).
13. **FRG-FR-SHHG** `N with proof` counts the `awaiting_merge` items whose latest run has the proof state `attached` (per `../core/FOR-factory-orchestrator.md` FOR-FR-YIZH). `N to reconcile` counts the findings of `list_reconcile_findings` whose kind is not `in_sync`.
14. **FRG-FR-NNAN** Where `load_hld_gaps` returns an unplanned feature or a feature changed since planned, the HLD features step takes the warning tone. Its waiting line names both counts, for example `3 not planned · 2 changed`. The step blocks nothing.
14. **FRG-FR-KQVD** Where `load_hld_gaps` returns specifications with no HLD line (`off_hld_specifications`), the HLD features step shows one more muted line, `N specs not in the HLD`. It gives the step no warning tone. While a component is selected, the line is not shown.
14. **FRG-FR-MFEZ** Under the HLD line, the region shows the line of the old coverage checks (per `TCC-task-coverage-card.md` TCC-FR-PNFF).
15. **FRG-FR-SMQR** Activating a step opens its place: HLD features opens the first HLD file in the Editor tab with the gap filter of `HLE-hld-editor.md` on; Approved and Change requests filter the decision inbox to the kind `go`; In runs opens the Runs bottom panel; To merge filters the inbox to merges; Merged opens the Reconcile tab (per `RCT-reconcile-tab.md`).
16. **FRG-FR-TVLZ** Where the project settings name components (`factory.components`), the header shows a component filter before the autonomy control: **Program**, then one option for each component, in settings order. **Program** is selected first.
17. **FRG-FR-YHJH** A selected component filters the HLD line, the decision inbox, and the work queue to the items whose cited HLD features are in an HLD file of that component (per `load_hld_index`). An item that cites no HLD feature shows under **Program** alone. The filter writes nothing and is restored per project.
18. **FRG-FR-OPQM** An open Dashboard re-invokes the loaders of the region on `"factory changed"`, `"hld index changed"`, `"factory inbox changed"`, and `"delivery source changed"`. The rules of `DSH-dashboard.md` DSH-FR-17, DSH-FR-18, and DSH-FR-19 apply to each part of the region as to one widget.
19. **FRG-FR-ZPKP** Each operation that the region invokes logs its outcome, and each refusal, through `"append log records (records)"` under the `frontend` domain. No record holds an item name, a feature title, or a description.

## User stories
- As an author, I want to see on one surface how far the work went from the HLD to merged code, so that I know where my next decision is.
- As an author, I want to change how approved work starts with one click, so that I can give the Factory more room when I trust the plan.
- As an author, I want to pause all new runs at once, so that I can stop the spend while I think.
- As an architect of a program with several components, I want to filter the Factory to one component, so that I read only its work.

## Wireframes
```
┌ Dashboard ─────────────────────────────────────────────────────────────┬ Factory Floor ───────┐
│ FACTORY  from HLD.md · N features   [Program|desktop|server]           │ @agent proposes only │
│          [Step by step|Batch|Run to next gate]  $x of $y · M2  [Pause new runs]  [⊟] │ Brief … │
│ ┌HLD features┐─┌Approved┐─┌Change reqs┐─┌In runs┐─┌To merge┐─┌Merged┐ │ …thread…             │
│ │ N          │ │ N      │ │ N         │ │ N     │ │ N      │ │ N    │ │                      │
│ │ N no plan  │ │ N to ap│ │ N to appr │ │ N asks│ │ N proof│ │ N rec│ │                      │
│ └────────────┘ └────────┘ └───────────┘ └───────┘ └────────┘ └──────┘ │                      │
│ ┌ DECISION INBOX (INB) ─────────────────────────────────────────────┐ │                      │
│ └───────────────────────────────────────────────────────────────────┘ │                      │
│ ┌ DELIVERY ─ releases above milestones (DSH) ───────────────────────┐ │                      │
│ └───────────────────────────────────────────────────────────────────┘ │                      │
│ ┌ WORK QUEUE · <milestone> (WQU) ───────────────────────────────────┐ │ [composer]           │
│ └───────────────────────────────────────────────────────────────────┘ │                      │
├─ widget grid (DSH) ───────────────────────────────────────────────────┤                      │
└───────────────────────────────────────────────────────────────────────┴──────────────────────┘
```
- Layout notes: the region and the widget grid scroll together in the document column; the Floor column scrolls on its own. The header uses the `eb` eyebrow style, the segmented control uses the `tab` style, and the pause control is a `btn btn--default btn--sm`. The six steps are cards on `--bg-canvas` with a `--border-1` border, joined by a 1px `--border-2` connector. A step in the warning tone uses `--warn` for its waiting line, never colour alone: the line also carries its words. The hidden Floor column leaves no gap.

## UI contract boundary
- **Owned by the UI**: the region layout and order, the docked column with its split, toggle, and restored state, the segmented controls, the component filter and its restored selection, the HLD line counts derived from the answers, the routing of each step, the loading, stale, and error states of each part, and the refresh on events.
- **Delegated to backend (abstract)**:
  - `"get factory state"` — autonomy, pause state, and item counts, owned by `../core/FOR-factory-orchestrator.md`.
  - `"set factory autonomy (scope, level)"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"pause factory (reason)"` and `"resume factory"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"load factory spend (scope)"` and `"set factory limit (scope, limit)"` — owned by `../core/SPL-spend-and-limits.md`.
  - `"load hld index"` and `"load hld gaps"` — owned by `../core/HLI-hld-index.md`.
  - `"get factory settings"` — the components of the filter, owned by `../core/FOR-factory-orchestrator.md`.
  - `"list reconcile findings"` — owned by `../core/RCN-reconcile.md`.
  - The events `"factory changed"` (owned by `../core/FOR-factory-orchestrator.md`), `"hld index changed"` (owned by `../core/HLI-hld-index.md`), and `"factory inbox changed"` (owned by `../core/DIB-decision-inbox.md`).

## Non-functional requirements
- The region holds no timer and no polling loop. It shows what its loaders last returned for the open project.
- The region uses the tokens and classes of the design system only. A step that the system does not carry is added to the system first.
- A slow or failed part never blocks another part of the region, the widget grid, or the Floor column.
