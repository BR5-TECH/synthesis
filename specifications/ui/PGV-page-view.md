# Page view

**Spec code:** `PGV`
**HLD:** WS-4, DC-2

## Intent
The page view shows the rich text of a Markdown file on A4 portrait pages, as a DOCX export of the file looks. An author who prepares a document for export sees where each page ends before the export, and an author who knows a word processor edits in the form that they know. The text stays fully editable, and the view never changes the file. The pages follow the DOCX export (`../core/DXP-document-export.md`) because its margins are a setting of the author; a PDF export has its own margins and breaks at other places. The page view is a close simulation: a word processor sets text with its own rules, so a break can differ from the exported file by a line or more. Out of scope: landscape pages, page headers and footers in the export, the source surface, and every host of the rich surface other than the Editor tab.

## User stories
- As an author, I want to see my document on pages while I write, so that I know how it looks after an export.
- As an author who knows word processors, I want to edit on pages, so that the editor works as I expect.
- As an author, I want a number on each page, so that I know where I am in a long document.

## Wireframes
```
┌──────────────────────────────────────────────────────────────────────────┐
│ B I S ⟨⟩ │ Hx▾ Vx▾ Ax▾ │ • 1. ❝ ◇▾      [☰] [◧] [▤] [Doc|Even|Disc] [💬] │
├──────────────────────────────────────────────────────────────────────────┤
│░░░░░░░░┌────────────────────────────────────────────┐░░░░░░░░░░░░░░░░░░░░│
│░░░░░░░░│                                            │░░░░░░░░░░░░░░░░░░░░│
│░░░░░░░░│     # Onboarding                           │░░░░░░░░░░░░░░░░░░░░│
│░░░░░░░░│     Steps to run before the first          │░░░░░░░░░░░░░░░░░░░░│
│░░░░░░░░│     session. The first line of a           │░░░░░░░░░░░░░░░░░░░░│
│░░░░░░░░│                                            │░░░░░░░░░░░░░░░░░░░░│
│░░░░░░░░│                   1 of 2                   │░░░░░░░░░░░░░░░░░░░░│
│░░░░░░░░└────────────────────────────────────────────┘░░░░░░░░░░░░░░░░░░░░│
│░░░░░░░░┌────────────────────────────────────────────┐░░░░░░░░░░░░░░░░░░░░│
│░░░░░░░░│                                            │░░░░░░░░░░░░░░░░░░░░│
│░░░░░░░░│     paragraph can be on one page and the   │░░░░░░░░░░░░░░░░░░░░│
│░░░░░░░░│     rest of it on the next page.           │░░░░░░░░░░░░░░░░░░░░│
```
- Layout notes: [▤] is the page view toggle, directly after the editing-mode toggle [◧]. The pages stand one below the other on the field, with a band of field between them. The page number stands in the bottom margin, in the centre of the page width.

## UI contract boundary
- **Owned by the UI**: the toggle, the layout of the pages, the break rules, the page numbers, the scale of the page, and the pause while a proposal is pending. The page view introduces no backend operation of its own and changes no byte that a save writes.
- **Delegated to backend (abstract)**:
  - `"load layout preferences"` and `"save layout preferences"` — owned by `../core/PSS-project-settings-storage.md` (PSS-FR-06), for the choice of each file (PGV-FR-WQTB).
  - `"load app preferences"` — owned by `../core/GSS-global-settings-storage.md` (GSS-FR-MGNV), for the margins of a page (PGV-FR-KXSD).

