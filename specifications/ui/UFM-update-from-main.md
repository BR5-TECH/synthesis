# Update from main

**Spec code:** `UFM`
**HLD:** ST-5

## Intent
A feature branch falls behind the default branch of the remote while the author works on it. The local default branch is not a reliable base, because nothing moves it. This surface shows in the top chrome how many commits the remote default branch holds that the active branch lacks, and it starts the update that brings them in, by a merge or by a rebase. Git settles what it can, and a pull run reconciles a conflict (`../core/GRB-graduation-rebase.md`). A quiet background refresh keeps the count current. The worktree selector shows the same count on its rows and starts the same update for any worktree (`WTS-worktree-selector.md`). In this spec, `<default>` is the name of the default branch, for example `main`, and `<default ref>` is its remote-tracking ref, for example `origin/main`. Every label uses the real name. Out of scope: a fast-forward of the local default branch, an update of a branch that no worktree holds, an update of a work stream (`WSS-work-stream-selector.md` owns it), a force push, and an update that the author did not start.

## Functional requirements
1. **UFM-FR-FPQD** The **Update from main** control is a top-chrome control immediately after the pull control of `WTS-worktree-selector.md` WTS-FR-29 and before the **Push** control (per `SNV-shell-navigation.md` SNV-FR-32).
2. **UFM-FR-QCSR** The control is present only while the active worktree's entry carries a `default_gap` whose `behind` is above zero, or while an update run of UFM-FR-HQAM holds the active branch. At all other times the control is absent and takes no space.
3. **UFM-FR-LKPW** The label of the control is an icon of material arriving and the text `<default> +N`, where N is `behind`. Its tooltip and its accessible name read `<default ref> has N commits that <branch> does not have. Update from <default>…`.
4. **UFM-FR-KEDX** The count is the label of the control, not a badge (per `NTF-notifications.md` NTF-FR-22). The control shows no other count, no alarm colour, and no motion.
5. **UFM-FR-HKPL** The control reads its count from `"get active worktree"`. It reads again on `"worktree context changed"`, on `"branches changed"`, and when a transfer ends (per `GIT-git.md` GIT-FR-QMYB).
6. **UFM-FR-VOAM** Activating the control opens the **update from main window** for the active worktree. The window closes any other open overlay, the worktree selector's dropdown included (per `SNV-shell-navigation.md` SNV-FR-56).
7. **UFM-FR-ZTWU** While any transfer runs, the control is not activatable. While the transfer is an update of the active worktree, the control shows a busy state in its own footprint.
8. **UFM-FR-HQAM** While a pull run whose source is `default_branch` (per `../core/GRD-graduation.md` GRD-FR-PLSB) is live for the active branch, the control reads `Updating from <default>…`. Activating it opens that run in the Runs panel.
9. **UFM-FR-QNZL** The update from main window is a floating overlay of the main window, mutually exclusive with every other (per `SNV-shell-navigation.md` SNV-FR-56). Escape and its close control dismiss it. It is opened for one worktree: from the control, or from a row of the worktree selector (per `WTS-worktree-selector.md` WTS-FR-HHRF).
10. **UFM-FR-QQEU** On open, the window invokes `"refresh worktrees and branches"` and then `"get default branch update (worktree path)"` for its worktree. It shows a busy state until both return, and no action is available while it is busy.
11. **UFM-FR-YNZO** A refresh whose remote leg was skipped or failed does not stop the window. The window reads the local refs and says in one line that the remote was not reached and that the commits are as of the last fetch.
12. **UFM-FR-CPLG** The window's title is `Update <branch> from <default>`. It names `<default ref>` and its short tip, the number of commits the branch lacks, and the number of commits the branch holds that `<default ref>` lacks.
13. **UFM-FR-MUKI** The window lists the commits the branch lacks that the read returns, newest first, each with its short id, its first line, and its author, and it states the number of the rest. The list scrolls vertically inside the window.
14. **UFM-FR-NOJN** The window offers **Merge `<default>` into branch**, **Rebase branch onto `<default>`**, and **Cancel**. **Cancel** closes the window and invokes nothing. A read with `behind` zero says that the branch is up to date and offers **Close** alone.
15. **UFM-FR-MSYC** **Rebase** is available only while `rebase_allowed` of the read is true. Otherwise it is disabled, and a line in the window's body says that a rebase would rewrite commits that are already on the remote, and that Merge keeps them. That line is the accessible description of **Rebase**.
16. **UFM-FR-RODI** The initial focus is on **Merge** when the branch has an upstream, and on **Rebase** when the branch has no upstream and **Rebase** is available.
17. **UFM-FR-TSTV** **Merge** and **Rebase** invoke `"update from default branch (worktree path, strategy, local tip, default tip)"` with the tips the window shows, as one transfer of `GIT-git.md` GIT-FR-QMYB, and close the window.
18. **UFM-FR-TJBK** The outcome of an update shows as the toast of `NTF-notifications.md` NTF-FR-UPZA, and no surface shows a note of its own (NTF-FR-TSRL). The output lines and the terminal status of the update go into the push/pull output area of the Git panel.
19. **UFM-FR-XZUK** An update never drives the worktree-switch transition of `OVW-overview.md` OVW-FR-12. It flushes nothing, closes no tab, and changes no active worktree. A file it rewrites reaches an open Editor tab as an external change (per `EXC-editor-external-change.md`).
20. **UFM-FR-HLFN** The main window invokes `"refresh worktrees and branches"` in the background when a project opens, when it takes focus and the last refresh of the project by any route is at least five minutes old, and every five minutes while it keeps focus.
    - *Why:* The count is only as current as the last fetch, and the author must not need to press the pull control to learn that the remote default branch moved.
