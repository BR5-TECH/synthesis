# Map issue view

**Spec code:** `MIV`
**HLD:** DL-1

## Intent
The issue view is the large view of one item of the Delivery lens (`MDL-map-delivery-lens.md`). It looks like the issue page of a ticket system such as GitHub, Jira, or Linear: the title and the full rich body in a text column, the properties of the issue in a second column, and the discussion of the issue in a third. The author hides each side column to read, or shows them to change or to discuss. An issue body holds long Markdown, code, Gherkin scenarios, and diagrams, so the view is large enough to read them and renders them as rich text. Every edit of the selected item is available in it, so the architect reads and changes an issue in one place.

## Functional requirements
1. **MIV-FR-SVXH** In the Delivery lens, a click on a card, a group header, or a milestone header (per `DBR-delivery-board.md` DBR-FR-MYVI) selects the item and opens its **issue view**. **Enter** on a focused card or header does the same. This applies to every kind and to milestones, for a `github` source and for a `file` source.
2. **MIV-FR-DYXQ** In the Delivery lens, a card and a header hold no rename field of their own, in place of the in-place rename of `FLO-flow.md` FLO-FR-09. A name is renamed only in the issue view, through **Rename** next to the title (MIV-FR-XMMS).
3. **MIV-FR-TTZU** These open no issue view: a ghost card (per `DBR-delivery-board.md` DBR-FR-WKNI), a selection of more than one item, the activation of a **Blocked** or **Overlap** marker (DBR-FR-ZBVZ), a request to show an item (per `MDL-map-delivery-lens.md` MDL-FR-JIKK, MDL-FR-WTTQ, and MDL-FR-EEDO), and a reference in the review sheet (per `MPV-map-proposal-review.md` MPV-FR-NMYT). A reveal of the thread of an item opens its issue view (per `SMP-specification-map.md` SMP-FR-VCEU).
4. **MIV-FR-HULC** The issue view shows only while its item is the single selection of the canvas. A change of the selection to no item closes it, and so does a drag that starts. A change of the selection to another item closes it, except where the change opens the issue view of that item (MIV-FR-SVXH, MIV-FR-PGEC, MIV-FR-ZQAX, MIV-FR-HIHD). The view then stays open and shows that item.
4. **MIV-FR-HIHD** **Previous item** and **Next item** in the header show the issue view of the item before or after the open item in the **order of the map**, select it, and show it on the canvas. The focus stays on the control. The order of the map is each milestone column in the milestone order (per `FLO-flow.md` FLO-FR-MCFR), then the **No milestone** column. In a column it is the milestone, then each item of the stack from top to bottom (per `DBR-delivery-board.md` DBR-FR-HTCE), with the items of a group directly after the group. An item that the status filter hides and a ghost card are not in the order. An item in a collapsed group is in the order. The control does nothing, and says that it is not available, where no item comes before or after. It keeps the focus.
5. **MIV-FR-YPWK** The header of the issue view has a close control with the tooltip `Close`. The close control and **Escape** close the view. The item stays selected, and the focus moves to its card or header. **Escape** in an open menu of the view closes the menu alone. **Escape** in the discussion column acts on the terms of `DDS-draft-discussion.md` and closes no view.
6. **MIV-FR-SWZY** **Escape** in a field of the issue view acts on that field alone: it cancels a rename, and it leaves the description source. The view stays open.
7. **MIV-FR-BEZE** When the issue view closes, a rename or a description edit that is in progress is committed once.
8. **MIV-FR-HOAE** An issue view that a click or a key opens takes the focus. An issue view that shows again after a lens switch or a tab switch takes no focus.
9. **MIV-FR-RPAU** The open issue view is view state of the Delivery lens (per `SMP-specification-map.md` SMP-FR-RNLH). A lens switch or a tab switch, and a return, shows it again.
10. **MIV-FR-ITSA** The issue view and the review sheet (per `MPV-map-proposal-review.md` MPV-FR-CTTA) never show together. When the review sheet opens, the issue view closes and the item stays selected. Where the proposal is in the thread that the view shows, the Discussion column of the Map shows, with that thread. While the review sheet shows, a click on an item selects it and opens no issue view.
11. **MIV-FR-HGAQ** The issue view is a region of the Map tab, not a floating overlay (per `SNV-shell-navigation.md` SNV-FR-56). It closes no overlay, and no overlay closes it. The remove dialog (per `MDL-map-delivery-lens.md` MDL-FR-XQGD) shows above it.
12. **MIV-FR-HGGS** The issue view shows over the canvas of the Delivery lens, 20px from its top and bottom edges and 24px from its side edges, with no scrim. It is a non-modal dialog. Its accessible name is the address and the name of the item, for example `Issue #41 Card capture`, or `Milestone Beta`.
13. **MIV-FR-POMI** The header shows, from its leading edge: the kind chip (per `DBR-delivery-board.md` DBR-FR-DZSU) or the milestone flag, the tracker tag (per `FLO-flow.md` FLO-FR-ULEM) where the item has one, the properties summary (MIV-FR-CGYO), and the pending mark (per MDL-FR-PUCM). At its trailing edge it shows the claim, retry, or graduate action (per MDL-FR-QEXS and MDL-FR-UKGH), **Previous item** and **Next item**, a divider, the **Properties** toggle, the **Discussion** toggle, the overflow menu **More actions** (MIV-FR-PVSL), and the close control. Each control other than the claim action is an icon with a tooltip and an accessible name.
13. **MIV-FR-CGYO** The **properties summary** is the status dot, the status word, and the name of the milestone that holds the item, for example `backlog, M0`. A part that the item does not have is absent. The header shows it only while the properties column is hidden, and activating it shows the column.
13. **MIV-FR-PVSL** **More actions** opens a menu with **Copy link**, **Show on the map**, and **Remove from the plan…** on the danger tone. **Copy link** shows for an issue of a `github` source, and copies its address on the terms of `NAW-new-artifact.md` NAW-FR-KVFM. **Show on the map** closes the view and centres the item on the canvas. **Remove from the plan…** is the remove of FLO-FR-45 and MDL-FR-XQGD, and it closes nothing where the author cancels.
14. **MIV-FR-THGX** The body of the issue view is a text column, a **properties column**, and a **discussion column**. The text column takes the space that the others leave. Each of the two side columns has its toggle in the header, with `aria-pressed`. The toggles are independent, so each of the four combinations is valid.
14. **MIV-FR-QVSU** The state of the two toggles belongs to the author and not to an item. It is saved per project with the Map view (per `SMP-specification-map.md` SMP-FR-JVCU). Where none is saved, the properties column shows and the discussion column is hidden.
14. **MIV-FR-BYHD** Where the window is 1440px wide or more, the columns stand side by side in the order text, properties, splitter, discussion. The properties column is 296px wide. The discussion column is 360px wide until the author moves the splitter. The splitter moves with the pointer and with the arrow keys, and gives the discussion column 280px to 640px. The text column keeps a width of 320px or more, and the discussion column gives way to it. The map session holds the width.
14. **MIV-FR-IIMQ** Where the window is narrower than 1440px, the two side columns share one column 320px wide, with the properties above the discussion and no splitter. The header of the properties then is a button that expands and collapses them, with `aria-expanded`, and it shows the properties summary. When the author shows the discussion, the properties collapse to that header. When the author hides the discussion, they expand.
14. **MIV-FR-RWHK** Where the view is narrower than 720px, the side column goes below the text column.
14. **MIV-FR-ZXWQ** The discussion column is the discussion column of `DDS-draft-discussion.md` (DDS-FR-KTVW) with the Map threads whose node is the item (per `../core/MPR-map-plan-proposals.md` MPR-FR-MYLA). It shows one tab for each open thread of the item, which reads the start of its first message, the control that begins another discussion of the item, and the resolved disclosure. Where the item has no open thread it shows the opening composer. Each message has the item as its focus (MPR-FR-PMLX), so the column shows no **Focus** chip.
14. **MIV-FR-UQFX** The **Discussion** toggle shows the count of the messages in the open threads of the item beside its icon, and no count at 0. Its accessible name holds the count.
14. **MIV-FR-TIRM** While the issue view shows, the Discussion column of the Map does not render, so no thread shows twice (per `CVP-conversation-presentation.md` CVP-FR-05). When the view closes, the Discussion column shows again as the author left it.
15. **MIV-FR-XMMS** The text column shows, in this order: the name of the item as the title, with **Rename**; the error text of the item (per `DBR-delivery-board.md` DBR-FR-CJSG); the **Description** section; the **Sub-issues** section (MIV-FR-ZQAX); and **Add existing issue** for a container (per MDL-FR-PUKL).
16. **MIV-FR-LENY** The **Description** section renders the description as rich text (MIV-FR-RNVP). Its **Edit** control shows the source in a plain field on the terms of `FLO-flow.md` FLO-FR-13, and **Done** returns to the rich text.
17. **MIV-FR-VHDP** The properties column shows these properties, in this order, each as one row with its name at the leading edge and its value beside it: **Status**, **Assignees**, **Labels**, **Milestone**, **Kind**, **Blocked by**, **References**, **Due**, **Change**, **Footprint**, and **Specs** (per `SDL-specification-delivery-links.md` SDL-FR-KNOP). A property that does not apply to the item or to the source is absent.
18. **MIV-FR-NBHF** **Assignees**, **Labels**, and **Milestone** apply to an issue of a `github` source. **Due** applies to a milestone. **Change** and **Footprint** apply where `FLO-flow.md` offers them for the kind. **Blocked by** applies where the item has a blocker.
19. **MIV-FR-PGEC** **Blocked by** lists each item of the plan that blocks the item, with its kind chip, its address, and its name. Activating one selects that item, shows it on the canvas, and opens its issue view. Each external blocker (per MDL-FR-JPYU) is a `#number title` link that invokes `"open tracker link (url)"` with its URL.
20. **MIV-FR-HHQR** Every edit that `FLO-flow.md` offers on the selected item is available in the issue view, with the same effect: rename, description, kind, due date, draft actions, footprint, references, and remove. The issue view is inert on the terms of the canvas.
21. **MIV-FR-EDKQ** For an issue of a `github` source, the issue view invokes `"read github plan issue (number)"` once when it opens, and once more each time the `updated_at` of the item changes. A milestone and an item of a `file` source invoke nothing.
22. **MIV-FR-DFVC** While the read runs, **Labels**, **Milestone**, and **Sub-issues** show `Loading…`. A newer answer replaces an older one, and an answer for an item that the view no longer shows is discarded.
23. **MIV-FR-BCOP** An answer marked `stale` shows its milestone and its sub-issues, and **Labels** shows `Labels could not be read`. A refusal shows `Could not be read` in **Labels**, **Milestone**, and **Sub-issues**, and logs a warning with the error code.
24. **MIV-FR-HSRA** **Labels** shows each label name as a neutral badge, and **Milestone** shows the milestone title. Each shows `None` where the answer holds none.
25. **MIV-FR-ZQAX** The **Sub-issues** section lists the sub-issues of the answer, with their count in its label. A sub-issue that is an item of the plan shows its kind chip, its address, its name, and its status dot, and activating it opens its issue view as MIV-FR-PGEC does. Another sub-issue is a `#number` link that invokes `"open tracker link (url)"`.
26. **MIV-FR-TZKJ** The **Sub-issues** section is absent for a milestone, for an item of a `file` source, and where the answer holds no sub-issue.
27. **MIV-FR-RNVP** The description renders as the rich view of `DTV-document-text-viewer.md` DTV-FR-SSQI, with headings, nested lists, tables, emphasis, code, quotes, and image placeholders. It runs no script, renders no raw HTML as elements, loads no remote resource, and a link does not navigate.
28. **MIV-FR-DDAF** A fenced code block keeps each line break and indentation, scrolls horizontally in place of a wrap, sits on the sunken ground in the monospace face, and shows its language as a label at its trailing edge.
29. **MIV-FR-ALPJ** The language of a fenced code block is the first word of its info string, with case ignored and a leading `.`, `{`, or `language-` removed. Where `highlight.js` knows that word as a language or an alias, or the extension map of `ESH-editor-source-files.md` names it, the block is highlighted in that language. Otherwise it is plain.
30. **MIV-FR-IVGV** A fenced code block is never put to autodetection.
31. **MIV-FR-EDFS** A fenced code block with the language `gherkin` or `feature` is highlighted as Gherkin, with the same treatments as a Gherkin fence of the editor: structure and step keywords (`EDT-editor.md` EDT-FR-GKWT), `#` and `//` comment lines (EDT-FR-CMLB), and tags, strings, placeholders, and table cells (EDT-FR-PZRE).
32. **MIV-FR-GZTZ** Token colours in a fenced code block are the theme-aware token roles of `ESH-editor-source-files.md` ESH-FR-YNIV. The block text is the same character for character as the source.
33. **MIV-FR-CTJU** A fenced code block with the language `mermaid` shows its diagram, inert and with no controls (per `EDT-editor.md` EDT-FR-LEUI). While the diagram renders it shows its source. A diagram that fails to render shows its source and one error line.
34. **MIV-FR-IHRB** The issue view logs its open, its close, and the change of a toggle, the step to another item, and the outcome of each detail read with its error code. No record holds a title, a body, a name, or a label.

