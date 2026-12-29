# Surface document view

**Spec code:** `SDV`
**HLD:** DR-3, DC-2

## Intent
The large, read-only view of a report that an agent showed in a conversation. An author who asks an agent for a report gets a document card (`ASF-agent-surfaces.md` ASF-FR-AQSG), and opens the full text here. The view shows the Markdown on the surface that the Editor and the Document tab use, so a report reads as a document of the project reads: rich text, diagrams, a table of contents, Find, and zoom. The report belongs to the conversation and is no file. The author can make it one: **Save to project** creates a Markdown file from it, and **Export** makes a PDF or a DOCX file. Out of scope: the card (`ASF-agent-surfaces.md`), the record and the write of the file (`../core/AUI-agent-ui-surfaces.md`), the Export dialog (`EXD-export-dialog.md`), editing a report, and comments on a passage of it, which the author gives in the conversation.

## Functional requirements
1. **SDV-FR-JEQZ** The **document view** is a modal surface in the main window that shows one surface document (per `../core/AUI-agent-ui-surfaces.md` AUI-FR-KVWC). It opens from the View button of a document card or from a click on its preview. Its title is the title of the document.
2. **SDV-FR-LXJW** The view and its save dialog are floating overlays of `SNV-shell-navigation.md` SNV-FR-56. The view opens centred at 90% of the window width and 95% of the window height. The author moves it and resizes it as the diagram viewer (per `EDT-editor.md` EDT-FR-KMSI), and it keeps no position and no size.
3. **SDV-FR-LGNV** The view shows the source on the surface of `EDT-editor.md` in read-only mode, in the rich view first. It has the Rich and Source toggle (EDT-FR-17), the table of contents (EDT-FR-LGQA), the frontmatter region (EDT-FR-18), and the zoom of `EZM-editor-zoom.md`. The author can select and copy text.
4. **SDV-FR-LCWQ** The view takes no edit. It has no formatting toolbar, no Save action of the Editor, no dirty indicator, and no Comment affordance.
5. **SDV-FR-JRPK** In the rich view, a `mermaid` fence and a `calm` fence show their diagram, inert, as in a Document tab (per `DTV-document-text-viewer.md` DTV-FR-RYHA).
6. **SDV-FR-CWGF** Find works in the view on the terms of `EFR-editor-find-replace.md` EFR-FR-VSHV. While the view is open, the menu items Find and Zoom act on the view, also over a tab that has none of them, and Find & Replace is disabled. Escape closes an open Find panel first, and then the view.
7. **SDV-FR-SCQM** A web link and a mail link open as EDT-FR-UXYY states, and a fragment scrolls to its heading (EDT-FR-HMJI). A path of a file resolves against the root of the project (EDT-FR-RFCU, EDT-FR-AWFH). Such a link closes the view and opens the file as a click in the Project panel opens it (EDT-FR-GEHE). A link to a file that does not exist leaves the view open (EDT-FR-HYVP).
8. **SDV-FR-JNYV** The view draws an image from a `data:` URI of a raster image type, and an image file of the project through `"read document image (document, destination)"` with no document, so its path is relative to the project root. Each other image shows as the labelled placeholder of `EDT-editor.md` EDT-FR-85, and the view makes no request for it.
9. **SDV-FR-OYRC** The Close control and Escape close the view. Focus then returns to the View button of the card.
10. **SDV-FR-OTNY** Where a host that is a floating overlay itself opened the view, a close of the view by the author opens that host again (per `GPR-gerald-presence.md` GPR-FR-ILUL). A close by another overlay, or by a link of the view, does not.
11. **SDV-FR-MFPS** The title bar has the buttons **Save to project** and **Export…** before the Close control. Both work also when the panel is submitted and when the conversation is resolved.
12. **SDV-FR-SHUN** The **file name of the document** is its title in lower case, with each run of characters that are not letters (with their accents and marks) and not digits as one `-`, with no `-` at its ends, cut to 80 characters, and with `.md`. A title with no letter and no digit gives `document.md`.
13. **SDV-FR-JUWO** **Save to project** opens the **save dialog** in place of the view. The dialog has the **Location** choice of `NFI-new-file.md` NFI-FR-04, with the project root first chosen, a **Name** field that holds the file name of the document, and the buttons **Cancel** and **Save**.
14. **SDV-FR-HXGI** **Save** is disabled while the name is blank or holds a path separator. A name that does not end in `.md` gets `.md` at its end.
15. **SDV-FR-ORCD** **Save** invokes `"save surface document (surface, component, location, name)"` once, after the main branch confirmation where one is needed (per `MBW-main-branch-write.md` MBW-FR-RMCO). Then the dialog closes, and the new file opens and shows in the Project panel as NFI-FR-12 states for a new file.
16. **SDV-FR-XSVC** A save that fails shows the reason in the dialog, with the values that the author gave. A name that is taken says so. Where the main branch confirmation took the place of the dialog, a failure opens the dialog again. A cancel of that confirmation writes nothing and leaves the dialog closed.
17. **SDV-FR-SYSU** **Cancel** and Escape close the save dialog and open the view again.
18. **SDV-FR-SBAF** **Export…** opens the Export dialog of `EXD-export-dialog.md` on this document (EXD-FR-ANGI) in place of the view. When the author closes that dialog, or the export ends in it, the view opens again.
19. **SDV-FR-GKMM** A view that opens again after one of its dialogs shows the same document, in the same mode, at the same scroll position.
20. **SDV-FR-HBNH** The view and the save dialog are dialogs with an accessible name. They keep the focus inside, and every control works from the keyboard. The text region is a focus stop that scrolls with the keyboard.
21. **SDV-FR-LKEN** The view logs under the `frontend` domain: an `INFO` record when it opens, when it closes, and when a document is saved, and a `WARN` record with the typed error when a save fails. A record holds the surface id and no title, name, location, address, or text.