## Functional requirements
1. **PGV-FR-RMHU** The **page view** is a presentation of the WYSIWYG surface of a Markdown file in an Editor tab (per `EDT-editor.md` EDT-FR-17). It shows the document on a sequence of **pages**. With the page view off, the surface shows the one continuous sheet of EDT-FR-63. No other host of the rich surface has a page view.
2. **PGV-FR-JYLC** The action cluster (per `EDT-editor.md` EDT-FR-16) has a **page view toggle** directly after the editing-mode toggle. It is an icon button with a pressed state while the page view is on. Its accessible name and tooltip are "Show pages" while the page view is off and "Hide pages" while it is on. A source file, and a host other than the Editor tab, has no such toggle.
3. **PGV-FR-DNAV** In raw-text mode the toggle is disabled, and its tooltip and accessible description state why: "Pages show in rich text only." The raw-text surface does not change, and a return to WYSIWYG shows the page view again when it is on for the file.
4. **PGV-FR-WQTB** The choice is kept per file, keyed by its project-relative path, in the layout preferences of the project (per `SNV-shell-navigation.md` SNV-FR-08). It is restored when the project opens. A file with no stored choice shows with the page view off. A write that fails logs one `WARN` record and keeps the choice on screen.
5. **PGV-FR-KXSD** A page is A4 portrait with the margins of `docx_margins_mm` in the app preferences (per `../core/DXP-document-export.md` DXP-FR-PGMR). When the margins change in Settings, each open page view uses the new margins with no reload.
6. **PGV-FR-TFGO** The text on a page has the typography of a DOCX export: the font families of DXP-FR-OSRE and the sizes, line heights, and spaces of DXP-FR-ODVI and DXP-FR-RBAQ. The typographic roles of the author (per `OVW-overview.md` OVW-FR-13) do not apply to it. A table and a code block have the full width of the text, as in the export, so an alignment marker (per `EDT-editor.md` EDT-FR-GVJM) does not move them. The colours stay those of the active theme, so the pages are dark in the dark theme.
7. **PGV-FR-BZEI** The page values that the page view and the export both use, that is the page size, the default margins, and the typography, are in one case file that the tests of both sides read.
8. **PGV-FR-HVRC** A page ends where the next line, row, or block does not fit above the bottom margin. The page view then shows the rest of the page empty, the bottom margin, a band of field, and the top margin of the next page. Nothing of the document shows in these areas, also not the bar of a quote or the ground of a code block that continues on the next page.
9. **PGV-FR-UPXM** A paragraph breaks between two lines, with at least two of its lines on each side of the break. A paragraph that cannot break so moves to the next page as a whole. A code block breaks between two lines. This applies also inside a list item and a quote.
10. **PGV-FR-LGZW** A table breaks between two rows. A row moves to the next page as a whole.
11. **PGV-FR-SAQK** A heading stays on the page of the start of the block after it.
12. **PGV-FR-EOJN** A picture, a diagram, and every other block that holds no text lines move to the next page as a whole. A picture or a diagram is scaled down to fit the text width and the usable height of a page (per DXP-FR-HKFT), and it is never larger than its natural size. A diagram always stays on a portrait page, also when **Landscape pages for wide diagrams** is on.
13. **PGV-FR-CTYB** A line, a row, or a block that is taller than a page starts on a new page and continues past the end of it. The next block starts on the next page that is free.
14. **PGV-FR-XDIF** A V1 vertical break (per `EDT-editor.md` EDT-FR-QALB) ends its page: the block after it starts on a new page (per DXP-FR-SEDX). A V1 break at the start or at the end of the document makes no page break (per DXP-FR-RWWA). Each V1 break stays selectable as EDT-FR-XKTS states. V2, V3, and V4 breaks are 10, 6, and 3 body line heights tall (per DXP-FR-YVIV).
15. **PGV-FR-NOMS** Each page shows its **page number** in the centre of its bottom margin: the number of the page and the count of pages, for example "3 of 12". The number is text of the view. It is not selectable, a copy does not carry it, the find panels do not match it, and neither the file nor an export holds it.
16. **PGV-FR-IQWV** An empty document shows one page. The last page is as tall as every other page.
17. **PGV-FR-GAHP** The pages follow each edit, each undo and redo, each reload of the file, and each block that changes its height later, such as a diagram or a picture that finishes its load. They do not move while an input method composes text; they follow when the composition ends.
18. **PGV-FR-YKUE** The text on the pages stays fully editable on the terms of `EDT-editor.md`. The caret, the selection, and the keyboard go from the end of one page to the start of the next page as if no page break were there. An edit that moves the caret to another page keeps the caret in view. A click between two pages puts the caret on the nearest line: the last line of the page above the band of field, or the first line of the page below it.
19. **PGV-FR-ZLDR** The editor zoom level scales the whole page: its size, its margins, its text, its pictures, and its diagrams. A page that is wider than its column is scaled down to the width of the column, less the inset of the sheet, and its line breaks stay. The page view never makes the tab scroll horizontally.
20. **PGV-FR-OCTJ** While the page view shows, the Editor tab shows no page width ruler (per `EPW-editor-page-width.md` EPW-FR-ADPJ), and the page width does not apply.
21. **PGV-FR-MSBX** The frontmatter region (per `EDT-editor.md` EDT-FR-18) stands above the first page and is part of no page.
    - *Why:* an export holds the frontmatter only when the author asks for it.
22. **PGV-FR-FWLQ** While the open file holds a pending proposal (per `EDT-editor.md` EDT-FR-84), the surface shows the continuous sheet. The toggle is disabled and states why: "A proposed change is under review. Decide it to use pages." The choice of the file does not change, and the page view shows again when the proposal closes.
23. **PGV-FR-VHEG** The page view is view state only. A switch on or off, and each layout of the pages, leaves the buffer unchanged (per EDT-FR-66), does not mark the artifact dirty, and adds no undo step. A switch keeps the caret, the selection, and the part of the document that is in view.
24. **PGV-FR-PNKA** When the layout of the pages fails, the document shows with its full text and with no page breaks, and it stays editable. The failure logs one `WARN` record under the `frontend` domain. Each switch of the page view logs one `DEBUG` record. No record holds document text.

## Non-functional requirements
- The pages keep pace with typing on a document of several thousand lines: a layout of the pages runs at most one time for each frame, and it changes nothing when no break moves.
- The start of each page agrees with the DOCX export within a few lines in a word processor that has Arial and Courier New, for a document with no table row taller than half a page. Comment chips take a small space that the export does not have.
