# HLD editor

**Spec code:** `HLE`
**HLD:** FA-1, FA-9

## Intent
The HLD editor is the Define stage of the Factory (FA-1, FA-9). An HLD file opens in the Editor tab as each Markdown file does, and the tab adds an outline of its headings, a list of the gaps of the project, and a trace band for the HLD part at the caret. The author writes the HLD in any form, and Synthesis asks for no ID or heading form. The author and agents edit the HLD in the discussion column of the file: an agent proposes hunks, and the author decides each hunk with the review of `PCR-prompt-change-review.md`. The outline shows the document and nothing else. The gaps and the changed parts stand in a view of their own, so the author knows what to plan next. Out of scope: a separate HLD tab kind, a gate on an HLD edit, any pause of the Factory on an HLD edit, and a view that reviews links.

## Functional requirements
1. **HLE-FR-ATND** A file is an **HLD file** while `load_hld_index` lists its path. An HLD file opens in the Editor tab (per `EDT-editor.md`) with the parts of this spec. Its tab chip reads `HLD`. Every other Markdown file opens without them.
2. **HLE-FR-WXMB** The Editor tab of an HLD file shows the **HLD outline** as a pane at its leading side, before the document column. The outline lists the headings of the file by the rules of the table of contents of `EDT-editor.md` EDT-FR-PNGU: each heading of levels 1 to 6 in document order, indented by level, with its text as plain text. It shows no ticket, no state, and no badge.
5. **HLE-FR-MJHZ** The outline footer shows the actions **Decompose with @<agent>…** and **Analyze gaps with @<agent>…**, where `<agent>` is the agent that `roles` of `"get factory state"` names for the `planning` slot, and **Convert HLD IDs…** where `HCD-hld-conversion-dialog.md` HCD-FR-KTRA applies.
6. **HLE-FR-PNUW** Activating a heading in the outline scrolls the document to it and puts the caret there. Moving the caret into the text of an HLD part selects the innermost part that holds it.
7. **HLE-FR-ESMW** The outline header holds a switch of two views: **Outline** and **Gaps**, with the count of the rows of the Gaps view, less the rows of **Decided**. The gap line in the details of **HLD** on the project line (per `PRL-project-line.md` PRL-FR-VMGU) shows the Gaps view when it opens the file.
7. **HLE-FR-QMTB** The **Gaps** view lists the gap analysis of `load_hld_gaps` for the whole project, in these groups, and leaves out an empty group: **No ticket** (`unplanned`, less each part of a `no_ticket` finding, so no part stands two times), **Changed** (`changed_since_planned`, with its items), **Not in the HLD** (`unknown_citations` and `missing_decisions`, each name that matches no part), **From the last check** (`findings`, with their kind and text), **Sections changed since the check** (`changed_sections`), **Duplicate IDs** (`duplicates` of the index, with their places), and **Decided** (each part with the decision `no_ticket` or on the shelf). With no row outside **Decided**, it says `No gaps`, and where `checked_at` is null, it says `No check ran yet. Text with no requirement ID needs a check to show its gaps.` in place of it.
7. **HLE-FR-HCWD** Activating a row of the Gaps view that names a part opens its HLD file where it is not open, scrolls to the part, and selects it.
7. **HLE-FR-ZNFJ** A row of **No ticket**, and a row of a `no_ticket` finding that names a part, offers **No ticket needed** and **Put on the shelf…**. A row of **Decided** offers **Remove decision** where its part has a decision, and else **Take off the shelf**. Thus the author can take back a choice on each part, also on a part that is not a heading. A row of a decision that names no part offers **Remove decision**. They invoke `"decide hld part (part, decision)"` and `"set factory shelf (target, entry)"`. A refusal shows in an Error toast.
8. **HLE-FR-ZQZR** While a part that a ticket links is selected, or a requirement, a **trace band** shows above the editing surface: the breadcrumb `<file> › <section>`, the name and the title of the part, the counts of its roadmap items, tasks, runs, and merged items from `load_hld_trace`, and the count of off-HLD items in the milestones of its roadmap items.
9. **HLE-FR-JAHM** Activating a count of the trace band expands a list under the band with one row for each item of that count: the milestone, the task label, and its status word. Activating a row opens its surface by the routing of `WQU-work-queue.md`.
10. **HLE-FR-BUSC** The action chip of a pending hunk that changes the text of a part that plan items link shows the muted line `N plan items link <name>. After you accept, they show as changed.` The hunk is decided as any other hunk, with no further step.
11. **HLE-FR-AIDV** The discussion column of an HLD file is the artifact discussion of the file (per `DDS-task-discussion.md`). A new discussion addresses first the agent that `roles` of `"get factory state"` names for the `architecture` slot. Its toggle, presets, and accelerator are those of `EDT-editor.md` EDT-FR-16.
12. **HLE-FR-BABV** The selected part is the subject of the next message in the discussion column. It stands as a chip in the composer, which follows the selected part.
13. **HLE-FR-RKBB** **Decompose with @<agent>…** opens the roadmap proposal tab (per `RMP-roadmap-proposal.md`) with its composer focused and the selected part named in the composer as a draft text. It sends nothing.
13. **HLE-FR-UDGS** **Analyze gaps with @<agent>…** opens the roadmap proposal tab with its composer focused. The composer holds a draft text that asks for a check of the selected part, or of the open file where no part is selected. It sends nothing.
13. **HLE-FR-TVLF** **Plan this with @<agent>** stands in the row menu of a heading in the outline, in the trace band, and in the context menu of a selection of at least one character in the document. `<agent>` is the agent of the `planning` slot. It posts one request of the author at once and shows the discussion that answers it.
13. **HLE-FR-HQYT** Where one open feature of the plan links the part, the request goes to the Factory discussion of that feature. Otherwise it goes to the roadmap discussion.
13. **HLE-FR-VAGT** The request names the file, the part by its name, and the selected text as a quote, and asks for one package: the feature, its tasks, and their order. For text in no part, it names the file alone.
13. **HLE-FR-HBNC** An edit of the HLD file that is not saved is saved first, because the agent reads the file from disk. A save that is refused posts nothing and shows the refusal of the editor.
13. **HLE-FR-VWFZ** The row menu of a heading in the outline offers **No ticket needed**, **Put on the shelf…**, and, on a part with a decision or on the shelf, **Remove decision** or **Take off the shelf**. The dialog of the shelf says that work which is in the plan already goes on.
14. **HLE-FR-UTAO** Where `load_hld_index` lists more than one file, the outline shows the **HLD tree**: one node for each file, in the order of the settings, with the file name and its component name where it has one. The node of the open file is expanded.
15. **HLE-FR-MKCV** Activating a heading under another file node opens that file in its Editor tab, or focuses the tab that shows it, and scrolls to the heading there.
17. **HLE-FR-FJSB** The outline, the Gaps view, and the trace band re-invoke their loaders on `"hld index changed"` and `"factory changed"`. A selected part that no longer exists clears the selection and hides the band.
18. **HLE-FR-WLMF** One control in the Editor toolbar hides and shows the HLD outline. The hidden state is kept per file for the session.
19. **HLE-FR-KQDM** A vertical **splitter** stands between the outline pane and the document column. The pointer over the splitter shows the resize cursor. While the author drags the splitter, the width of the outline follows the pointer with no delay. A drag that the system cancels restores the width that the outline had before the drag.
20. **HLE-FR-VWTB** The width of the outline is at least 180px and at most 480px. The document column keeps at least 480px of the width of the layout. Where the layout cannot give both, the outline takes the minimum width.
21. **HLE-FR-CNSY** The width of the outline is limited again each time the layout changes size. Where the layout stacks the outline above the document (HLE-FR-DUSA), the splitter is hidden and the width has no effect.
22. **HLE-FR-ZXNE** The width is saved when a drag ends and when a key changes it, as `hld_outline_width_px` of the app preferences (per `../core/GSS-global-settings-storage.md` GSS-FR-TNXL). The next start shows the saved width. An outline that the author never resized is 264px wide. A drag that ends at its starting width saves nothing.
23. **HLE-FR-PHJC** The splitter has the role `separator`, the orientation `vertical`, the accessible name `Outline width`, and `aria-valuenow`, `aria-valuemin`, and `aria-valuemax` in pixels. It takes keyboard focus. While it has focus, `ArrowLeft` and `ArrowRight` change the width by 16px, `Home` sets the minimum, and `End` sets the maximum, each within the bounds of HLE-FR-VWTB.
24. **HLE-FR-DUSA** The outline pane scrolls on its own: its header and its footer stay in place, and a change of its width does not change the scroll of the document column. Where the layout is narrower than 680px, the outline stands above the document with a part of the height.

