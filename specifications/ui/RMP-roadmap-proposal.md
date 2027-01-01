# Roadmap proposal

**Spec code:** `RMP`
**HLD:** FA-2, FA-3

## Intent
The roadmap proposal is the Decompose stage of the Factory (FA-2, FA-3). A planning agent reads the HLD, the specifications, and the plan, and proposes releases, milestones, and features. Each feature links the HLD parts that it delivers. The author reads the proposal as a roadmap, in a tab of its own, and decides each feature: accept, reject, discuss, or move it to another milestone. A large feature with stories and scenarios opens in a full feature view, where the author reads the whole feature before the decision. The proposal is a plan proposal of `../core/MPR-map-plan-proposals.md`, so the rows, their edits, and their decisions are the ones the Map tab uses. Out of scope: task planning, which the task approval tab does (per `CRA-task-approval.md`), and a write to the plan that the author did not accept.

## Functional requirements
1. **RMP-FR-KSLV** The **roadmap proposal tab** shows the plan proposals of the roadmap discussion of the project. Its tab label reads `Roadmap proposal`, then `· <milestone>` where every pending feature row names one milestone. It is identified by the discussion id, and a request to open it while it shows focuses it.
2. **RMP-FR-HRGM** The tab opens from the inbox (per `INB-decision-inbox.md`), from **Decompose** in the HLD editor (per `HLE-hld-editor.md`), and from the summary row of a plan proposal in the roadmap discussion. The tab reads the discussion through `open_factory_discussion` with the surface `roadmap`.
3. **RMP-FR-ZKNO** The tab header shows `Roadmap proposal`, the agent that proposed it, the line `read HLD, specs, plan · no source code`, the count `N gaps in the HLD` of `unplanned` of `load_hld_gaps` (per `../core/HLI-hld-index.md` HLI-FR-KMWT), and the decision count `N of M decided`. Where `unplanned` is empty and `checked_at` is null, the header shows `No HLD check yet` in place of the gap count. Where the project has no HLD file, it shows no gap count.
4. **RMP-FR-JABO** The body groups the rows of the open proposals by release, then by milestone, in plan order. A release shows as a label above its milestones (per `../core/DSR-delivery-source.md`). Milestones of the plan that the proposal does not touch show collapsed, with their state and feature count, as context.
5. **RMP-FR-BTBA** Each feature row shows as a **feature card**: its decision state, its ID and name, the link entries in monospace, a summary of at most three lines, and a muted line with the value, the counts of stories and scenarios, the item it waits for, and an open HLD decision where the row names one.
5. **RMP-FR-KILY** A feature body follows one form: a `### S<n> <title>` heading for each story, a line that starts with `Scenario:` for each scenario, the lines `Value:`, `After:`, and `Open HLD decision:`, and the optional sections `Requirements`, `Qualities`, `Out of scope`, and `Open questions`. A body that does not follow the form shows as text, with no story or scenario count.
6. **RMP-FR-YETW** The decision state of a card reads `to decide`, `accepted`, `rejected`, or `failed`, from the row status of `MPV-map-proposal-review.md` MPV-FR-JXFA. `to decide` uses the warning tone, `accepted` the ok tone, and `rejected` and `failed` the danger tone.
7. **RMP-FR-CAEW** A card `to decide` shows **Accept feature**, **Reject**, **Discuss**, **Move to…**, and **Open full feature**. A selected card also takes the keys `Space` open, `A` accept, `R` reject, and `D` discuss.
8. **RMP-FR-AZRJ** **Accept feature** invokes `accept_map_plan_row` with the edits of the card, then reads the plan revision through `get_factory_state`, and then invokes `approve_factory_item` for the new plan item with that revision. Accepting a feature is the feature approval of FA-3: the author makes one decision.
9. **RMP-FR-VIBD** Where `accept_map_plan_row` succeeds and `approve_factory_item` refuses, the card shows `accepted` with the line `Added to the plan, not approved.` and the action **Approve**, which invokes `approve_factory_item` again.
10. **RMP-FR-VTJF** An `accepted` card shows **Revoke approval**, which invokes `revoke_factory_approval`. The feature stays in the plan. A `rejected` card shows **Reopen**, which invokes `reopen_map_plan_row`.
10. **RMP-FR-MLJB** Where an approval or a revoke is made and its answer has `status_error` (per `../core/FOR-factory-orchestrator.md` FOR-FR-AXWL), an Error toast states that GitHub did not take the status, with the reason and **Retry**, which invokes the same operation again.
11. **RMP-FR-HUZJ** **Reject** invokes `reject_map_plan_row`. **Discuss** focuses the discussion composer with a reference to the card. **Move to…** offers the milestones of the plan catalog, and sets the milestone field of the card as a row edit (per `MPV-map-proposal-review.md`), which **Accept feature** then sends.
12. **RMP-FR-JZOA** Under the cards the tab shows the muted line `A feature that you do not accept gets no tasks and no runs.`
13. **RMP-FR-WVPE** The discussion column has two views: **Discussion** and **Coverage**. **Coverage** lists the gaps of `unplanned` of `load_hld_gaps`, also the parts that the last check reported with no ticket, each with the cards of the open proposal that link it, and marks the gaps that no card links. With no gap, it says `The HLD has no gap.`, and where `checked_at` is null, it says `No check ran yet. Text with no requirement ID needs a check to show its gaps.` in place of it. Where the project has no HLD file, it says `The project has no HLD file.`
14. **RMP-FR-OHTM** The discussion column of the tab is the Factory discussion of the surface `roadmap`, with the agent that `roles` of `"get factory state"` names for the `planning` slot, and follows `FFL-factory-floor.md` for its toggle, presets, and proposal cards. The selected card is the subject of the next message.
15. **RMP-FR-DXVQ** **Open full feature** opens the **full feature view** over the content of the tab, centred, as `MPV-map-proposal-review.md` MPV-FR-ZQRE places its sheet. `Escape` closes it, and the focus returns to the card.
16. **RMP-FR-EHXP** The view header shows the decision state, the ID, the name, the line `@<agent> · <milestone> · after <item> · cites <IDs>`, and the position `N of M` among the feature cards of the tab.
17. **RMP-FR-UUAH** A leading outline lists **Summary and value**, **Stories** with one entry for each story and its scenario count, and **More**: **Requirements**, **Qualities**, **Out of scope**, and **Open questions** with its count. Activating an entry scrolls the text to it. The outline footer shows the scenario count, the line count, and where the stories live.
18. **RMP-FR-ZBFI** The text shows the body of the row as typeset Markdown. Gherkin scenarios show in Gherkin fences with the keyword styling of `EDT-editor.md` EDT-FR-GKWT. Selecting a scenario marks it `Selected · in the discussion` and makes it the subject of the next message.
19. **RMP-FR-NAZM** An update of the row by the agent shows in the text as the body diff of `MPV-map-proposal-review.md` MPV-FR-ZFDO, until the author accepts or rejects the feature.
20. **RMP-FR-IHMA** A decision bar at the bottom of the view shows `J K next, previous`, **Edit stories**, **Discuss**, **Reject**, and **Accept feature**, with the line `Accept adds the feature and its stories to the plan. No task starts until you approve it.` `J` and `K` show the next and the previous card.
21. **RMP-FR-EEOU** **Edit stories** makes the body of the row editable in place, and keeps the edit as a row edit that **Accept feature** sends (per `../core/MPR-map-plan-proposals.md`).
22. **RMP-FR-DNBG** The view header holds **Open as tab**, which opens the same view as a **feature tab** identified by the discussion id and the row key, and closes the overlay.
22. **RMP-FR-VHAE** A feature that is already in the plan opens in the same full feature view, from the HLD editor, the work queue, or the inbox. Its text comes from `"load feature stories (item_id)"`, and the outline footer names the file path or `issue body` as the place of the stories.
22. **RMP-FR-WOTA** The full feature view of a feature in the plan shows no **Edit stories** and no **Accept feature**. Its decision bar shows **Approve** or **Revoke approval** by its approval state, and **Open stories**, which opens the stories file in the editor or the issue in the browser. Stories in a Flow description show no **Open stories**.
22. **RMP-FR-ISEC** **Open stories** of an issue opens the issue URL that the delivery source and the issue number give. The subject of a card that is not accepted is its first linked HLD part.
22. **RMP-FR-AEOG** The label of a feature tab is the name of the feature. A feature tab of a proposal row takes the name of its row.
22. **RMP-FR-OZFI** In a feature tab, a separator stands between the outline and the text. A drag and the arrow keys move it, on the terms of `DDS-task-discussion.md` DDS-FR-PNXR. The width of the outline is restored in each feature tab.
22. **RMP-FR-DTUN** In a feature tab, the text and the discussion column use the split of `DDS-task-discussion.md` DDS-FR-PNXR, and the toggle of `FFL-factory-floor.md` FFL-FR-GXXV stands at the trailing end of the tab's action row. The split and the hidden state are those of the surface kind `feature`.
22. **RMP-FR-YUBK** A feature tab shows the review sheet of a plan proposal of its discussion over the content of the tab, on the terms of `MPV-map-proposal-review.md` MPV-FR-ZQRE.
22. **RMP-FR-NTCR** The outline of a feature in the plan shows the group **Tasks · N**: one entry for each task of the feature in the plan with its title, and one entry with the mark `not in the plan` for each unpublished task (per `../core/FOR-factory-orchestrator.md` FOR-FR-KZHC). An entry opens the task approval tab of the feature with that task selected.
22. **RMP-FR-JKKN** Under that group, the outline of a feature in the plan shows the coverage card of `TCC-task-coverage-card.md`.
22. **RMP-FR-YVXU** The decision bar of a feature in the plan also shows **Tasks**, which opens the task approval tab of the feature (per `CRA-task-approval.md`).
22. **RMP-FR-ECNC** Where a feature in the plan has no task, in the plan or not, the decision bar shows **Plan with @<agent>…** in place of **Tasks**. It opens the task approval tab of the feature and does there what **Plan with @agent…** does (per `CRA-task-approval.md` CRA-FR-JPVI).
22. **RMP-FR-DTPP** The decision bar of a feature in the plan shows the primary action **Go…** where the feature has a task. It opens the Go window with the feature as its scope (per `BTD-batch-decision.md`). A feature card that forms a package (per `../core/MPR-map-plan-proposals.md`) shows **Go…** beside **Accept feature**, with the package as the scope.
22. **RMP-FR-KLYF** The card and the full feature view of a package list its tasks with their names and their order. Each one opens its text in place.
22. **RMP-FR-XJCP** The view of a feature in the plan offers **Put on the shelf…**, which asks for an optional note and an optional date and invokes `"set factory shelf (target, entry)"`. A shelved feature shows `On the shelf`, with the note and the date, and **Take off the shelf** in place of **Go…**.
23. **RMP-FR-RBLK** The tab re-invokes `list_map_plan_proposals` on `"map plan proposals changed"` for its discussion, and `load_hld_gaps` on `"hld index changed"` and `"factory changed"`. An open full feature view whose row was withdrawn shows `This feature was withdrawn.` and only **Close**.

