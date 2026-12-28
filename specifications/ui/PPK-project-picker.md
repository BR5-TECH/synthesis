# Project picker

**Spec code:** `PPK`
**HLD:** WS-1

## Intent
The pre-project entry surface, shown before any project is open. The only surface that exists before a project window opens. It is also presented as a modal over a project window, so the user can open another project while the open projects stay open. Lets the user reopen a recent project, open one from disk, open one from a Git URL, or create a new one (standalone or co-located). Each recent entry also has a context menu to pin, unpin, or hide it, so that the user can keep the list useful without a trip to Global settings.

## User stories
- As a returning user, I want to reopen a recent project with one click so that I do not have to navigate the filesystem each time.
- As a new user, I want to create a new project either as a standalone Synthesis project or co-located inside an existing code repo, so that I can adopt Synthesis without disrupting my repository layout.
- As a collaborator, I want to open a project directly from a Git URL so that I can join a teammate's project without cloning it manually first.
- As a returning user, I want to pin, unpin, or hide a recent project from the picker so that the list shows the projects I use, in the order I want.

## Wireframes

### Default state (with recent projects)
```
┌──────────────────────────────────────────────────────────────────┐
│  Synthesis                                                       │
│                                                                  │
│  ┌────────────────────────────┐  ┌────────────────────────────┐  │
│  │ Recent projects            │  │ Open                       │  │
│  │                            │  │                            │  │
│  │  ▸ acme-platform           │  │  [ Browse folder... ]      │  │
│  │    ~/dev/acme-platform     │  │                            │  │
│  │    last opened 2d ago      │  │  ── or ──                  │  │
│  │                            │  │                            │  │
│  │  ▸ design-skills           │  │  Open from Git URL         │  │
│  │    ~/dev/design-skills     │  │  ┌──────────────────────┐  │  │
│  │    last opened 5d ago      │  │  │ git@github.com:…     │  │  │
│  │                            │  │  └──────────────────────┘  │  │
│  │  ▸ flow-prototypes         │  │            [ Clone… ]      │  │
│  │    last opened 3w ago      │  │                            │  │
│  │                            │  └────────────────────────────┘  │
│  │                            │                                  │
│  │                            │  ┌────────────────────────────┐  │
│  │                            │  │ Create new project         │  │
│  │                            │  │                            │  │
│  │                            │  │  Mode                      │  │
│  │                            │  │  ( ) Standalone            │  │
│  │                            │  │  ( ) Co-located            │  │
│  │                            │  │                            │  │
│  │                            │  │  Name                      │  │
│  │                            │  │  ┌──────────────────────┐  │  │
│  │                            │  │  │                      │  │  │
│  │                            │  │  └──────────────────────┘  │  │
│  │                            │  │                            │  │
│  │                            │  │  Folder that gets the      │  │
│  │                            │  │  project                   │  │
│  │                            │  │  [ Browse folder... ]      │  │
│  │                            │  │                            │  │
│  │                            │  │           [ Create ]       │  │
│  └────────────────────────────┘  └────────────────────────────┘  │
└──────────────────────────────────────────────────────────────────┘
```

### Empty recent list state
```
┌──────────────────────────────────────────────────────────────────┐
│  Synthesis                                                       │
│                                                                  │
│  ┌────────────────────────────┐  ┌────────────────────────────┐  │
│  │ Recent projects            │  │ Open                       │  │
│  │                            │  │ Create new project         │  │
│  │  No projects yet.          │  │                            │  │
│  │  Open one or create your   │  │ (same panel as above)      │  │
│  │  first project →           │  │                            │  │
│  │                            │  │                            │  │
│  └────────────────────────────┘  └────────────────────────────┘  │
```

### Recent entry context menu
The menu on `design-skills`, opened with a right-click:
```
│  │ Recent projects            │
│  │                            │
│  │  ▸ acme-platform           │
│  │    ~/dev/acme-platform     │
│  │    last opened 2d ago      │
│  │                            │
│  │  ▸ design-skills           │
│  │    ~/dev/d┌─────────────┐  │
│  │    last op│ [i] Pin     │  │
│  │           │ [i] Hide    │  │
│  │  ▸ flow-pr└─────────────┘  │
│  │    last opened 3w ago      │
│  │                            │
│  │  ✗ Could not hide project  │  ← list error (PPK-FR-LJNO)
```

