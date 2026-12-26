# HLD editor

**Spec code:** `HLE`
**HLD:** FA-1, FA-9

## Intent
The HLD editor is the Define stage of the Factory (FA-1, FA-9). An HLD file opens in the Editor tab as each Markdown file does, and the tab adds an HLD outline, a trace band for the selected feature, and the gap marks of the HLD gap analysis. The author and agents edit the HLD in the discussion column of the file: an agent proposes hunks, and the author decides each hunk with the review of `PCR-prompt-change-review.md`. The outline shows which HLD features have plan items, which are in runs, and which have no plan item or changed after they were planned, so the author knows what to decompose next. Where the project has several HLD files, the outline is a tree of them. Out of scope: a separate HLD tab kind, a gate on an HLD edit, and any pause of the Factory on an HLD edit.

## Functional requirements
1. **HLE-FR-ATND** A file is an **HLD file** while `load_hld_index` lists its path. An HLD file opens in the Editor tab (per `EDT-editor.md`) with the parts of this spec. Its tab chip reads `HLD`. Every other Markdown file opens without them.
2. **HLE-FR-WXMB** The Editor tab of an HLD file shows the **HLD outline** as a pane at its leading side, before the document column. The outline lists the capabilities of the file in file order, and under each capability its features, each with its ID in monospace and its title.
3. **HLE-FR-RVOZ** Each feature in the outline shows one state dot: `--ok` where an approved plan item cites it, `--live` where a run of such an item is active, and none otherwise. An unplanned feature shows the badge `no plan`, a specified feature the quiet badge `specified`, and a feature changed since planned `changed`, all from `load_hld_gaps`.
4. **HLE-FR-NYCS** A feature whose text a pending hunk of the file changes shows the badge `N hunks` in the outline. Activating the badge reveals the first such hunk in the document column (per `PCR-prompt-change-review.md`).
5. **HLE-FR-MJHZ** The outline footer shows one muted legend line for the dots and the count `N features are not planned` of the unplanned features, and the actions **Decompose with @<agent>…** and **Analyze gaps with @<agent>…**, where `<agent>` is the agent that `roles` of `"get factory state"` names for the `planning` slot.
6. **HLE-FR-PNUW** Activating a feature in the outline scrolls the document to its line and selects it. Moving the caret into the text of a feature also selects that feature in the outline.
7. **HLE-FR-ESMW** The outline header holds a **Gaps** filter. While it is on, the outline shows only the features with a `no plan` or `changed` badge, and their capabilities. The gap line in the details of **HLD** on the project line (per `PRL-project-line.md` PRL-FR-VMGU) turns the filter on when it opens the file.
8. **HLE-FR-ZQZR** While a feature is selected, a **trace band** shows above the editing surface: the breadcrumb `<file> › <capability>`, the feature ID and title, the counts of its roadmap items, change requests, runs, and merged items from `load_hld_trace`, and the count of off-HLD items in the milestones of its roadmap items.
9. **HLE-FR-JAHM** Activating a count of the trace band expands a list under the band with one row for each item of that count: the milestone, the task label, and its status word. Activating a row opens its surface by the routing of `WQU-work-queue.md`.
10. **HLE-FR-BUSC** The action chip of a pending hunk that changes the text of a feature that plan items cite shows the muted line `N plan items cite <ID>. After you accept, they show as changed since planned.` The hunk is decided as any other hunk, with no further step.
11. **HLE-FR-AIDV** The discussion column of an HLD file is the artifact discussion of the file (per `DDS-draft-discussion.md`). A new discussion addresses first the agent that `roles` of `"get factory state"` names for the `architecture` slot. Its toggle, presets, and accelerator are those of `EDT-editor.md` EDT-FR-16.
12. **HLE-FR-BABV** The selected feature is the subject of the next message in the discussion column. It stands as a chip in the composer, which follows the selected feature.
13. **HLE-FR-RKBB** **Decompose with @<agent>…** opens the roadmap proposal tab (per `RMP-roadmap-proposal.md`) with its composer focused and the selected features named in the composer as a draft text. It sends nothing.
13. **HLE-FR-UDGS** **Analyze gaps with @<agent>…** opens the roadmap proposal tab with its composer focused. The composer holds a draft text that asks for a gap analysis of the selected feature, or of the open file where no feature is selected. It sends nothing.
13. **HLE-FR-TVLF** **Plan this with @<agent>** stands on the row of a feature in the outline, in the trace band, and in the context menu of a selection of at least one character in the document. `<agent>` is the agent of the `planning` slot. It posts one request of the author at once and shows the discussion that answers it.
13. **HLE-FR-HQYT** Where one open feature of the plan cites the HLD feature, the request goes to the Factory discussion of that feature. Otherwise it goes to the roadmap discussion. Text inside an HLD feature counts as that feature.
13. **HLE-FR-VAGT** The request names the file, the HLD feature, and the selected text as a quote, and asks for one package: the feature, its change requests, and their order. For text in no feature and with no title of its own, it also asks where the text belongs in the HLD.
13. **HLE-FR-KWVJ** Where the text stands in a titled list item or heading with no feature ID, **Plan this** first invokes `"assign hld feature id (path, line, title)"`, and the request names the new ID. A heading that names a capability, for example `### FA: Factory`, gets no ID. The outline then lists the feature. A refusal posts nothing and shows its reason in an Error toast.
13. **HLE-FR-TQZX** A feature with a hidden ID (per `../core/HLI-hld-index.md` HLI-FR-PRNP) shows its ID in the outline and in the trace band, as each other feature does. **Copy ID** in the row menu copies it.
13. **HLE-FR-HBNC** An edit of the HLD file that is not saved is saved first, because the agent reads the file from disk. A save that is refused posts nothing and shows the refusal of the editor.
13. **HLE-FR-VWFZ** The row menu of a feature offers **Put on the shelf…** and, on a shelved one, **Take off the shelf**, which invoke `"set factory shelf (target, entry)"` with the HLD feature. A shelved feature shows the quiet badge `on the shelf` in place of `no plan` and `changed`, and the **Gaps** filter leaves it out. The dialog says that work which is in the plan already goes on.
14. **HLE-FR-UTAO** Where `load_hld_index` lists more than one file, the outline shows the **HLD tree**: one node for each file, in the order of the settings, with the file name, its component name where it has one, and its feature count. The node of the open file is expanded.
15. **HLE-FR-MKCV** Activating a feature under another file node opens that file in its Editor tab, or focuses the tab that shows it, and selects the feature there.
16. **HLE-FR-NKEA** Where `load_hld_index` reports a feature ID in more than one place, each copy shows the badge `duplicate ID` in the outline, with a tooltip that names the other files and lines.
16. **HLE-FR-JWKE** Where `load_hld_gaps` returns `off_hld_specifications`, the outline ends with one group **Not in the HLD** and its count, after the features of all HLD files. The group is closed at first. Open, it holds one row for each specification with its file name, and the path as its tooltip. The **Gaps** filter keeps the group.
16. **HLE-FR-BNYR** Activating a row of **Not in the HLD** opens that specification in its Editor tab. The group is a reminder and blocks nothing.
17. **HLE-FR-FJSB** The outline and the trace band re-invoke their loaders on `"hld index changed"` and `"factory changed"`. A selected feature that no longer exists clears the selection and hides the band.
18. **HLE-FR-WLMF** One control in the Editor toolbar hides and shows the HLD outline. The hidden state is kept per file for the session.
19. **HLE-FR-KQDM** A vertical **splitter** stands between the outline pane and the document column. The pointer over the splitter shows the resize cursor. While the author drags the splitter, the width of the outline follows the pointer with no delay. A drag that the system cancels restores the width that the outline had before the drag.
20. **HLE-FR-VWTB** The width of the outline is at least 180px and at most 480px. The document column keeps at least 480px of the width of the layout. Where the layout cannot give both, the outline takes the minimum width.
21. **HLE-FR-CNSY** The width of the outline is limited again each time the layout changes size. Where the layout stacks the outline above the document (HLE-FR-DUSA), the splitter is hidden and the width has no effect.
22. **HLE-FR-ZXNE** The width is saved when a drag ends and when a key changes it, as `hld_outline_width_px` of the app preferences (per `../core/GSS-global-settings-storage.md` GSS-FR-TNXL). The next start shows the saved width. An outline that the author never resized is 264px wide. A drag that ends at its starting width saves nothing.
23. **HLE-FR-PHJC** The splitter has the role `separator`, the orientation `vertical`, the accessible name `Outline width`, and `aria-valuenow`, `aria-valuemin`, and `aria-valuemax` in pixels. It takes keyboard focus. While it has focus, `ArrowLeft` and `ArrowRight` change the width by 16px, `Home` sets the minimum, and `End` sets the maximum, each within the bounds of HLE-FR-VWTB.
24. **HLE-FR-DUSA** The outline pane scrolls on its own: its header and its footer stay in place, and a change of its width does not change the scroll of the document column. Where the layout is narrower than 680px, the outline stands above the document with a part of the height.