## User stories
- As an architect, I want to see which requirements have no ticket and which linked parts changed, so that I know what to plan next.
- As an architect, I want to know before I accept a hunk which plan items link the part it changes, so that I can re-plan them when I choose.
- As an architect of a program, I want to move between the program HLD and the component HLDs in one tree, so that I keep one picture of the system.

## Wireframes
```
┌ [Outline|Gaps 4] ───┬ HLD.md › Debugging ────────────────────────┬ Discussion  @architect ┐
│ ▾ HLD.md (program)  │ TF-6.2 Waveform latency                    │ [TF-6.2 ×]             │
│   Vision            │ 2 roadmap items · 5 tasks · 2 runs         │      · no source code  │
│   Debugging         ├────────────────────────────────────────────┤ …thread…               │
│     Causal debugging│ <document>                                 │                        │
│ ▸ server/HLD.md     │                                            │                        │
│ ─────────────────── │                                            │ [Reply to @architect]  │
│ [Decompose with @planner…]                                       │                        │
│ [Analyze gaps with @planner…]                                    │                        │
└─────────────────────┴────────────────────────────────────────────┴────────────────────────┘
```
- Layout notes: the outline pane has the width of its splitter (HLE-FR-KQDM) and scrolls on its own. Requirement IDs use the monospace face and `--fg-3`. The trace band sits in the band of `EDT-editor.md` between the action cluster and the editing surface, and never moves the text below it while it expands.

## UI contract boundary
- **Owned by the UI**: the outline pane and its tree, the Gaps view with its groups and actions, the selection that follows the caret, the trace band and its expanded list, the hunk note, the subject chip, the outline toggle and its restored state, the outline splitter with its width, the draft texts of the Decompose and Analyze gaps actions, and the text of the request of **Plan this**.
- **Delegated to backend (abstract)**:
  - `"load hld index"`, `"load hld trace (feature_id)"`, `"load hld gaps"`, `"decide hld part (part, decision)"`, and the event `"hld index changed"` — owned by `../core/HLI-hld-index.md`.
  - `"get factory state"`, `"set factory shelf (target, entry)"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"open factory discussion (target)"` — owned by `../core/FDS-factory-discussions.md`, and `"add comment to discussion (discussion, body, quotes, attachments)"` — owned by `../core/CMS-comments-storage.md`.
  - `"load app preferences"` and `"save app preferences"` — owned by `../core/GSS-global-settings-storage.md`.

## Non-functional requirements
- The HLD file stays a plain Markdown file. The outline, the Gaps view, and the band read it and write nothing to it. Only an accepted hunk and an edit of the author change it.
- The outline answers fast enough to follow each edit of the author without a visible delay on an HLD of a few thousand lines.
