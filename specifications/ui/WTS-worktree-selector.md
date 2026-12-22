# Worktree selector

**Spec code:** `WTS`
**HLD:** WS-2, ST-5

## Intent
Top-chrome control that makes Git worktrees and branches a first-class dimension of the workspace, sitting beside the project switcher (`SNV-shell-navigation.md` SNV-FR-17) and answering "which checkout am I working in?". A project is a logical boundary — one repository — and inside it the author moves between several worktrees that are, on disk, separate folders. This control is where that movement happens: it lists the repository's worktrees first, then — while the repository's own checkout is the active one — the branches that have none, filters what it shows from a search field at the top, and switches the whole window onto the selection so the Project panel, the Commits panel, and every Git surface read from the checkout the author actually means. What it lists is read from disk, which goes stale the moment a colleague pushes a branch, so a pull control beside it brings the list back into agreement with the remote on demand, and brings the active branch and its files up to the branch they track. Each row also says how far its branch stands behind the remote default branch, and a worktree row that stands behind offers the update from main of `UFM-update-from-main.md` for that worktree, active or not. Changing which branch is checked out is an operation on the repository's own checkout: inside a linked worktree the control moves between worktrees and creates new ones, and offers no branch to check out at all. A new worktree created from a layer of a GitHub stack is the next layer of that stack, so the New worktree dialog starts its new branch at the commit of the stack top and puts it on top of the stack, from any layer that has an open pull request. It refuses to stack a branch on a layer that has no open pull request. A linked worktree can be removed outside the application, so this surface detects that and offers the way back to the primary worktree. Out of scope: the New stream dialog (`WSS-work-stream-selector.md` WSS-FR-XZRO) and the graduation start dialog (`GSD-graduation-start-dialog.md` GSD-FR-QGTC) add no branch to a stack; this surface removes no worktree, deletes no branch, and rewrites no history; and it does not choose the comparison target the Commits panel diffs against (`CHG-changes.md` CHG-FR-05), which is a separate, independent choice.

## User stories
- As a user juggling two branches in parallel checkouts, I want to move between them from the app chrome so that I do not close the project and reopen a different folder.
- As a user, I want worktrees listed above plain branches so that the checkouts I already have on disk are the fast path.
- As a user with many branches, I want to type a fragment and see only matching entries so that I do not scroll a long list.
- As a user starting new work, I want to create a worktree for a branch from the same control, with a sensible folder proposed for me, so that I do not drop to a terminal.
- As a user, I want switching to write my pending edits and clear the workspace so that I never carry a stale tab from one checkout into another.
- As a user working inside a linked worktree, I want the control to offer me no branches at all so that I cannot move that checkout off the branch it exists to hold.
- As a user whose colleague just pushed, I want one click beside the selector to bring my branch, its files, and the branch list up to date so that I do not drop to a terminal.
- As a user whose branch and its remote both moved, I want to choose between a merge and a rebase so that the pull never decides how my history looks.
- As a user with several feature worktrees, I want each row to show how far its branch stands behind main, and to update any of them from the row, so that I do not switch worktrees to keep each one current.
- As a user working on a plane, I want that click to still re-read what is on my disk and tell me plainly that the remote half could not run, rather than failing outright.

## Wireframes

### Resting state in the top chrome
```
┌──────────────────────────────────────────────────────────────────────────┐
│ ◈ Synthesis  [ acme-platform ▾ ] [ ⑂ feature/new-window ▾ ] ⤓  ⌕ search … │
└──────────────────────────────────────────────────────────────────────────┘
                  project switcher    worktree selector       pull
```

### Pull that brought commits
```
┌──────────────────────────────────────────────────────────────────────────┐
│ ◈ Synthesis  [ acme-platform ▾ ] [ ⑂ feature/new-window ▾ ] ⤓  ⌕ search … │
├──────────────────────────────────────────────────────────────────────────┤
│                                   ┌────────────────────────────────────┐ │
│                                   │ (i) Info   Branch pulled         ✕ │ │
│                                   │ Pulled 3 commits into main.        │ │
│                                   └────────────────────────────────────┘ │
└──────────────────────────────────────────────────────────────────────────┘
```