## User stories
- As an architect, I want to see which HLD features have no plan item, so that I know what to decompose next.
- As an architect, I want to know before I accept a hunk which plan items cite the feature it changes, so that I can re-plan them when I choose.
- As an architect of a program, I want to move between the program HLD and the component HLDs in one tree, so that I keep one picture of the system.

## Wireframes
```
┌ HLD outline ────────┬ HLD.md › Capabilities › Factory ──────────────┬ Discussion  @architect ┐
│ [Gaps]              │ FA-16 Who orchestrates                         │ [FA-16 ×]              │
│ ▾ HLD.md (program)  │ 2 roadmap items · 5 CRs · 2 runs · 1 merged    │      · no source code  │
│  Factory            ├────────────────────────────────────────────────┤ …thread…               │
│  ● FA-1 HLD         │ <feature text>                                 │                        │
│    FA-9 Trace [no plan]                                              │                        │
│  ● FA-16 Who orch. [2 hunks] │ ┌ hunk 1 of 2 @agent [Accept][Reject][Discuss]┐                │
│ ▸ server/HLD.md (server) 11 │ │ N plan items cite FA-16. After you accept…  │                │
│ ▸ Not in the HLD 23 │ │                                              │ │                     │
│ ─────────────────── │ └──────────────────────────────────────────────┘ │                     │
│ ● planned ● in runs │                                                │                        │
│ 3 are not planned   │                                                │ [Reply to @architect]  │
│ [Decompose with @planner…]                                           │                        │
│ [Analyze gaps with @planner…]                                        │                        │
└─────────────────────┴────────────────────────────────────────────────┴────────────────────────┘
```
- Layout notes: the outline pane has the width of its splitter (HLE-FR-KQDM) and scrolls on its own. Feature IDs use the monospace face and `--fg-3`. The state dots use the `dot` classes and the badges the `badge` classes, each with its word. The trace band sits in the band of `EDT-editor.md` between the action cluster and the editing surface, and never moves the text below it while it expands.

