# HLD panel

**Spec code:** `HPN`
**HLD:** FA-1, FA-9

## Intent
The HLD panel is the vertical-panel surface that shows the HLD of the project. It lists the headings of each HLD document and the gaps of the project, so the author moves in the design and sees what to plan next. A project can have one HLD document or many, and one filter searches all of them. The panel shows the text of the author and nothing else: the outline has no ticket, no state, and no badge. The author asks an agent in a discussion, by text or by voice, with the selected part as the subject (per `HLE-hld-editor.md` HLE-FR-BABV). Out of scope: a button that only prepares a request for an agent, an edit of an HLD document, and the choice of the HLD files, which is a project setting.

## Functional requirements
1. **HPN-FR-AJKG** HLD is a vertical-panel surface. Its activity-bar toggle is in the leading cluster directly after Project (per `SNV-shell-navigation.md` SNV-FR-44), has the tooltip **HLD** (SNV-FR-49), and shows the panel on the terms of SNV-FR-45. HLD is not the surface that is selected when a project with no saved surface opens (per `OVW-overview.md` OVW-FR-05).
2. **HPN-FR-AUAR** The panel shows, from top to bottom: a header with the name **HLD**, the text filter, the view selector, and the list. The header, the filter, and the selector stay in place while the list scrolls (per `SNV-shell-navigation.md` SNV-FR-58). The panel has no footer.
3. **HPN-FR-ESMW** The view selector is one row of SNV-FR-62 with two positions: **Outline** and **Gaps**. While the Gaps view has rows that are not in the group **Decided**, the **Gaps** position also shows their count.
4. **HPN-FR-QWJE** The view and the filter text stay in memory for the session. They survive a switch to another panel, a change of the active tab, and a hidden panel. A different project or worktree starts with **Outline** and an empty filter.
5. **HPN-FR-VMLU** A gap at the end of the project line (per `PRL-project-line.md` PRL-FR-VMGU), and a gap in the list of all features, show this panel with the **Gaps** view and an empty filter. A hidden vertical panel opens.

**The outline**

6. **HPN-FR-UTAO** The outline lists each HLD document of `load_hld_index` in the order of the settings. Where there is more than one document, each has one **document row** that expands and collapses, with its headings below it.
7. **HPN-FR-XROK** A document row shows the **name** of the document: the text of its first heading of level 1, or its file name where it has no such heading. That heading is not listed again below the row. The tooltip shows the project-relative path. Documents with the same name also show their paths, muted.
8. **HPN-FR-WXMB** The outline lists the headings of a document by the rules of the table of contents of `EDT-editor.md` EDT-FR-PNGU: levels 1 to 6 in document order, indented by level, as plain text. The headings of the document in the active Editor tab follow each edit of its buffer. The headings of each other document come from the index. A document with no heading below its name shows `No headings`.
9. **HPN-FR-TFYM** Where there is one document, its headings show with no document row and with its level 1 heading as the first row. A document that has no level 1 heading starts with a row that shows its file name.
10. **HPN-FR-DTEC** A document row expands when its document becomes the document of the active Editor tab. Else it stays as the author left it, and a row that the author never changed is collapsed.
11. **HPN-FR-MKCV** Activating a heading or the name of a document opens that document in its Editor tab, or focuses the tab that shows it, scrolls to the heading, and puts the caret there. In the document of the active Editor tab, it only scrolls and moves the caret. A file name that stands for a title has no heading, so activating it only opens the document.
12. **HPN-FR-ZHWE** The outline marks one heading: the last one at or before the start of the selected part of the active Editor tab (per `HLE-hld-editor.md` HLE-FR-PNUW). With no selected part, it marks none.
13. **HPN-FR-VWFZ** The row menu of a heading offers **Plan this with @<agent>** (per `HLE-hld-editor.md` HLE-FR-TVLF), **No ticket needed**, **Put on the shelf…**, and, on a part with a decision or on the shelf, **Remove decision** or **Take off the shelf**. The dialog of the shelf says that work which is in the plan already goes on.
14. **HPN-FR-SWGZ** A file of the settings that does not exist shows as a row with its file name and `not found`. It has no headings, and activating it does nothing.

**The Gaps view**

15. **HPN-FR-QMTB** The **Gaps** view lists the gap analysis of `load_hld_gaps` for the whole project, in the groups of HPN-FR-ACCN, and leaves out an empty group. With no row outside **Decided**, it says `No gaps`. Where `checked_at` is null, it says `No check ran yet. Ask <agent> what is missing in the HLD.` in place of it, with the agent of the `planning` slot.
16. **HPN-FR-ACCN** The groups are:
    - **No ticket**: `unplanned`, less each part of a `no_ticket` finding, so no part stands two times.
    - **Changed**: `changed_since_planned`, with its items.
    - **Not in the HLD**: `unknown_citations` and `missing_decisions`, each name that matches no part.
    - **From the last check**: `findings`, with their kind and text.
    - **Sections changed since the check**: `changed_sections`.
    - **Duplicate IDs**: `duplicates` of the index, with their places.
    - **Decided**: each part with the decision `no_ticket` or on the shelf.