### Dropdown
```
        ┌──────────────────────────────────────────────────┐
        │ ┌──────────────────────────────────────────────┐ │
        │ │ ⌕ filter worktrees and branches              │ │
        │ └──────────────────────────────────────────────┘ │
        │ Worktrees                                        │
        │  ● feature/new-window        main +12  current   │
        │    ~/dev/acme-platform     [ Update from main ]  │
        │  ○ main                                          │
        │    ~/dev/acme-platform-main                      │
        │  ○ feature/billing           main +3             │
        │    ~/dev/acme-platform-bil [ Update from main ]  │
        │  ○ detached at 4f2a10c                           │
        │    ~/dev/acme-platform-spike                     │
        │  ○ release/2.1                         missing   │
        │    ~/dev/acme-platform-release                   │
        │ Branches                                         │
        │  ⑂ fix/editor-scroll         main +40            │
        │  ⑂ chore/deps                                    │
        │  ⑂ origin/experiment                    remote   │
        ├──────────────────────────────────────────────────┤
        │ + New worktree…                                  │
        └──────────────────────────────────────────────────┘
```

### Dropdown inside a linked worktree
```
        ┌──────────────────────────────────────────────────┐
        │ ┌──────────────────────────────────────────────┐ │
        │ │ ⌕ filter worktrees                           │ │
        │ └──────────────────────────────────────────────┘ │
        │ Worktrees                                        │
        │  ● main                                current   │
        │    ~/dev/acme-platform-main                      │
        │  ○ feature/new-window                            │
        │    ~/dev/acme-platform                           │
        ├──────────────────────────────────────────────────┤
        │ + New worktree…                                  │
        └──────────────────────────────────────────────────┘
```

### Selecting a branch (inline two-way choice)
```
        │ Branches                                         │
        │  ⑂ fix/editor-scroll                             │
        │  ┌────────────────────────────────────────────┐  │
        │  │ [ Check out here ]   [ New worktree… ]     │  │
        │  └────────────────────────────────────────────┘  │
        │  ⑂ chore/deps                                    │
```

### New worktree dialog
```
┌ New worktree ────────────────────────────────┐
│ Branch                                       │
│ ┌──────────────────────────────────────────┐ │
│ │ feature/proj-12345/editor-scroll         │ │
│ └──────────────────────────────────────────┘ │
│ Location                        [ Browse… ] │
│ ┌──────────────────────────────────────────┐ │
│ │ ~/dev/acme-platform-editor-scroll        │ │
│ └──────────────────────────────────────────┘ │
│ ✗ a folder already exists at that location   │
│                     [ Cancel ]  [ Create ]   │
└──────────────────────────────────────────────┘
```

New worktree dialog on a layer of a stack that has no open pull request:
```
┌ New worktree ────────────────────────────────┐
│ Branch                                       │
│ ┌──────────────────────────────────────────┐ │
│ │ feature/editor-scroll-tests              │ │
│ └──────────────────────────────────────────┘ │
│ Location                        [ Browse… ] │
│ ┌──────────────────────────────────────────┐ │
│ │ ~/dev/acme-platform-editor-scroll-tests  │ │
│ └──────────────────────────────────────────┘ │
│ ⓘ feature/editor-scroll is in a stack and    │
│   has no open pull request. Create the       │
│   worktree from a branch that is not in a    │
│   stack, for example main.                   │
│                     [ Cancel ]  [ Create ]   │
└──────────────────────────────────────────────┘
```

