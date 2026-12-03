# Diagnostics

**Spec code:** `DGN`

## Intent
The Diagnostics panel shows what the application can find out about its own state on this machine, in a form the user can read and copy. The user opens it from the Help menu when a feature does not work as expected, for example when terminals do not survive a quit, and copies the report into a bug report. It replaces commands that the user would otherwise type in a shell. The report holds no sensitive data, so the user can share it as it is. Out of scope: fixes of the problems that the checks find, and any check that changes state.

## Functional requirements
1. **DGN-FR-LJMU** The application menu holds a **Help** menu, after every other menu, whenever the application runs: in the Project picker and in the main window. The Help menu holds the entry **Diagnostics…**. On macOS, it is the Help menu of the application. Activating the entry opens the Diagnostics panel in the window that shows.
2. **DGN-FR-VFQL** The Diagnostics panel is a centred modal overlay inside the window that opened it, on the terms of `ABT-about-panel.md` ABT-FR-QZHW. In the main window, it is a floating overlay of `SNV-shell-navigation.md` SNV-FR-56. Over the Project picker, it blocks the picker and leaves it unchanged.
3. **DGN-FR-PDEX** Activating **Diagnostics…** while the panel is open opens no second panel. While the Settings window is open, the entry has no effect (per `SWN-settings-windows.md` SWN-FR-02).
4. **DGN-FR-ENCK** When the panel opens, it calls `"run diagnostics"` and shows "Running checks…" until the call ends.
5. **DGN-FR-IELK** The panel shows each section of the result in the order that the result gives, with its title and its rows. A row shows its label, its value, and its status. The status shows as a word and an icon: **OK**, **Warning**, **Failed**, or **Info**. No status depends on colour alone.
6. **DGN-FR-ASPI** A failed call shows "The checks could not run." and a **Retry** button that calls `"run diagnostics"` again. The panel emits a `WARN` record for the failure.
7. **DGN-FR-SZXO** **Run again** calls `"run diagnostics"` again and replaces the sections with the new result. While a call runs, **Run again** and **Copy report** are disabled.
8. **DGN-FR-GVHN** **Copy report** writes a plain-text report to the clipboard: the line `Synthesis diagnostics`, the time of the run in UTC, and then each section title with one line `label: value [status]` for each row. The report holds nothing that the panel does not show.
9. **DGN-FR-HSZD** A copy that succeeds shows the Info toast "Report copied.", and a copy that fails shows the Error toast "The report could not be copied." (per `NTF-notifications.md` NTF-FR-TSRL). The panel emits a `DEBUG` or `WARN` record with the number of rows and no value.
10. **DGN-FR-NYER** The panel has a visible **Close** control. The control and Escape close the panel. Focus goes into the panel when it opens, stays inside it, and goes back on close, on the terms of `ABT-about-panel.md` ABT-FR-HYFE.
11. **DGN-FR-ZDPN** The panel has the role of a modal dialog with the accessible name **Diagnostics**. Each row has the accessible name `label, value, status`.
12. **DGN-FR-WGRD** The panel closes when the window it overlays is replaced, on the terms of `ABT-about-panel.md` ABT-FR-LBNA. It keeps no result after it closes.

## User stories
- As a user whose terminals end when Synthesis quits, I want to see why in the application, so that I do not have to type shell commands.
- As a user who reports a bug, I want to copy a report that holds no secret and no project name, so that I can share it as it is.

## Wireframes
```
┌───────────────────────────────────────────────────────────┐
│ Diagnostics                                          [ ✕ ] │
│                                                           │
│ Application                                               │
│   Version                0.1.0                 ✓ OK       │
│   Bundle                 yes                   ✓ OK       │
│ Terminals                                                 │
│   tmux                   ~/bin/tmux 3.5a       ✓ OK       │
│   Launch agent status    requires_approval     ⚠ Warning  │
│   Server from agent      no                    ⚠ Warning  │
│ Logs                                                      │
│   Records held           1834                  ⓘ Info     │
│                                                           │
│                          [ Run again ]  [ Copy report ]   │
└───────────────────────────────────────────────────────────┘
```
Layout notes:
- The panel uses the wide modal layout. Its body scrolls, and its action row stays visible.
- Values use the Source code typographic role (per `OVW-overview.md` OVW-FR-13).

## UI contract boundary
- **Owned by the UI**: the Help menu entry's relay to the window, the panel, its loading, failure and result states, the status words and icons, the plain-text report and the clipboard write, the toasts, and focus and keyboard handling.
- **Delegated to backend (abstract)**:
  - `"run diagnostics"` — the sections and rows of the checks. Owned by `../core/DGC-diagnostics-checks.md`.

## Non-functional requirements
- The panel shows its result within 6 seconds of the call, because each check has a time limit of 5 seconds and the checks run at the same time.
- The panel needs no network connectivity.
