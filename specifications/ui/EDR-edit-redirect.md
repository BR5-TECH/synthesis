# Edit redirect

**Spec code:** `EDR`
**HLD:** ST-6

## Intent
The author works on a protected branch or a main branch and keeps working there. When the author makes the first change to a file of the code branch (a spec, an OpenSpec change, a source file), this surface asks where the change goes: a **new stream**, an **in-flight stream**, or a **direct write** to the branch. A stream choice sends the edit to the working copy of that stream. The editor tab opens the file from the stream and names the stream in words. The author stays on the active branch and worktree. The same dialog also chooses where the accepted edits of an agent go (per `../core/EDN-edit-destination.md`), with more choices, because such an edit can belong to a task. Tasks and notes are not code-branch files and never ask. Out of scope: the stream storage and the save path (`../core/ERS-edit-redirect-session.md`), and the confirmation of a direct write (`MBW-main-branch-write.md`).

## Functional requirements
1. **EDR-FR-JZVG** The choice dialog shows at the first change of the author in an editing surface when three conditions hold: the file is a file of the code branch, the active branch is a main branch (per `MBW-main-branch-write.md`), and `"get edit redirect"` returns no choice. The change is not applied until the author chooses.
2. **EDR-FR-WXQE** The dialog never shows at a read, at a load, at an autosave, or at a change that the editor makes itself. It never shows for a task, a note or any file under `.synthesis/`, and not on a branch that is not a main branch.
3. **EDR-FR-BKLM** The dialog offers three choices and **Cancel**: **New stream**, **In-flight stream**, and **Write to `<branch>`**, where `<branch>` is the active branch. It names the active branch and says that the author stays on it.
4. **EDR-FR-TOHN** **New stream** shows a name field. It starts with the name of the file without its folder. **Create stream** invokes `"set edit redirect (choice)"` with `{ kind: "new_stream", name }`. The new stream takes the active branch as its base branch and pull request target.
5. **EDR-FR-VCPA** A refusal of **New stream** (per `../core/WKS-work-streams.md` WKS-FR-HRUZ) shows inline in words, keeps the name as typed, and keeps the dialog open.
6. **EDR-FR-LSYD** **In-flight stream** lists the project's live streams from `"list work streams"`, and then the task branches of the open tasks. Each row shows the stream name, its branch, and whether a run holds it. A stream that a run holds can be chosen. A stream whose working copy is gone is not offered.
7. **EDR-FR-GQKW** When the project has no live stream, **In-flight stream** is unavailable and says so in words. Choosing a row invokes `"set edit redirect (choice)"` with `{ kind: "stream", streamId }`.
8. **EDR-FR-MZNT** **Write to `<branch>`** closes the dialog and shows the confirmation of `MBW-main-branch-write.md` MBW-FR-RMCO. After a confirm, the surface invokes `"set edit redirect (choice)"` with `{ kind: "direct" }` and applies the change. After a cancel, no choice is recorded and the file stays unchanged.
9. **EDR-FR-YEHB** **Cancel**, Escape, and a click on the backdrop close the dialog, record no choice, and leave the file unchanged. The next change asks again.
10. **EDR-FR-PUCS** After a stream choice, the surface reloads the file with `"load artifact contents by id"` and the `streamId`. The editing surface then holds the content of the stream's working copy. The change that caused the dialog is not replayed, and focus returns to the editing surface.
11. **EDR-FR-RAFI** While a stream choice holds, the first change of the author in any other code-branch file on a main branch reloads that file from the same stream and shows no dialog. The choice holds until the author chooses again, the stream is removed, or the project closes.
12. **EDR-FR-DNJO** A redirected tab invokes `"save artifact contents"` with its `streamId` on the same schedule as any save (per `EDT-editor.md` EDT-FR-70). It never invokes a save without the `streamId`, and it shows no confirmation of the main branch write.
13. **EDR-FR-XKWB** A redirected tab says in words which stream holds its edit: its label reads `<file name> · on stream <stream name>`, and its accessible name and its tooltip say that edits go to that stream and not to `<branch>`.
14. **EDR-FR-OQTG** A redirected tab carries **Change where edits go**, which invokes `"clear edit redirect"` and opens the choice dialog again. A new choice replaces the earlier one. Redirected tabs of the earlier stream keep their stream until the author closes them.
15. **EDR-FR-HVLA** A tab is identified by its file and its stream. The same file open from the active branch and from a stream is two tabs, and a second open of one of them focuses it (per `TAB-tabs.md` TAB-FR-JBFG).
16. **EDR-FR-SIZE** When the stream of a redirected tab is removed, the tab says so in words, keeps its unsaved text, and writes nothing. The surface learns of the removal from `"edit redirect changed"` and reads `"get edit redirect"` again. The next change of the author shows the choice dialog.
17. **EDR-FR-ZMCU** A choice never changes the active branch or the active worktree. The branch indicators of the shell still name the active branch after the choice.
18. **EDR-FR-KTNE** A stream that a run holds may take redirected edits. The surface shows the stream's run state in the dialog row, and a redirected save does not stop or change the run (per `../core/ERS-edit-redirect-session.md` ERS-FR-LDGX).
19. **EDR-FR-BNWF** The dialog is a floating overlay of the main window and is mutually exclusive with every other (per `SNV-shell-navigation.md` SNV-FR-56). It is modal, takes focus on its first choice, keeps focus inside itself, and returns focus to the editing surface when it closes.
20. **EDR-FR-AGJX** The dialog and the tab label are operable by keyboard alone. The choices, each error, and the stream name of the tab are in the accessible semantics, and an error is announced when it appears.
20. **EDR-FR-VWSD** The dialog opens for a **proposal** from **Change…** and from an accept with no destination (per `PCR-prompt-change-review.md` PCR-FR-KDGK, PCR-FR-FGZQ). It then lists the choices of `"get edit destinations"`, in groups: **Branch of a task**, **With a task, when it starts**, **Stream**, **Another worktree**, **New stream**, and the active branch. A group with no choice does not show.
20. **EDR-FR-SHMJ** In each group the fitting tasks stand first, with the words `fits this edit`. The current destination is selected at first, else the first task that fits. Else, where there is no task, no stream, and no other worktree, **New stream** is selected. In each other case nothing is selected, the focus is on the first row, and the primary action waits for a choice. A group with more than 6 rows has a field that filters them by name.
20. **EDR-FR-VCLY** The primary action names what follows: **Use it** where the dialog came from **Change…**, and **Accept there** where it came from an accept. It invokes `"set prompt change destination"`. A refusal shows inline in words, and the dialog stays open with its choices read again.
20. **EDR-FR-TJPV** For a proposal, a choice of a main branch leads to the confirmation of `MBW-main-branch-write.md` at the accept, and not in the dialog. The choice changes no redirect of typed edits.
21. **EDR-FR-UQDM** The surface logs each dialog shown, each choice and each cancel, with the kind of choice and the stream id, and no file content or path.