Layout notes for the generator:
- The control sits in the top chrome immediately after the project switcher; the pull control follows it, then the **Push** control (`GIT-git.md` GIT-FR-XXLE), then the work stream selector, and the universal search bar follows those. They occupy the leading cluster in that fixed order.
- The pull control is an icon-only button sized to the chrome's control height, reading as a sibling of the selector rather than as part of it — it is outside the selector's activation area, so pressing it never opens the dropdown.
- Its icon depicts material arriving from elsewhere — a downward arrow into a line, tray, or cloud — rather than the circular arrows of a generic reload, because what it does is reach the remote and bring back what is there (WTS-FR-37).
- The pull control's busy state renders in place, within its own footprint, so the leading cluster does not reflow while a pull runs and the search bar does not shift.
- A pull outcome shows in the toast stack at the bottom-trailing corner of the shell (per `NTF-notifications.md` NTF-FR-LAWP), not at the pull control and not inside the dropdown.
- The dropdown is anchored under the control. The filter input is the first focusable element inside it and is always the topmost row. Its label names what is on offer: worktrees and branches from the primary worktree, worktrees alone from a linked one.
- Group headings (**Worktrees**, **Branches**) are non-interactive labels. Worktrees always precede Branches. Inside a linked worktree the **Branches** heading and its region are absent, and the **Worktrees** group runs straight into the divider above **New worktree…**.
- A worktree row is two lines — branch (or detached marker) on the first, absolute path on the second. A branch row is one line.
- Row flags (`current`, `missing`, `remote`) and the `<default> +N` marker are right-aligned trailing markers, not separate columns. The marker stands before the flags.
- The **Update from `<default>`** button of a worktree row is a compact button at the trailing end of the row's second line. The path truncates before the button does.
- The **New worktree…** action sits below a divider, outside the scrolling group regions, and is present from every worktree.
- Errors render inline inside the dropdown (below the row that produced them) or inside the dialog (above its buttons); they never replace the dropdown.
- The New worktree dialog is a centered modal overlay with a fixed width. Both of its fields span the dialog's content width exactly and neither extends past its edge, whether or not it shares a row with a button. The Location field is single-line and truncates from the left when the path overflows. The dropdown is not mounted behind it (WTS-FR-05), so the dialog appears over the workspace rather than over the list it was reached from.

### Worktree gone dialog

```
┌────────────────────────────────────────────────────────┐
│  Worktree is gone                                      │
│                                                        │
│  The worktree <name> is no longer on disk.             │
│  Unsaved changes in open tabs are discarded.           │
│                                                        │
│  ✗ <typed error of the switch, inline>                 │
│                                                        │
│               [ Close project ]  [ Switch to <branch> ]│
└────────────────────────────────────────────────────────┘
```

- The dialog is a centered modal overlay with a fixed width, like the New worktree dialog. **Switch** is its primary action.

## UI contract boundary
- **Owned by the UI**: the chrome control and its resting label; the pull control beside it, its busy state, and the client-side rule that it is present under exactly the condition the selector is; the routing of a pull's remote failure to either the token picker or the Global settings GitHub section; the opening of the merge-or-rebase dialog of `GIT-git.md` GIT-FR-MRBQ for a diverged branch; dropdown rendering, anchoring, and dismissal; the filter input and the matching it performs; the groups, their fixed order, their headings, their row rendering including the `current` / `missing` / `remote` flags, and the decision to render the **Branches** group at all — which follows from whether the active worktree is the repository's primary one; the inline two-way choice presented for a branch row; the `<default> +N` marker of a row, the **Update from `<default>`** button of a worktree row, and its updating state; the New worktree dialog, its two inputs, the normalization of the Branch field as the user types, the re-derivation of the proposed location while the branch is edited, and client-side enablement of its Create action, the stack reasons that make it unavailable, and the call that adds a new branch to a stack after the creation; inline rendering of typed errors; the ordering of the switch transition (flush, then close every tab, then invoke, then reopen the Dashboard); the worktree gone dialog, its wording and when it reads `"active root state"`; and mutual exclusion with the other overlays of the main window. The UI does not enumerate worktrees or branches, does not decide which branches have a worktree, does not compute the proposed location, does not contact a remote, and does not perform any Git operation itself.
- **Delegated to backend (abstract)**:
  - `"list worktrees and branches"` — the dropdown's contents. Owned by `../core/WTC-worktree-context.md`.
  - `"pull current branch"` — the pull control's action. Owned by `../core/GTC-git.md`.
  - `"get active worktree"` — the control's resting label. Owned by `../core/WTC-worktree-context.md`.
  - `"activate worktree (path)"` — switching to an existing worktree. Owned by `../core/WTC-worktree-context.md`.
  - `"check out branch in active worktree (branch)"` — checking a branch out in place. Owned by `../core/WTC-worktree-context.md`.
  - `"propose worktree path (branch)"` — the pre-filled location in the New worktree dialog. Owned by `../core/WTC-worktree-context.md`.
  - `"create worktree (branch, path, start)"` — creating and switching to a new worktree, with the stack top as the start of a new branch on a stack (WTS-FR-XQOB). Owned by `../core/WTC-worktree-context.md`.
  - `"get branch stack (branch)"` — the stack of the active branch, read by the New worktree dialog (WTS-FR-HUQW). Owned by `../core/GTC-git.md`.
  - `"add branch to stack (branch, parent)"` — puts a new branch on top of the stack after its worktree is created (WTS-FR-KVPA). Owned by `../core/GTC-git.md`.
  - `"list branches"` — the local branches, which tell the dialog whether its Branch field names a new branch (WTS-FR-PZEO). Owned by `../core/GTC-git.md`.
  - `"get default branch"` — the branch the stack reasons name as an example (WTS-FR-GDKX). Owned by `../core/CHC-changes.md`.
  - `"active root state"` — whether the content root is gone, and the primary worktree's branch. Owned by `../core/WTC-worktree-context.md`.
  - `"leave gone worktree"` — the Switch action of the worktree gone dialog. Owned by `../core/WTC-worktree-context.md`.
  - The event `"project tree changed"` — owned by `../core/ASC-artifact-scanning.md`.
  - `"browse for folder"` — the dialog's Browse action. Owned by `../core/FSA-filesystem-access.md` FSA-FR-01.
  - The event `"worktree context changed"` — owned by `../core/WTC-worktree-context.md`.
  - The event `"branches changed"` — owned by `../core/WTC-worktree-context.md`.
  - `"set project github token binding"` — written on confirmation of the token picker the pull control opens. Owned by `../core/GTS-github-token-storage.md`.