20. **UFM-FR-KWDJ** Each background refresh also invokes `"watch run pull requests"`, which reads the pull request state of the project's streams (per `../core/RPR-run-pull-request.md` RPR-FR-ONCM). The two calls are independent: a failure of one changes nothing of the other.
    - *Why:* A stream whose pull request merged on GitHub must leave the application also where the project has no polling interval.
21. **UFM-FR-VPTY** A background refresh does not start while a transfer runs, while a refresh of any route runs, or while the content root is not in a Git repository. A background refresh is not a transfer, and it makes no control unavailable.
22. **UFM-FR-TNPI** A background refresh shows no toast, writes no line into the Git panel's output area, and opens no token picker, whatever its remote leg did. The UI logs its outcome.
23. **UFM-FR-IQFI** The five-minute interval is a constant of the UI and no setting. A project switch, a project close, and the loss of focus stop the interval timer of the project that was open.

## User stories
- As an author on a feature branch, I want to see in the chrome that the remote main moved on so that I do not find out at review time.
- As an author, I want one click to bring main into my branch, with a merge or a rebase, so that I do not drop to a terminal.
- As an author whose branch conflicts with main, I want an agent to reconcile the conflict in a run I can watch so that the update never leaves me with a half-merged checkout.
- As an author who already pushed the branch, I want the app to stop me from a rebase that I could not push so that my remote branch stays valid.

## Wireframes

### Top chrome while the branch is behind
```
┌────────────────────────────────────────────────────────────────────────────────────────┐
│ ◈ Synthesis  [ acme ▾ ] [ ⑂ feature/editor-scroll ▾ ] ⤓ [ ⇣ main +12 ] [ Push ] [ ≡ ▾ ] │
└────────────────────────────────────────────────────────────────────────────────────────┘
                                                         update from main
```

### Update from main window
```
┌ Update feature/editor-scroll from main ─────────────────── ✕ ┐
│ origin/main at a1b2c3d                                       │
│ 12 commits to bring in · your branch holds 3 of its own      │
│ ┌──────────────────────────────────────────────────────────┐ │
│ │ 9f3e2d1  Copy from the rich editor keeps formatting  ann │ │
│ │ 4c1b7a0  Stable test for the plan issue read tools   bob │ │
│ │ …                                                        │ │
│ │ and 2 more                                               │ │
│ └──────────────────────────────────────────────────────────┘ │
│                                                              │
│  [ Merge main into branch ]  [ Rebase branch onto main ]     │
│   ⓘ A rebase would rewrite commits that are already on       │
│     the remote. Merge keeps them.                            │
│                                                 [ Cancel ]   │
└──────────────────────────────────────────────────────────────┘
```

Layout notes for the generator:
- The control has the chrome's control height. Its width follows its label, and its busy state stays inside that width.
- The window is a centered modal overlay with a fixed width, like the merge-or-rebase dialog of `GIT-git.md` GIT-FR-MRBQ. Its commit list has a bounded height.

## UI contract boundary
- **Owned by the UI**: the chrome control, its presence rule, its label, tooltip, busy and updating states; the update from main window, its busy state, its commit list, the availability of its actions and its initial focus; the toasts of the outcomes; the background refresh schedule and its five-minute constant; and the mutual exclusion with the other overlays. The UI does not count commits, does not decide whether a rebase rewrites published commits, does not contact a remote, and performs no Git operation itself.
- **Delegated to backend (abstract)**:
  - `"get active worktree"` — the active worktree and its `default_gap`. Owned by `../core/WTC-worktree-context.md`.
  - `"refresh worktrees and branches"` — the background refresh and the refresh when the window opens. Owned by `../core/WTC-worktree-context.md`.
  - `"watch run pull requests"` — the read of the pull request states with each background refresh. Owned by `../core/AWK-assisted-work.md`.
  - `"get default branch update (worktree path)"` — the window's content. Owned by `../core/GTC-git.md`.
  - `"update from default branch (worktree path, strategy, local tip, default tip)"` — the update. Owned by `../core/GTC-git.md`.
  - The events `"worktree context changed"` and `"branches changed"` — owned by `../core/WTC-worktree-context.md`.

## Non-functional requirements
- The control and the window read local refs alone. The background refresh and the refresh when the window opens are the only network acts of this surface.
- The UI logs the start and the outcome of every update and every background refresh, and logs no commit message and no path.