### Error attachment (inline, per failing action)
```
  Open from Git URL
  ┌──────────────────────┐
  │ not-a-url            │
  └──────────────────────┘
            [ Clone… ]
  ✗ Enter a Git URL, such as …          ← inline error, scoped to the action
```

Layout notes for the generator:
- Two-column split: left column hosts the recent list, right column stacks Open and Create new project panels.
- Recent list rows are clickable; each row shows project name, full path, last-opened timestamp.
- A right-click on a row opens its context menu (PPK-FR-SDXU). `[i]` marks a leading icon on each menu entry (per `LCM-library-context-menu.md` LCM-FR-07); the glyphs are illustrative. The menu is a floating overlay: neither the list's scroll region nor the window clips it (PPK-FR-VEID).
- The Name field shows for Standalone only (PPK-FR-05).
- Mode selector is a single radio group (exactly one of Standalone / Co-located).
- Errors render inline directly below the action that produced them; they never replace the panel. A failed context-menu action attaches its error to the recent list (PPK-FR-LJNO).
- Window is the only surface visible — no main shell, no activity bar, no tabs. The Settings child window may be opened over it from the application menu, showing its Global group only, in which case the picker is blocked behind it until it closes (PPK-FR-15). The About panel may be opened over it from the application menu, in which case the picker is blocked behind the panel until it closes (PPK-FR-EWQH).
- The picker window has a fixed outer size, is not user-resizable, and is never presented in OS full-screen.
- The right column is sized to fit its panels (Open, Create new project) at their natural dimensions; it never scrolls horizontally or vertically.
- The left column (Recent projects) absorbs all remaining width within the fixed window. The recent list inside it is the only region in the picker permitted to scroll, and only vertically when the list overflows.
- On every launch, the picker window is positioned at the center of the active display (the display containing the mouse cursor at launch time) before it becomes interactive. The picker window's position is never persisted across launches.

## UI contract boundary
- **Owned by the UI**: layout of the picker, its presentation in its own window and as a modal over a project window (PPK-FR-GMYH, PPK-FR-KRPD, PPK-FR-IHWN), recent project list rendering, the recent entry context menu (its opening routes, placement, keyboard handling, and dismissal), input fields (folder path, Git URL, new-project name, mode selector), client-side validation of input shape, "open" / "create" button enablement, the About panel's blocking of the picker while it is open (PPK-FR-EWQH).
- **Delegated to backend (abstract)**: "list recent projects", "pin recent project", "unpin recent project", "remove recent project", "open project at path", "open project from git url", "create project (mode = standalone | co-located, target path)", "browse for folder", "open project window" (defined by `../core/PWN-project-windows.md` PWN-FR-NAQR). The modal presentation also uses "attach project to window" (PWN-FR-AYTY), and the "resolve project at path", "resolve project from git url", and "resolve new project" operations (PWN-FR-AYTY) through the open project dialog. Stubs may return canned data and accept inputs without side effects during the walking skeleton.