17. **HPN-FR-DHZX** Where there is more than one HLD document, each gap row that names a part also shows the name of its document (HPN-FR-XROK).
18. **HPN-FR-HCWD** Activating a gap row that names a part opens its HLD document as HPN-FR-MKCV states, and selects the part.
19. **HPN-FR-ZNFJ** A row of **No ticket**, and a row of a `no_ticket` finding that names a part, offers **No ticket needed** and **Put on the shelf…**. They invoke `"decide hld part (part, decision)"` and `"set factory shelf (target, entry)"`. A refusal shows in an Error toast.
20. **HPN-FR-YERB** A row of **Decided** offers **Remove decision** where its part has a decision, and else **Take off the shelf**. Thus the author can take back a choice on each part, also on a part that is not a heading. A row of a decision that names no part offers **Remove decision**.

**The filter**

21. **HPN-FR-PYVQ** In the **Outline** view, the filter field says `Filter headings…` and keeps each heading whose text contains the typed text, with no regard to case, in all documents. The headings above a match stay, muted. A document with a match below its name shows expanded. A document with a match in its name alone shows as one row. Each other document is hidden.
22. **HPN-FR-FCID** In the **Gaps** view, the filter field says `Filter gaps…` and keeps each row whose name, title, details, or document name contains the typed text, with no regard to case. A group with no row is hidden. The count of the **Gaps** position does not change with the filter.
23. **HPN-FR-NZZD** A filter that matches nothing shows `No heading matches this filter.` or `No gap matches this filter.` in the region of the list (per `SNV-shell-navigation.md` SNV-FR-61).

**States**

24. **HPN-FR-JMIO** A project with no HLD file shows the first-class empty state of SNV-FR-60: the line `No HLD yet.`, one sentence on what an HLD is, and the action **Add HLD file…**, which opens the Factory section of the project settings (per `SET-project-settings.md`).
25. **HPN-FR-ETRZ** While the first read of the index runs, the list says `Reading the HLD…`. Where that read fails, it says `The HLD could not be read.` with **Try again**. A later read that fails keeps the list that shows.
26. **HPN-FR-HUVN** The panel reads the index, the gaps, and the Factory state again on `"hld index changed"` and `"factory changed"`, and when the project or the worktree changes.
27. **HPN-FR-LGHI** While the HLD has IDs that a conversion can change, the header has a `⋯` menu with **Convert HLD IDs…** (per `HCD-hld-conversion-dialog.md` HCD-FR-KTRA). Else the header has no menu.
28. **HPN-FR-TXLM** The keyboard reaches the filter, the selector, each row, and each action of a row. A document row states if it is expanded. Each control has an accessible name and a visible focus indicator.

## User stories
- As an architect, I want to see the headings of each HLD document in one panel, so that I go to a part with one click while the document keeps its width.
- As an architect of a program, I want one filter for all HLD documents, so that I find a part when I do not know which document has it.
- As an architect, I want to see which parts have no ticket and which linked parts changed, so that I know what to plan next.

## Wireframes
```
┌ HLD ─────────────────────────┐   ┌ HLD ─────────────────────────┐
│ [⌕ Filter headings…        ] │   │ [⌕ Filter gaps…            ] │
│      [OUTLINE] [GAPS 4]      │   │      [OUTLINE] [GAPS 4]      │
│ ▾ Payments v2 HLD            │   │ NO TICKET                    │
│     Capabilities             │   │ Chargeback alerts            │
│       Checkout           [⋯] │   │ Payments v2 HLD              │
│       Risk                   │   │ [No ticket needed]           │
│       Settlement             │   │ [Put on the shelf…]          │
│     Decisions                │   │ CHANGED                      │
│ ▸ Ledger HLD                 │   │ Disputes                     │
│ ▸ Risk and compliance HLD    │   │ Payments v2 HLD              │
└──────────────────────────────┘   └──────────────────────────────┘
```
- Layout notes: the panel uses the header, the filter field, the selector, and the rows of the Project panel. A requirement ID at the start of a heading uses the monospace face and `--fg-3`. The `⋯` control of a row shows on the row in use and on the marked row.

## UI contract boundary
- **Owned by the UI**: the view, the filter, the expanded rows, the name of a document, the marked heading, and the groups of the gaps.
- **Delegated to backend (abstract)**:
  - `"load hld index"`, `"load hld gaps"`, `"decide hld part (part, decision)"`, and the event `"hld index changed"` — owned by `../core/HLI-hld-index.md`.
  - `"get factory state"`, `"set factory shelf (target, entry)"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.

## Non-functional requirements
- The panel reads the HLD documents and writes nothing to them.
- The outline follows each edit of the author with no visible delay on an HLD of a few thousand lines.