## Functional requirements
1. **WTS-FR-01** The worktree selector is a top-chrome control rendered immediately after the project switcher (per `SNV-shell-navigation.md` SNV-FR-32).
2. **WTS-FR-02** The selector is rendered only while the open project's content root sits inside a Git repository; when it does not, no selector appears anywhere in the top chrome and the project switcher occupies the leading cluster alone.
3. **WTS-FR-03** The control's resting label names the branch checked out in the active worktree, taken from `"get active worktree"`; when that worktree's `HEAD` is detached the label names the detached state with the abbreviated commit id instead of a branch.
4. **WTS-FR-04** Activating the control opens a dropdown whose contents come from `"list worktrees and branches"`.
5. **WTS-FR-05** The dropdown and the New worktree dialog are both floating overlays of the main window, and every such overlay is mutually exclusive with every other: opening one closes any other that is open rather than coexisting with it (per `SNV-shell-navigation.md` SNV-FR-56). This holds between these two as much as between either and the rest — opening the dialog closes the dropdown, so the dialog is never presented over the list it was reached from, and dismissing the dialog returns to the chrome rather than to the dropdown.
6. **WTS-FR-06** A filter input is the topmost row of the dropdown and holds keyboard focus from the moment the dropdown opens, so a query can be typed without an additional click.
7. **WTS-FR-07** The filter narrows every group on display at once, matching an entry's branch name, its displayed name, and — for a worktree — its absolute path. An empty filter applies no constraint.
8. **WTS-FR-08** The dropdown presents a **Worktrees** group, and below it a **Branches** group whenever that group is present at all (WTS-FR-12). The order is fixed — Worktrees always precedes Branches — and does not change with the filter, the selection, or the contents.
9. **WTS-FR-09** The **Worktrees** group renders every worktree the backend reports that is not a work stream's working copy, each row showing its checked-out branch — or a detached marker carrying the abbreviated commit id — above its absolute path.
9. **WTS-FR-HDQK** The dropdown shows neither the hidden worktree of the `synthesis` branch nor the branch `synthesis` nor `<remote>/synthesis`, in any group and under any filter. The backend omits them (per `../core/WTC-worktree-context.md` WTC-FR-04, WTC-FR-06), and a row the selector received for one of them is not rendered.
10. **WTS-FR-10** The active worktree's row is flagged current and is non-actionable: clicking it neither re-activates the worktree nor closes any tab.
11. **WTS-FR-11** A worktree the backend reports as missing renders flagged missing and is non-actionable; clicking it invokes nothing.
12. **WTS-FR-12** The **Branches** group is present only while the project's active worktree is the repository's primary one. A linked worktree exists to hold one branch, so moving it onto another is not an operation this application offers (per `../core/WTC-worktree-context.md` WTC-FR-21): from a linked worktree the group is absent entirely rather than rendered inert, and the dropdown offers worktrees alone. Where the group is present it renders every branch the backend reports as having no worktree, with a remote-tracking entry flagged remote and a local entry unflagged.
13. **WTS-FR-13** Selecting a worktree row that is neither current nor missing invokes `"activate worktree (path)"` with that row's path.
14. **WTS-FR-14** Selecting a branch row invokes nothing on its own: it reveals an inline two-way choice on that row offering to check the branch out in the active worktree or to create a worktree for it. Dismissing the choice leaves the branch unselected and the dropdown open.
15. **WTS-FR-15** Choosing to check out in place invokes `"check out branch in active worktree (branch)"` with that branch.
16. **WTS-FR-16** Choosing to create a worktree closes the dropdown (WTS-FR-05) and opens the New worktree dialog with that branch pre-filled in its Branch field.
17. **WTS-FR-17** The dropdown provides a **New worktree…** action rendered outside both groups' scrolling regions; activating it closes the dropdown (WTS-FR-05) and opens the New worktree dialog with an empty Branch field.
18. **WTS-FR-UKSX** The Branch field normalizes its value as the user types, by the rule of `../core/WTC-worktree-context.md` WTC-FR-XLXY, but keeps a `-` or `/` at its ends so that typing can continue: `More fixes` reads `more-fixes`. A branch pre-filled by WTS-FR-16 stays exactly as the backend reports it until the user edits the field.
18. **WTS-FR-18** The New worktree dialog has exactly two inputs — a branch name and a location — and its location is pre-filled from `"propose worktree path (branch)"` for the current branch value.
19. **WTS-FR-19** While the user has not overridden the location, editing the Branch field re-derives the location from `"propose worktree path (branch)"`; once the user edits the location directly or picks one through Browse, it is no longer re-derived.
20. **WTS-FR-20** The dialog's Browse action invokes `"browse for folder"` and writes the chosen path into the Location field; a cancelled browse leaves the field unchanged.
21. **WTS-FR-21** The dialog's Create action is enabled only when both the branch name and the location are non-empty; activating it invokes `"create worktree (branch, path, start)"` with the two values, and with the `start` of WTS-FR-XQOB when that requirement applies.
21. **WTS-FR-HUQW** When the New worktree dialog opens on a named branch of the active worktree, it reads `"get branch stack (branch)"` for that branch, `"list branches"`, and `"get default branch"`. A detached `HEAD` reads no stack, and the dialog behaves as WTS-FR-18 to WTS-FR-21 state.
21. **WTS-FR-PZEO** The Branch field names a **new branch** when no local branch of `"list branches"` has its trimmed value, or its normalized value (`../core/WTC-worktree-context.md` WTC-FR-XLXY) compared without regard to case, as WTC-FR-14 resolves a name. Only a new branch is stacked, and the checks of WTS-FR-GDKX and WTS-FR-XQOB apply only to a new branch.
21. **WTS-FR-GDKX** When the stack answer is available, the active branch is in a stack, and the Branch field names a new branch, Create is unavailable in each of these two cases: the active branch has no open pull request, or the top of the stack has no open pull request (`top_has_pull_request` of the answer is false). In the first case the dialog says `<branch> is in a stack and has no open pull request. Create the worktree from a branch that is not in a stack, for example <default branch>.` In the second case the dialog says `The top of the stack, <top>, has no open pull request. Create the worktree from a branch that is not in a stack, for example <default branch>.` When both apply, the dialog gives the first reason.
    - *Why:* A branch can stand on a stack top only when that top has an open pull request (`../core/GTC-git.md` GTC-FR-LCYE). The top has none when an earlier New worktree made it and the author has not yet created its pull request.