## User stories
- As an architect, I want to read the proposed roadmap grouped by release and milestone, so that I judge the order and not only each feature.
- As an architect, I want to read a large feature in full, with its stories and scenarios, before I accept it, so that I do not approve work I did not read.
- As an architect, I want to see which gaps of the HLD no proposed feature covers, so that I ask the planner for the gap.

## Wireframes
```
┌ Roadmap proposal ─────────────────────────────────────────────┬ Discussion | Coverage  @planner ┐
│ @planner · read HLD, specs, plan · no source code             │                                 │
│ N gaps in the HLD                           N of M decided    │ …thread…                        │
│ RELEASE R1 <name> · group of milestones                       │ ┌ proposal card ─────────────┐  │
│ ▸ M1 <name>  done · N features                                │ │ [Plan F-n in M2] [Plan all]│  │
│ ▾ M3 <name>  proposed · N features · this review              │ └────────────────────────────┘  │
│ ┌ [accepted] F-n <name>  cites RM-4, FA-7     [Revoke approval]┐                               │
│ ┌ [to decide] F-n <name>  cites FA-16, RM-2                   ┐│                               │
│ │ <summary>                                                   ││                               │
│ │ value: … · 3 stories · 8 scenarios · after F-n · open HLD decision                          │
│ │ [Accept feature] [Reject] [Discuss] [Move to…] [Open full feature]   Space A R D            │
│ A feature that you do not accept gets no tasks and no runs.   │ [Ask about the roadmap]         │
└───────────────────────────────────────────────────────────────┴─────────────────────────────────┘

┌ full feature view ───────────────────────────────────────────── [Open as tab] [×] ┐
│ [to decide] F-n <name>   @planner · M3 · after F-n · cites FA-16, RM-2   2 of 3  │
├ Outline ───────────┬ text ─────────────────────────────────┬ Discussion ─────────┤
│ Summary and value  │ <summary>                             │                     │
│ Stories · 3        │ S1 Hand over · 3 scenarios            │ …                   │
│  S1 Hand over 3    │ ```gherkin                            │                     │
│ More               │ Scenario: …                           │                     │
│ N scenarios · N lines · <path or issue>                    │                     │
├────────────────────┴───────────────────────────────────────┴─────────────────────┤
│ J K next, previous   [Edit stories] [Discuss] [Reject] [Accept feature]          │
│ Accept adds the feature and its stories to the plan. No task starts until …      │
└───────────────────────────────────────────────────────────────────────────────────┘
```
- Layout notes: a release label uses the `eb` eyebrow style above its milestones. Feature cards sit on `--bg-canvas` with a `--border-1` border; the selected card takes the `--accent` border. Decision states use the `badge` classes with their words. The full feature view uses the `modal` parts for its header and actions; its text scrolls on its own. Over the roadmap proposal tab, its three columns have fixed widths. In a feature tab, the action row above the view holds the discussion toggle, and the outline and the discussion column are resizable.

## UI contract boundary
- **Owned by the UI**: the tab and its identity, the grouping by release and milestone, the feature cards and their keys, the row edits of Move to and Edit stories until the decision, the Coverage view, the full feature view with its outline, Gherkin rendering, decision bar, and keys, and the feature tab with its label, column widths, and discussion toggle.
- **Delegated to backend (abstract)**:
  - `"list map plan proposals (discussion id)"`, `"accept map plan row (discussion id, proposal id, row key)"`, `"reject map plan row (discussion id, proposal id, row key)"`, `"reopen map plan row (discussion id, proposal id, row key)"`, and the event `"map plan proposals changed"` — owned by `../core/MPR-map-plan-proposals.md`.
  - `"get factory state"`, `"approve factory item (item_id, plan_revision)"`, `"revoke factory approval (item_id)"`, `"set factory shelf (target, entry)"`, and `"load feature stories (item_id)"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"open factory discussion (target)"` — owned by `../core/FDS-factory-discussions.md`.
  - `"load hld gaps"` and the event `"hld index changed"` — owned by `../core/HLI-hld-index.md`.

## Non-functional requirements
- No feature reaches the plan before the author accepts its row. The tab holds row edits in memory until the decision.
- A proposal of a few hundred rows renders and scrolls without a visible delay.
