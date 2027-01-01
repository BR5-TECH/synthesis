# HLD editor

**Spec code:** `HLE`
**HLD:** FA-1, FA-9

## Intent
The HLD editor is the Define stage of the Factory (FA-1, FA-9). An HLD file opens in the Editor tab as each Markdown file does, and the tab adds a trace band for the HLD part at the caret. The headings of the HLD and the gaps of the project stand in the HLD panel (per `HPN-hld-panel.md`), so the document keeps its full width. The author writes the HLD in any form, and Synthesis asks for no ID or heading form. The author and agents edit the HLD in the discussion column of the file: an agent proposes hunks, and the author decides each hunk with the review of `PCR-prompt-change-review.md`. The selected part is the subject of the next message, so the author plans it or asks about it by text or by voice. Out of scope: a separate HLD tab kind, a gate on an HLD edit, any pause of the Factory on an HLD edit, and a view that reviews links.

## Functional requirements
1. **HLE-FR-ATND** A file is an **HLD file** while `load_hld_index` lists its path. An HLD file opens in the Editor tab (per `EDT-editor.md`) with the parts of this spec. Its tab chip reads `HLD`. Every other Markdown file opens without them.
6. **HLE-FR-PNUW** Moving the caret into the text of an HLD part selects the innermost part that holds it. The HLD panel marks its heading (per `HPN-hld-panel.md` HPN-FR-ZHWE).
8. **HLE-FR-ZQZR** While a part that a ticket links is selected, or a requirement, a **trace band** shows above the editing surface: the breadcrumb `<file> › <section>`, the name and the title of the part, the counts of its roadmap items, tasks, runs, and merged items from `load_hld_trace`, and the count of off-HLD items in the milestones of its roadmap items.
9. **HLE-FR-JAHM** Activating a count of the trace band expands a list under the band with one row for each item of that count: the milestone, the task label, and its status word. Activating a row opens its surface by the routing of `WQU-work-queue.md`.
10. **HLE-FR-BUSC** The action chip of a pending hunk that changes the text of a part that plan items link shows the muted line `N plan items link <name>. After you accept, they show as changed.` The hunk is decided as any other hunk, with no further step.
11. **HLE-FR-AIDV** The discussion column of an HLD file is the artifact discussion of the file (per `DDS-task-discussion.md`). A new discussion addresses first the agent that `roles` of `"get factory state"` names for the `architecture` slot. Its toggle, presets, and accelerator are those of `EDT-editor.md` EDT-FR-16.
12. **HLE-FR-BABV** The selected part is the subject of the next message in the discussion column. It stands as a chip in the composer, which follows the selected part.
13. **HLE-FR-TVLF** **Plan this with @<agent>** stands in the row menu of a heading in the HLD panel (per `HPN-hld-panel.md` HPN-FR-VWFZ), in the trace band, and in the context menu of a selection of at least one character in the document. `<agent>` is the agent of the `planning` slot. It posts one request of the author at once and shows the discussion that answers it.
13. **HLE-FR-HQYT** Where one open feature of the plan links the part, the request goes to the Factory discussion of that feature. Otherwise it goes to the roadmap discussion.
13. **HLE-FR-VAGT** The request names the file, the part by its name, and the selected text as a quote, and asks for one package: the feature, its tasks, and their order. For text in no part, it names the file alone.
13. **HLE-FR-HBNC** An edit of the HLD file that is not saved is saved first, because the agent reads the file from disk. A save that is refused posts nothing and shows the refusal of the editor.
17. **HLE-FR-FJSB** The trace band re-invokes its loaders on `"hld index changed"` and `"factory changed"`. A selected part that no longer exists clears the selection and hides the band.

## User stories
- As an architect, I want to know before I accept a hunk which plan items link the part it changes, so that I can re-plan them when I choose.
- As an architect, I want to see what the plan has for the part at the caret, so that I know the effect of an edit.

## Wireframes
```
┌ HLD.md › Debugging ──────────────────────────────┬ Discussion  @architect ┐
│ TF-6.2 Waveform latency                          │ [TF-6.2 ×]             │
│ 2 roadmap items · 5 tasks · 2 runs               │      · no source code  │
├──────────────────────────────────────────────────┤ …thread…               │
│ <document>                                       │                        │
│                                                  │ [Reply to @architect]  │
└──────────────────────────────────────────────────┴────────────────────────┘
```
- Layout notes: requirement IDs use the monospace face and `--fg-3`. The trace band sits in the band of `EDT-editor.md` between the action cluster and the editing surface, and never moves the text below it while it expands.

## UI contract boundary
- **Owned by the UI**: the selection that follows the caret, the trace band and its expanded list, the hunk note, the subject chip, and the text of the request of **Plan this**.
- **Delegated to backend (abstract)**:
  - `"load hld index"`, `"load hld trace (feature_id)"`, `"load hld gaps"`, and the event `"hld index changed"` — owned by `../core/HLI-hld-index.md`.
  - `"get factory state"` and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"open factory discussion (target)"` — owned by `../core/FDS-factory-discussions.md`, and `"add comment to discussion (discussion, body, quotes, attachments)"` — owned by `../core/CMS-comments-storage.md`.

## Non-functional requirements
- The HLD file stays a plain Markdown file. The band reads it and writes nothing to it. Only an accepted hunk and an edit of the author change it.
- The selection follows the caret without a visible delay on an HLD of a few thousand lines.