## User stories
- As an architect, I want to open an issue of the plan in a large view, so that I read its full body without a narrow popover.
- As an architect, I want the issue body to show code, Gherkin scenarios, and diagrams as rich content, so that I read the acceptance criteria as the team wrote them.
- As an architect, I want the labels, the milestone, and the sub-issues of an issue beside its body, so that I do not go to GitHub to see them.
- As an architect, I want to change an issue in the same view where I read it.
- As an architect, I want to discuss an issue beside its text, so that I do not lose my place.
- As an architect, I want to hide the columns that I do not use, so that the text has the space.

## Wireframes
```
┌ Delivery lens canvas ─────────────────────────────────────────────────────────────────────────────┐
│ ┌ FTR #41↗                  [Claim and implement]  ˄ ˅ │ [≡] [▢ 2] … ✕ ┐                         │
│ ├────────────────────────────────┬────────────────────────┬┬──────────────────────────┤           │
│ │                                │ PROPERTIES             ││ DISCUSSION     following │           │
│ │  Card capture          Rename  ├────────────────────────┤├──────────────────────────┤           │
│ │                                │ Status      ● backlog  ││ [Ready to start] [New]   │           │
│ │  DESCRIPTION             Edit  │ Assignees   @mira      │├──────────────────────────┤           │
│ │  Capture a card at checkout.   │ Labels      [payments] ││ ┃ Slav 07:20             │           │
│ │                                │ Milestone   Beta       ││ ┃ Is this ready to start?│           │
│ │  ## Acceptance                 │ Kind        [Feature ▾]││                          │           │
│ │  ┌──────────────── gherkin ┐   │ Blocked by  TSK #53    ││ architect 07:21          │           │
│ │  │ Scenario: A valid card  │   │ References  [DOC hld]  ││ Yes. It has no blockers. │           │
│ │  └─────────────────────────┘   │ Specs       PAY ●      ││                          │           │
│ │  SUB-ISSUES 2                  │                        ││ [+ Reply to architect  ➤]│           │
│ └────────────────────────────────┴────────────────────────┴┴──────────────────────────┘           │
└───────────────────────────────────────────────────────────────────────────────────────────────────┘
```
- Layout notes: the view has the canvas ground, a 1px border, the large radius, and the highest shadow. The header is 44px high on the panel ground with a bottom border. The header of each side column has the height and the chrome ground of the discussion header, 16px of side padding, and an eyebrow title. The text column is on the canvas ground, scrolls on its own, and holds its content centred at most 760px wide with its padding. The title takes the size of the first heading of a document with weight 700, and wraps. The properties column is on the panel ground with a 1px border at its leading edge and scrolls on its own. A property row is 32px high or more, with its name 80px wide in the quiet tone at the small UI size. A label and a reference are values with a 1px border, the smallest radius, and the canvas ground. An icon control is 28px high in the quiet tone, and takes the hover ground and the main ink under the pointer. A pressed toggle has the active ground and the main ink. A fenced code block takes the full width of the text column.