21. **WTS-FR-XQOB** When the stack answer is available, the active branch is in a stack and has an open pull request, the top of the stack has an open pull request, and the Branch field names a new branch, Create is available on every layer of the stack, and the new branch starts at the commit of the stack top: Create gives the `top` of the answer as `start`. Any other answer gives no `start`. When the stack read of the opening still runs, Create waits for its answer before it invokes the creation, and the dialog is busy while it waits.
21. **WTS-FR-BMQI** The reason of WTS-FR-GDKX, in either case, is text in the dialog, not an input, and it is the accessible description of Create. A stack answer that is not available, a read that fails, and a read that still runs add no block. The dialog shows no other new control.
21. **WTS-FR-KVPA** After `"create worktree (branch, path, start)"` succeeds for a new branch that started at the stack top (WTS-FR-XQOB), the UI invokes `"add branch to stack (branch, parent)"` with the branch of the new active worktree and the `top` of the answer as `parent`.
21. **WTS-FR-DXCE** A failure of `"add branch to stack (branch, parent)"` leaves the new worktree and its branch as they are and shows the toast of `NTF-notifications.md` NTF-FR-HCWM, with the cause in words. A success shows no toast, and the UI logs both outcomes.
22. **WTS-FR-22** A successful `"activate worktree (path)"`, `"check out branch in active worktree (branch)"`, or `"create worktree (branch, path, start)"` makes its target the active worktree and drives the worktree-switch transition of `OVW-overview.md` OVW-FR-12.
23. **WTS-FR-23** Before invoking any of the three switching operations, the UI flushes the pending changes of the artifacts and Flows edited in this session (per `EDT-editor.md` EDT-FR-33 and `FLO-flow.md` FLO-FR-29). A flush that cannot proceed safely cancels the switch (per `EDT-editor.md` EDT-FR-32): no operation is invoked, no tab closes, and the active worktree does not change. WTS-FR-OSKY excepts a gone worktree.
24. **WTS-FR-24** When a switching operation returns a typed error, the error renders inline in the dropdown or dialog that produced it, the project stays on its current active worktree, and the target of the failed operation is not activated.
25. **WTS-FR-25** The selector's label and, when open, its dropdown contents refresh on the `"worktree context changed"` event, so a branch checked out from the Git panel's branches section (per `GIT-git.md` GIT-FR-04) is reflected in the chrome without reopening the dropdown.
26. **WTS-FR-26** Each group's region displays a bounded number of rows and scrolls vertically beyond it. No region of the dropdown scrolls horizontally — a branch name or path wider than the available width is truncated (for example with an ellipsis) rather than introducing a horizontal scrollbar.
27. **WTS-FR-27** No affordance in the selector, the pull control, or the New worktree dialog removes a worktree, deletes a local branch, discards working-tree content, or rewrites history. Deleting a branch with its linked worktree is offered by the Git panel alone (per `GIT-git.md` GIT-FR-08 and GIT-FR-QYWP), and a stream by the Streams overlay. A refresh drops the remote-tracking refs of branches the remote no longer has (per `../core/GTC-git.md` GTC-FR-13), which is why those branches stop being offered; the local branches that tracked them are left intact.
28. **WTS-FR-28** While a linked worktree is active, nothing in the selector checks a branch out: with the **Branches** group absent (WTS-FR-12) there is no row to reveal the inline choice of WTS-FR-14, and no other control offers one. Moving to another worktree (WTS-FR-13) and creating one (WTS-FR-17) stay available from every worktree, because each changes which checkout the project reads from rather than moving a checkout onto a different branch.
29. **WTS-FR-29** A pull control is rendered in the top chrome immediately after the worktree selector (per `SNV-shell-navigation.md` SNV-FR-32), under exactly the condition the selector itself is rendered (WTS-FR-02): while the open project's content root sits inside a Git repository both are present, and while it does not neither is.
30. **WTS-FR-30** Activating the pull control invokes `"pull current branch"` (per `../core/GTC-git.md` GTC-FR-QHMT). The control is activated whether the dropdown is open or closed, and activating it neither opens nor closes it.
31. **WTS-FR-31** While a pull is in flight the control renders a busy state. While any pull or push is in flight, whichever control started it (per `GIT-git.md` GIT-FR-QMYB), the control is not activatable. The status bar reports the pull (per `../core/GTC-git.md` GTC-FR-IHCE).
32. **WTS-FR-32** On a pull returning, the selector's label and — when the dropdown is open — its rows re-render from the `refresh` context of the outcome, as on `"worktree context changed"` (WTS-FR-25). An open dropdown keeps its filter query and its scroll position. The selector also re-renders on `"branches changed"` (per `../core/WTC-worktree-context.md` WTC-FR-25) whatever raised it.
33. **WTS-FR-33** A pull never drives the worktree-switch transition of `OVW-overview.md` OVW-FR-12: it flushes nothing, closes no tab, changes no active worktree, and leaves the viewport as it was. A pull is available while an Editor tab holds unsaved changes. A file the pull rewrites reaches an open Editor tab as an external change (per `EXC-editor-external-change.md`).
34. **WTS-FR-34** A pull applies its refreshed listing whatever its remote leg did (per `../core/WTC-worktree-context.md` WTC-FR-23). Its outcome shows as the toast of `NTF-notifications.md` NTF-FR-PLQV, and the control shows no note of its own (NTF-FR-TSRL). The toast names the commits a fast-forward brought, an up-to-date branch, or the cause: no remote, no reach, a refused credential, no upstream, the paths it would overwrite, or busy work.
35. **WTS-FR-35** A remote leg that failed for want of a credential is routed by its typed cause (per `../core/GTC-git.md` GTC-FR-10). A selection-required failure opens the token picker (`GHA-github-authentication.md` GHA-FR-16): confirming re-invokes `"pull current branch"`, and cancelling abandons the pull (GHA-FR-17). A missing-token failure shows the toast of WTS-FR-34 with its link to the Global settings GitHub section (GHA-FR-19).
35. **WTS-FR-DVGQ** A pull that returns `diverged` closes the dropdown and opens the merge-or-rebase dialog of `GIT-git.md` GIT-FR-MRBQ. The dialog is a floating overlay and obeys the mutual exclusion of WTS-FR-05.
36. **WTS-FR-36** The token picker the pull control opens is a floating overlay and obeys the mutual exclusion of WTS-FR-05: it closes the dropdown if it is open, and dismissing it returns to the chrome rather than reopening the dropdown.
37. **WTS-FR-37** The pull control's icon depicts **material arriving from elsewhere** — a downward arrow into a line, a tray, or a cloud — not the circular arrows of a reload. It does not vary with what a previous pull reported (WTS-FR-34). Only the busy state of WTS-FR-31 replaces it, while a pull is in flight.
    - *Why:* The control reaches the remote and brings back what it holds, and a reload icon invites a press when the chrome looks stale rather than when a colleague has pushed.