## Wireframes

```
┌─ Test coverage report ───────── [Save to project] [Export…] [✕] ┐
│                                             [☰] [Rich|Source]   │
│  ┌───────────────────────────────────────────────────────────┐  │
│  │ Summary                                                   │  │
│  │ The Factory has 84% of its requirements under test.       │  │
│  │                                                           │  │
│  │   ┌───────┐    ┌───────┐                                  │  │
│  │   │ Tests │───▶│ Gate  │                                  │  │
│  │   └───────┘    └───────┘                                  │  │
│  └───────────────────────────────────────────────────────────┘  │
└─────────────────────────────────────────────────────────────────┘
```

```
┌─ Save to project ──────────────────────────┐
│  Location   [ docs                     ▾ ] │
│  Name       [ test-coverage-report.md    ] │
│                                            │
│                        [Cancel]  [Save]    │
└────────────────────────────────────────────┘
```

- Layout notes: the title takes one line and is cut with an ellipsis before the buttons. The text column has the page width of the Editor, and it is centred.

## UI contract boundary
- **Owned by the UI**: the view, its geometry, its title bar, and its focus; the read-only use of the Editor's surface; the link and the image rules of this host; the file name that the title gives; the save dialog, its values, and its error text; and the order in which the view, its dialogs, and the small window open again.
- **Delegated to backend (abstract)**:
  - `"save surface document (surface, component, location, name)"` — owned by `../core/AUI-agent-ui-surfaces.md` — writes the file (SDV-FR-ORCD).
  - `"search project paths (text, kind, limit)"` — owned by `../core/ASC-artifact-scanning.md` — lists the folders of the **Location** choice.
  - `"get branch write guard (branch, refresh)"` — owned by `../core/GTC-git.md` — decides on the main branch confirmation.
  - `"open artifact by id"` — owned by `../core/PST-project-storage.md` — opens the new file.
  - `"read document image (document, destination)"` — owned by `../core/DIM-document-images.md` — reads an image file that the report names (SDV-FR-JNYV).

## Non-functional requirements
- The view stays usable at the minimum window size the shell supports (≥1280×800).
- A document of 128 KiB opens without a stall that the author can see.
- The view needs no network access.