## Functional requirements
1. **PPK-FR-01** The Project picker is the application's startup surface. On every launch the application shows the picker in its own window and restores no project tab. The window is rendered until a project is successfully opened from it, and it shows again when the last project tab closes (`PJT-project-tabs.md` PJT-FR-JSAW).
2. **PPK-FR-02** The picker shows a Recent projects list. A primary click on an entry invokes "open project at path" with that entry. A right-click on an entry does not open the project; it opens the entry's context menu (PPK-FR-SDXU).
3. **PPK-FR-RQZV** When the recent-projects list is empty, the picker shows an empty-state message in place of the list, and the Browse, Git URL, and Create actions stay usable.
4. **PPK-FR-03** The picker provides a "Browse for folder" action that invokes "browse for folder" and then "open project at path".
5. **PPK-FR-04** The picker provides an "Open from Git URL" input with the action **Clone…**. It opens the folder dialog of the system for the folder that gets the clone, and then invokes "open project from git url" with the URL and that folder. A cancelled dialog does nothing.
6. **PPK-FR-05** The picker provides a "Create new project" flow with two creation modes: **Standalone** and **Co-located**. Standalone asks for a name and for the folder that gets the project, and shows the path of the new folder. Co-located asks for the folder alone, because the project has the name of that folder (per `../core/PST-project-storage.md` PST-FR-GJTW).
6. **PPK-FR-BNXD** A clone or a new project is made only after the choice of where it opens. So where the open project dialog shows (`PJT-project-tabs.md` PJT-FR-GASB), it shows first, and **Cancel** makes nothing. While the project is made, the picker says what it makes, takes no other action, and does not close as a modal.
7. **PPK-FR-06** When the user successfully opens or creates a project in the picker window, the picker invokes "open project window" with the path of that project, that window closes, and the project window of the project is shown (per `OVW-overview.md` OVW-FR-02 / OVW-FR-04 / OVW-FR-05). No open project dialog shows, because no project tab exists. In the modal presentation, PPK-FR-GMYH applies.
8. **PPK-FR-07** When an open or create operation fails, the picker remains visible and renders an error message attached to the action that failed; no main window is shown.
8. **PPK-FR-RENV** The Open card has the entry to remote environments of `RNU-remote-environments-ui.md` RNU-FR-ENTR, and recent projects follow RNU-FR-RCNT.
9. **PPK-FR-08** Inputs are validated client-side for shape (non-empty path; an `https`, `http`, or `ssh` URL, or `user@host:path`) before the corresponding backend operation is invoked.
10. **PPK-FR-09** The Project picker window has fixed outer dimensions and is not user-resizable (no drag-to-resize, no maximize, no OS full-screen). It never joins a native tab group.
11. **PPK-FR-10** The right column (Open panel + Create new project panel) is sized to fit its content at natural dimensions and renders no scrollbars — neither vertical nor horizontal — at any window state. Only the reason of the last action shows. It takes three lines at most, and its tooltip has the whole text. No control becomes smaller for it.
12. **PPK-FR-11** The left column (Recent projects) occupies all width that the fixed window leaves after the right column; when the recent list contains more entries than fit the available height, the list scrolls vertically within the left column. No other region of the picker scrolls.
10. **PPK-FR-WCMN** The picker window chrome — the fixed size, the blocked resize and maximize, the exit from OS full-screen (PPK-FR-09), and the centring (PPK-FR-12) — applies only to the window that shows the picker. The centring moves that window and no other. The modal presentation applies no chrome (PPK-FR-GMYH).
10. **PPK-FR-TBNQ** While the picker shows in its own window, not in OS full-screen, each size change to a size other than the fixed size (PPK-FR-09) makes the picker apply the fixed size and the centring (PPK-FR-12) again. After 3 such corrections in a row, it stops and logs a warning. A size change to the fixed size resets the count.
   - *Why:* At the end of a full-screen exit, macOS can restore the earlier window frame after the picker has set its size.
13. **PPK-FR-12** Each time the Project picker window is shown — at application launch, and when the last project tab closes — it is positioned at the center of the active display (the display containing the mouse cursor) before it becomes interactive. The picker window's prior position is not persisted and not restored; the centering computation is performed fresh each time.
14. **PPK-FR-13** The recent list reflects the ordering and pruning of "list recent projects": pinned entries appear first, and entries whose project no longer exists are not shown (unpinned) or shown flagged as missing (pinned). The picker pins, unpins, and hides single entries through the entry context menu (PPK-FR-SDXU). Clearing the whole list is available in Global settings only (`GLS-global-settings.md` GLS-FR-07).
15. **PPK-FR-SDXU** Every recent entry opens a context menu on a right-click, and on the context-menu key or Shift+F10 while the entry has focus. A pinned entry and a pinned entry flagged as missing have the same menu.
16. **PPK-FR-MHJD** The context menu holds exactly two entries in this order: the pin action, then **Hide**. The pin action is **Pin** on an unpinned entry and **Unpin** on a pinned entry. Each entry has a leading icon (per `LCM-library-context-menu.md` LCM-FR-07) and an accessible name equal to its label.
17. **PPK-FR-YNME** **Pin** invokes "pin recent project" and **Unpin** invokes "unpin recent project" with the entry's path. When the operation succeeds, the menu closes and the picker reloads the list with "list recent projects", so that the list shows pinned entries first and then the most recent first.
18. **PPK-FR-MQVU** **Hide** invokes "remove recent project" with the entry's path, without a confirmation and without undo. When the operation succeeds, the menu closes and the picker reloads the list with "list recent projects". The project stays on disk. A hidden pinned entry returns unpinned, and only when the project is opened or created again.
   - *Why:* Hide removes the entry from the shared recent list, so it also leaves the project switcher and Global settings; the picker keeps no hidden flag of its own.