38. **WTS-FR-ROMD** A worktree the backend flags as a work stream's working copy is absent from the dropdown, from its filter results and from its count, whether or not it is active. The author reaches it through the work stream selector (per `WSS-work-stream-selector.md` WSS-FR-YCAL). A stream's branch stays in the Git panel's branch list.
39. **WTS-FR-BQCI** A switching operation refused with `"direct graduation active"` renders inline on the terms of WTS-FR-24, saying that a graduation run is working in the active worktree and that the switch waits until the run ends.
40. **WTS-FR-GVBD** The **Push** control (`GIT-git.md` GIT-FR-XXLE) follows the pull control in the top chrome and is a control of its own. Activating the pull control never pushes or commits, and activating **Push** never pulls, fetches, switches the active worktree, or changes the branch the active worktree holds. A push that completes leaves the selector's label as it was.
40. **WTS-FR-BIOJ** While the active worktree is a linked worktree, the UI reads `"active root state"` when the project opens, when the active worktree changes, when the main window takes focus, and on each `"project tree changed"` event that carries removed paths. No timer drives the read.
40. **WTS-FR-WIFO** A `gone` answer opens the **worktree gone dialog**, a floating overlay that closes any other that is open (per `SNV-shell-navigation.md` SNV-FR-56). It says that the worktree is no longer on disk and that unsaved changes in open tabs are discarded. It offers **Switch to `<branch>`** and **Close project**.
40. **WTS-FR-LLBR** The Switch action names the branch of the primary worktree. Where that worktree holds no branch, the action reads **Switch to primary worktree**. The action performs no checkout (per `../core/WTC-worktree-context.md` WTC-FR-NQLS).
40. **WTS-FR-FEEK** Escape and a pointer-down outside the worktree gone dialog do not close it. A `healthy` answer to the read of WTS-FR-BIOJ closes it and discards nothing. An `unknown` answer neither opens it nor closes it.
    - *Why:* No surface works on a gone root, so a dismissed dialog would leave the author in front of the errors it replaces.