## Wireframes
```
┌ Where does this edit go? ─────────────────────────────┐
│ You are on main. You stay on main.                    │
│                                                       │
│ ( ) New stream      Name [ EDT-editor           ]     │
│ ( ) In-flight stream                                  │
│       ● docs-pass        synthesis-work/stream/docs   │
│       ○ ui-polish        a run holds this stream      │
│ ( ) Write to main                                     │
│                                                       │
│                         [ Cancel ]   [ Continue ]     │
└───────────────────────────────────────────────────────┘
```

For the accepted edits of an agent:
```
┌ Where does this edit go? ─────────────────────────────┐
│ 1 edit in HLD.md. You stay on main.                   │
│                                                       │
│ BRANCH OF A TASK                                      │
│ (●) Teach the agent to onboard…       fits this edit  │
│       an agent works on it                            │
│ WITH A TASK, WHEN IT STARTS                           │
│ ( ) Refund in parts                                   │
│ ANOTHER WORKTREE                                      │
│ ( ) synthesis-hld-update              hld-update      │
│ OTHER                                                 │
│ ( ) New stream      Name [ HLD                  ]     │
│ ( ) main, the active branch                           │
│                                                       │
│                         [ Cancel ]  [ Accept there ]  │
└───────────────────────────────────────────────────────┘
```

Layout notes:
- The dialog follows the frame, backdrop and type scale of the other modal windows.
- The row of a stream that a run holds says so in words, not by colour alone.

## UI contract boundary
- **Owned by the UI**: when the dialog shows, its choices and wording, the name field, the reload of a file from a stream, the tab label and its accessible name, the tab identity by file and stream, and the session behavior of the choice on the client.
- **Delegated to backend (abstract)**: `"get edit redirect"`, owned by `../core/ERS-edit-redirect-session.md`.
- **Delegated to backend (abstract)**: `"set edit redirect (choice)"`, owned by `../core/ERS-edit-redirect-session.md`.
- **Delegated to backend (abstract)**: `"get edit destinations"` and `"set prompt change destination"`, owned by `../core/EDN-edit-destination.md`.
- **Delegated to backend (abstract)**: `"clear edit redirect"`, owned by `../core/ERS-edit-redirect-session.md`.
- **Delegated to backend (abstract)**: the event `"edit redirect changed"`, owned by `../core/ERS-edit-redirect-session.md`.
- **Delegated to backend (abstract)**: `"list work streams"`, owned by `../core/WKS-work-streams.md`.
- **Delegated to backend (abstract)**: `"load artifact contents by id"` and `"save artifact contents"` with the optional `streamId`, owned by `../core/PST-project-storage.md` and `../core/ERS-edit-redirect-session.md` ERS-FR-DOWW.

## Non-functional requirements
- The dialog shows within one frame of the first change and holds no state beyond what `"get edit redirect"` returns.
- A redirected tab keeps the same autosave schedule as any tab.