19. **PPK-FR-QTWG** When **Hide** removes the last entry, the picker shows the empty state of PPK-FR-RQZV.
20. **PPK-FR-LJNO** When a Pin, Unpin, or Hide operation fails, or the reload after it fails, the menu closes, the shown list stays unchanged, and the picker shows an error message attached to the recent list. The next successful Pin, Unpin, or Hide removes the message.
21. **PPK-FR-FINT** The context menu has the role `menu` and each entry has the role `menuitem`. When the menu opens, focus moves to its first entry. The Up and Down arrow keys move focus between the entries and wrap at the ends. Enter chooses the focused entry.
22. **PPK-FR-VFDK** One context menu at most is open. It closes on a choice, on Escape, on a click outside it, or when the recent list scrolls. After Escape, Pin, or Unpin, focus returns to the entry that opened the menu. After Hide, focus moves to the first entry of the list, or to the recent list when it is empty.
23. **PPK-FR-VEID** The context menu is a floating overlay that neither the recent list's scroll region nor the window clips. A pointer opening places it at the pointer; a keyboard opening places it at the focused entry. Near a window edge it flips or shifts to stay fully inside the window. It adds no scrollbar to any picker region (PPK-FR-10, PPK-FR-11).
24. **PPK-FR-14** The user-global full-screen preference (`../core/GSS-global-settings-storage.md` GSS-FR-19) governs the main window only. The picker neither reads nor writes it and is presented as a normal fixed-size window whatever its value; the preference is applied when the main window mounts (`SNV-shell-navigation.md` SNV-FR-39 / SNV-FR-40), and a main window that left full-screen to show the picker leaves the stored value set (`SNV-shell-navigation.md` SNV-FR-27).
25. **PPK-FR-15** While the picker is the only window, the application menu offers **Settings**, the only route to settings here (per `SWN-settings-windows.md` SWN-FR-15). The window shows its Global group only (SWN-FR-16). It opens application-modal to the picker, centred on its display (SWN-FR-02, SWN-FR-04). The picker renders behind it, takes no interaction, and is unchanged when it closes.
   - *Why:* The Project group is absent rather than disabled because no project is open.
26. **PPK-FR-EWQH** While the picker is the only window, the application menu also offers **About** (per `ABT-about-panel.md` ABT-FR-KMVD), in the position `SNV-shell-navigation.md` SNV-FR-23 gives it. The About panel opens modal over the picker and blocks it. The picker renders behind it, takes no interaction, and is unchanged after it (per `ABT-about-panel.md` ABT-FR-QZHW, ABT-FR-ZEJM).
26. **PPK-FR-ZVRY** While the picker is the only window, the application menu also offers the **Help** menu with **Diagnostics…**. The Diagnostics panel opens modal over the picker, blocks it, and leaves it unchanged (per `DGN-diagnostics.md` DGN-FR-LJMU, DGN-FR-VFQL).
27. **PPK-FR-DYKZ** The picker header shows the application mark followed by the name "Synthesis". The mark is the same image as the top chrome's app brand (per `SNV-shell-navigation.md` SNV-FR-EZQB).
28. **PPK-FR-GMYH** The Project picker is also presented as a **modal over a project window**, from Open Another Project… and from New Tab (`PJT-project-tabs.md` PJT-FR-IOEV). The modal reuses the picker implementation: the same recent list, Open, and Create panels, and the same actions. No second picker exists. Every open project tab stays open. The modal is a floating overlay (`SNV-shell-navigation.md` SNV-FR-56).
29. **PPK-FR-KRPD** In the modal of Open Another Project…, an open goes on as `PJT-project-tabs.md` PJT-FR-GASB and PJT-FR-RMBR state. In the modal of New Tab, the project opens in a new tab (PJT-FR-NWTD). Then the modal closes. A failure shows the inline error of PPK-FR-07 and the modal stays open. Cancel in the dialog returns to the modal.
30. **PPK-FR-IHWN** The user dismisses the modal with the close control or Escape. Dismissal changes nothing: no project opens, closes, or changes, and the project window is as it was. Focus returns to the control that opened the modal. The modal has `role="dialog"` and an accessible name "Project picker".

## Non-functional requirements
- The recent project list is local-only in v1 (no cross-machine sync).
- The picker renders and accepts input without requiring network connectivity.