## UI contract boundary
- **Owned by the UI**: the outline pane and its tree, the dots and badges, the Gaps filter, the selection that follows the caret, the trace band and its expanded list, the hunk note, the subject chip, the outline toggle and its restored state, the outline splitter with its width, the **Not in the HLD** group and its open state, the draft texts of the Decompose and Analyze gaps actions, and the text of the request of **Plan this**.
- **Delegated to backend (abstract)**:
  - `"assign hld feature id (path, line, title)"`, `"load hld index"`, `"load hld trace (feature_id)"`, `"load hld gaps"`, and the event `"hld index changed"` — owned by `../core/HLI-hld-index.md`.
  - `"get factory state"`, `"set factory shelf (target, entry)"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"open factory discussion (target)"` — owned by `../core/FDS-factory-discussions.md`, and `"add comment to discussion (discussion, body, quotes, attachments)"` — owned by `../core/CMS-comments-storage.md`.
  - `"load app preferences"` and `"save app preferences"` — owned by `../core/GSS-global-settings-storage.md`.

## Non-functional requirements
- The HLD file stays a plain Markdown file. The outline and the band read it and write nothing to it. Only an accepted hunk, an edit of the author, and the ID marker of **Plan this** change it.
- The outline answers fast enough to follow each edit of the author without a visible delay on an HLD of a few thousand lines.