40. **WTS-FR-ZHLG** While the worktree gone dialog is open, focus stays inside it, no key reaches a surface behind it, and no menu item acts except Close Project and Exit. It stands above every other surface of the main window, toasts included.
    - *Why:* An overlay that opened behind the dialog would take focus and input the author cannot see.
40. **WTS-FR-BYBD** Opening the worktree gone dialog also closes each overlay that keeps its open state to itself: the New worktree dialog, the New stream dialog, the stream update window, and the update resolution window.
40. **WTS-FR-YKSZ** The Switch action invokes `"leave gone worktree"` and drives the worktree-switch transition of `OVW-overview.md` OVW-FR-12 on the terms of WTS-FR-OSKY. A typed error renders inline in the dialog, and the dialog stays open.
40. **WTS-FR-BTMD** The **Close project** action closes the project as `SNV-shell-navigation.md` SNV-FR-25 states, on the terms of WTS-FR-OSKY.
40. **WTS-FR-OSKY** While the active root is `gone`, a worktree switch, a project switch, Close Project and Exit write no pending change, and no write cancels them. Unsaved changes in open tabs are discarded.
    - *Why:* Nothing can be written to a gone root, and a blocked flush would leave the author no way out.
40. **WTS-FR-BANB** A `"get active worktree"` read that fails while a project is open leaves the selector's label as it was.
41. **WTS-FR-TCYJ** A worktree row and a local branch row whose entry carries a `default_gap` with `behind` above zero (per `../core/WTC-worktree-context.md` WTC-FR-NXPF) show the trailing marker `<default> +N`. Any other row shows no marker.
42. **WTS-FR-HHRF** A worktree row that shows the marker of WTS-FR-TCYJ and is not missing offers an **Update from `<default>`** button. Activating it closes the dropdown and opens the update from main window of `UFM-update-from-main.md` UFM-FR-QNZL for that row's worktree, active or not.
43. **WTS-FR-PNTV** The button of WTS-FR-HHRF is a control of its own inside the row. Activating it does not activate the row (WTS-FR-13), and it follows the row in the tab order. While any transfer runs (per `GIT-git.md` GIT-FR-QMYB), it is not activatable.
44. **WTS-FR-SZBA** While a pull run whose source is `default_branch` (per `../core/GRD-graduation.md` GRD-FR-PLSB) is live for a row's branch, the row shows `Updating from <default>…` in place of the button. Activating that text opens the run in the Runs panel.
45. **WTS-FR-VAGT** An update started from a row never activates that row's worktree and never drives the worktree-switch transition (per `UFM-update-from-main.md` UFM-FR-XZUK).

## Non-functional requirements
- The dropdown opens and renders its groups from a single `"list worktrees and branches"` round-trip; it does not chain a second call to resolve a row's flags.
- Filtering is performed client-side over the already-loaded payload, so typing never triggers a backend round-trip and never re-orders the groups.
- The control's resting label has a stable maximum width, so a long branch name does not push the universal search bar out of the top chrome.
- The selector renders and filters without network access: opening the dropdown, listing worktrees and branches, and typing in the filter never contact a remote. The `<default> +N` markers are read from local refs, and the background refresh of `UFM-update-from-main.md` UFM-FR-HLFN keeps them current. The pull control and the stack reads of the New worktree dialog are the only network acts in this surface. The pull happens only when the author asks for it, the stack reads add no block when they fail, and the surface is fully usable without either.
- The dialog's proposed location is a suggestion the user can always replace; nothing about the switch depends on the proposal having been accepted.