## UI contract boundary
- **Owned by the UI**: when the issue view opens and closes, its focus, its layout, the rendering of the description and its fenced code blocks, the resolution of a fence language, the Gherkin and other token colouring, the Mermaid rendering, the two side columns and their toggles, the order of the map, the thread filter of the discussion column, the property rows, the order and discard of detail reads, and every edit control the view holds.
- **Delegated to backend (abstract)**:
  - `"read github plan issue (number)"` — owned by `../core/GDP-github-delivery-plan.md`.
  - `"open tracker link (url)"` — owned by `../core/GDP-github-delivery-plan.md`.

  - `"list map discussions"` and `"open map discussion (map node, body, attachments)"` — owned by `../core/MPR-map-plan-proposals.md`, invoked by the discussion column on the terms of `SMP-specification-map.md` SMP-FR-KHKC.
  - `"load layout preferences"` and `"save layout preferences"` — owned by `../core/PSS-project-settings-storage.md` (PSS-FR-06), for the state of the toggles (MIV-FR-QVSU).

  The edits of the view are those of `MDL-map-delivery-lens.md` and `FLO-flow.md`, and they go through the operations those specs delegate.

## Non-functional requirements
- The issue view opens without a wait for the detail read: the title, the body, and the fields of the plan show at once.
- Highlighting a fenced code block of a few thousand lines does not freeze the view.
- Every control of the issue view is reachable by keyboard. The view does not trap the focus.
