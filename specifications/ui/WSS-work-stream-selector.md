# Work stream selector

**Spec code:** `WSS`
**HLD:** ST-1, ST-2

## Intent
The surface an author manages work streams from: creating one, seeing what each holds, bringing one up to the branch it came from, proposing it as a pull request, and removing it when the work has landed. A base branch moves outside the application, so a row says how far behind its base a stream stands and offers to update it in place. A stream that lost its working copy outside the application leaves the listing by itself, and a notice says so once. A stream is where graduation runs do their work, so this is also where the author sees which stream an agent is busy in and how far ahead of its base each stream stands. A completed run ends in a pull request from the stream branch to the run's target branch (per `../core/RPR-run-pull-request.md`). The row names the target branch and says in words whether the pull request is open, merged or closed. A project that cannot make a pull request says on the row why it made none. When a pull request merges, the application removes the stream, and the stream leaves the listing by itself. An update is agent work: Git settles what it can and one semantic turn settles the rest. An update runs on its own and may stop to ask the author a question, so what it settled stands on the row until they act on it, and the question is answered in a window this surface opens. It sits beside the worktree selector in the top chrome, because a stream is a checkout of the same repository and the author moves between the two the same way. Out of scope: the runs themselves, which are `GRU-graduation-runs.md`'s; the pull request end of a run, which is `../core/RPR-run-pull-request.md`'s; the window in which a pull request is defined and submitted, which is `CPR-create-pull-request.md`'s; the ordinary worktrees, which are `WTS-worktree-selector.md`'s.

## Functional requirements
1. **WSS-FR-JVUF** The selector is a top-chrome control rendered immediately after the **Push** control, which follows the pull control of the worktree selector (per `SNV-shell-navigation.md` SNV-FR-32 and `GIT-git.md` GIT-FR-XXLE), and only while the open project's content root sits inside a Git repository.
2. **WSS-FR-DGAG** The control's resting label names how many live streams the project holds, and says when one of them is busy.
3. **WSS-FR-SOAS** Activating the control opens a dropdown listing every stream, each row naming the stream, its branch, how many commits it stands ahead of its base branch, how many it stands behind, and how many runs are queued on it.
3. **WSS-FR-PLYQ** A row of a stream with a `completed` run names the run's `target_branch` and the state of its pull request in words: `Pull request #<number> to <target> is open`, `... is merged`, or `... is closed without a merge`. The row reads both with `"get run pull request (run id)"` for the stream's newest `completed` run.
3. **WSS-FR-RKNV** A row of a stream with no `completed` run names the stream's base branch as the target of its pull requests (per `../core/RPR-run-pull-request.md` RPR-FR-UDHT) and shows no pull request state.
3. **WSS-FR-PXYB** A row whose run holds a `pr_note` says in words that no pull request was made and why. `no_remote` says the project has no remote. `not_github` says the remote is not on GitHub. `no_token` says no GitHub token is set. `push_failed` says the push failed. `create_failed` says GitHub refused the pull request. `archive_refused` says the OpenSpec archive was refused.
3. **WSS-FR-PWJM** A row whose pull request is `merged` says that the application removes the stream. While the removal is refused (per `../core/RPR-run-pull-request.md` RPR-FR-SRPD), the row stays and names the refusal in words.
3. **WSS-FR-RIRG** A stream whose pull request merged leaves the listing by itself, on the `"work streams changed"` event that the removal emits. The surface asks nothing of the author for it.
3. **WSS-FR-KUHU** A row whose pull request is `closed` says that the pull request closed without a merge and that the stream stays. The row keeps its actions.
3. **WSS-FR-LYHH** The surface reads the pull request of each row when the dropdown opens and on each `"graduation run changed"` event that names a run of a listed stream. A read that fails leaves the last state on the row and says in words that the state could not be read.
3. **WSS-FR-UTJN** When `"list work streams"` fails, the dropdown shows `Work streams could not be read.` in place of the listing's empty-state text, and the resting label reads `Streams unavailable` in place of the count of WSS-FR-DGAG. The failure is logged with its refusal code. The next listing that answers replaces both.
3. **WSS-FR-GHCK** The listing renders the answer of the newest `"list work streams"` call alone. An answer of an older call, a success or a failure, never replaces the answer of a newer one, and an answer that arrives after the surface unmounts changes nothing.
4. **WSS-FR-JMWA** A row names at most the first few of any path set it carries and counts the rest, the whole set standing in the row's accessible semantics and, for an update, in the update resolution window. No row grows past the listing's own scrolling region.
    - *Why:* An update may leave a dozen paths unsettled, and a row that named them all would put the stream's own name and its action out of view together.
5. **WSS-FR-XZRD** The dropdown, the New stream dialog and the Create a PR window (WSS-FR-KHGP) are floating overlays of the main window, and every such overlay is mutually exclusive with every other (per `SNV-shell-navigation.md` SNV-FR-56).
6. **WSS-FR-PSXK** A stream a run holds renders flagged **busy**, naming the draft the run works on, not the run's id. A pull run has no draft, so the line names it. Where the draft's name cannot be read, the line names no id. **Update stream** and **Delete stream** are disabled, with the reason in words. **Create a PR** stays, disabled (WSS-FR-EPCH).
7. **WSS-FR-OQYG** A stream the listing reports as missing renders flagged missing, with its other actions disabled. Where a run holds it or is queued on it, the row says that a discard of the run removes the stream (per `../core/WKS-work-streams.md` WKS-FR-FQAE). The row keeps **Create a PR** rendered as a disabled button and says that the stream is missing (WSS-FR-EPCH).
7. **WSS-FR-NIRW** A row whose listing entry has `branch_missing` true says in words that the stream's branch is gone and that **Delete stream** removes the stream. The row keeps **Delete stream**, which confirms on the terms of WSS-FR-UFZP, and the row stays selectable.
7. **WSS-FR-RPYH** The dropdown renders each removed stream notice (per `../core/WKS-work-streams.md` WKS-FR-YLBX) in the listing, read while the dropdown is open. A notice names the stream and says that its working copy is gone. Where the branch survives, it names the branch and says that the branch stays. The resting label does not count a notice.
7. **WSS-FR-OSVE** A notice carries a dismiss control that invokes `"dismiss removed work stream (id)"`, and the notice then leaves the listing. A notice stays until the author dismisses it, across a close of the dropdown and a change of active worktree. The listing's empty state does not render while a notice shows.
8. **WSS-FR-YCAL** Selecting a stream row opens that stream's working copy as the project's content root, through `"activate worktree (path)"`. A busy stream is not selectable, and the refusal is rendered on the row rather than as a window-level message.
9. **WSS-FR-PDFX** The dropdown provides a **New stream…** action rendered outside the listing's scrolling region. Activating it closes the dropdown and opens the New stream dialog.
9. **WSS-FR-KPER** A creation refused with `stream_branch_exists` renders in the New stream dialog. It names the branch and says that the author chooses another name or deletes that branch in the Git panel.
9. **WSS-FR-ZTQB** The dropdown provides a **Refresh** icon button at the trailing edge of the **New stream…** action's line, outside the listing's scrolling region. Its accessible name and its tooltip are `Refresh streams from GitHub`. Activating it invokes `"refresh stream pull requests"`, and then reads `"list work streams"` and the open pull requests of WSS-FR-OBZK again. The dropdown stays open.
9. **WSS-FR-HNYC** While a refresh runs, the button is busy in place, keeps the focus, and starts no second refresh, also after the dropdown closes and opens again. When a pull request state could not be read, or the refresh fails, a line above the button says so in words. The next refresh and the close of the dropdown clear the line.
10. **WSS-FR-XZRO** The New stream dialog has exactly two inputs: a name, and the branch the stream is created from. The branch is pre-filled with the branch checked out in the active worktree and is chosen from the project's branches. It becomes the stream's base branch and the target of its pull requests (per `../core/RPR-run-pull-request.md` RPR-FR-UDHT).
11. **WSS-FR-CRJD** The dialog's confirm invokes `"create work stream (name, base branch)"`. A duplicate name, an empty name, and a failed creation are each rendered inline against the field they are about, and the dialog stays open.
11. **WSS-FR-DNTR** While a creation is in flight, neither the confirm nor the Enter key starts a second creation. Escape closes the dialog when no creation is in flight.
20. **WSS-FR-KDVU** The **update resolution window** is a floating overlay of the main window, mutually exclusive with every other (per `SNV-shell-navigation.md` SNV-FR-56). It is dismissed by Escape and by its own close control, and the row that opened it opens it again.
    - *Why:* Answering the question means reading the files the update could not settle, so a window the author cannot put down would block the decision it asks for.
21. **WSS-FR-ZMPC** The window opens for an update alone. It names the stream, the base branch, the update record it opened against, and what that record rests on: the unsettled paths, and the escalation's reason and question set. It renders questions on the terms `GEA-graduation-escalation-answering.md` sets, and offers **Send answers**, **Retry**, **Cancel** and **Dismiss** as that record permits.
24. **WSS-FR-TKMB** A stream row offers **Update stream** between **Create a PR** and **Delete stream**. It brings the stream up to the branch it records as its base, whichever branch the active worktree holds. The three actions are compact buttons in that order, each label names what it acts on, and the row centers them in the dropdown's width.
25. **WSS-FR-HZVQ** **Update stream** is enabled only where the stream stands behind its base branch and holds no queued and no active run. It is disabled where the stream is up to date with its base and where a run is queued on it or holds it, and the row says which in words.
26. **WSS-FR-NLXD** **Update stream** opens the **stream update window**, a floating overlay mutually exclusive with every other (per `SNV-shell-navigation.md` SNV-FR-56). It names the stream and the base branch, shows the base branch's revision as the listing read it, and lists the commits the stream is missing on the terms WSS-FR-JMWA sets.
27. **WSS-FR-WPGR** The window offers **Merge source into stream**, **Rebase stream onto source** and **Cancel**. Confirming either strategy invokes `"update work stream (id, strategy, base revision)"` with the revision the window displayed, and the window closes. **Cancel** starts nothing.
28. **WSS-FR-CJYE** An update refused with `stale_base_revision` says the base branch moved since the window read it, states that nothing was written, and asks the author to open **Update stream** again for a new revision. The surface re-runs nothing on its own.
29. **WSS-FR-QSAF** An update refused because either working copy holds uncommitted paths names each dirty worktree, renders its complete path set, and routes to the Commits panel, rather than offering to commit or discard that work here. A `base_not_checked_out` refusal says the base branch has no checkout.
30. **WSS-FR-BDMU** A stream whose update is running renders flagged **updating**, naming the strategy, which semantic turn of the bound it is on, and the paths that turn is reconciling. It offers **Cancel update**, which invokes `"cancel work stream update (id)"`; a cancelled update changes neither branch and neither working copy.
31. **WSS-FR-XRHT** **Update stream** is disabled while an update of that stream runs, and until a cancellation of an update settles. The row says which in words. One reconciliation of a stream is startable at a time.
32. **WSS-FR-FVKO** A row renders the stream's **update record** rather than what this surface attempted, so an update one window started renders in every other, and an update that settled while the dropdown was closed is rendered when it next opens. The record survives a reload and a relaunch.
33. **WSS-FR-GTQL** A stream whose update rests **escalated** offers **Answer…**, and one that rests **conflicted**, **failed** or **cancelled** says what stopped it, names the paths still unsettled, and offers **Review update…**. Each opens the update resolution window against the update record.
34. **WSS-FR-PMYA** The update resolution window invokes the update operations alone — `"answer work stream update escalation (id, answers)"`, `"retry work stream update (id)"`, `"cancel work stream update (id)"` and `"clear work stream update (id)"` — and never an operation on a graduation run or on a pull request.
35. **WSS-FR-ZWCB** Every typed refusal of an update renders on the stream's own row: `stream_busy`, `stream_missing`, `stale_base_revision`, `update_in_progress`, `merge_in_progress`, `update_attempts_exhausted`, `update_interrupted`, `update_state_not_permitted`, and the refusals of WSS-FR-QSAF.
36. **WSS-FR-UFZP** A stream row offers **Delete stream**, which confirms before it removes anything. For a stream whose pull request has not merged and that holds commits its base branch does not hold, the confirmation says how many and offers **Delete anyway**. **Delete anyway** continues to the confirmation of WSS-FR-BRMT and WSS-FR-NHCV, which then passes `force` true.
37. **WSS-FR-JBYF** The surface renders from what the backend reports rather than from what it attempted. Every `"work streams changed"` event reloads the listing, whether the set of streams, a stream's update record, or the removal of a stream after its pull request merged changed it.
38. **WSS-FR-RWLB** The whole surface is operable by keyboard alone, and every state — busy, missing, ahead of base, behind base, updating, target branch, pull request state, pull request note, refused — is carried in words and in accessible semantics rather than by colour alone.
41. **WSS-FR-AWRS** A row that shows a pull request state or note offers **Open in Runs…**. It opens the Runs surface on its graduation section with the run the row read selected, and closes the dropdown (per `NTF-notifications.md` NTF-FR-17 and `GRU-graduation-runs.md` GRU-FR-PAHN).
43. **WSS-FR-BRMT** Opening the **Delete stream** confirmation reads `"get work stream uncommitted paths (id)"`. The confirmation shows that it is loading, and its **Delete** action stays disabled until the read answers. A failed read shows its error in the confirmation, offers a retry, and leaves **Delete** disabled.
44. **WSS-FR-NHCV** When the stream's working copy holds uncommitted paths, the confirmation warns in words that deleting discards them, with their count and the first few paths (WSS-FR-JMWA). Its confirm action then names the discard and invokes `"delete work stream (id, force, discard uncommitted)"` with `discard uncommitted` true. Without uncommitted paths it passes false. Cancel changes nothing.
45. **WSS-FR-PKQD** The refusals `stream_busy`, `stream_has_runs`, `stream_active`, `stream_unmerged`, and `stream_dirty` of a deletion render on the stream's own row. A `stream_dirty` refusal shows the warning of WSS-FR-NHCV with the paths it carries. No confirmation carries a way to remove a stream that a run holds, that has a non-terminal run, or that is the active worktree.
46. **WSS-FR-KHGP** A stream row offers **Create a PR**, placed before **Update stream**. Activating it opens the Create a PR window (per `CPR-create-pull-request.md` CPR-FR-FDVO) with the stream's branch as the head branch, the branch the stream records as its base as the base branch, and the stream's name as the title. The surface creates no pull request itself.
47. **WSS-FR-EPCH** **Create a PR** is disabled while any of these holds: the stream stands ahead of its base by nothing; a run holds the stream (WSS-FR-PSXK); an update of the stream runs (WSS-FR-BDMU); the stream is missing (WSS-FR-OQYG). The button stays in place, and the row says the reason in words and as the button's accessible description.
47. **WSS-FR-OBZK** **Create a PR** is disabled while an open pull request has the stream's branch as its head (per `CPR-create-pull-request.md` CPR-FR-RWOE). The row states the reason of CPR-FR-RWOE as the button's accessible description. The surface reads `"list pull requests (state)"` with `open` when the dropdown opens and after a pull request is created. A failed or running read blocks nothing.
47. **WSS-FR-ALEU** Activating **Create a PR** first reads `"get branch stack (branch)"` for the stream's branch, and the button says `Reading the stack…` until it answers. When the answer names a parent, the source has it as its base branch (per `CPR-create-pull-request.md` CPR-FR-MBTA); otherwise the stream's base stays. Then the dropdown closes and the window opens.

## Wireframes

```
┌ streams (3) · 1 busy ────────────────────────────────────────────┐
│ ⟳ editor-work        4 ahead · 2 queued  ● busy                  │
│   synthesis-work/stream/editor-work                              │
│   "Editor scroll fix" is working in it                           │
│                                                                  │
│ ⟳ docs-pass           1 ahead · 0 queued                         │
│   synthesis-work/stream/docs-pass                                │
│   Pull request #42 to main is open                               │
│                                  [ Open in Runs… ]               │
│  [Create a PR] [Update stream] [Delete stream]                   │
│ ⟳ bounds-work    2 ahead · 0 queued                              │
│   synthesis-work/stream/bounds-work                              │
│   No pull request to main: no GitHub token is set                │
│                                  [ Open in Runs… ]               │
│  [Create a PR] [Update stream] [Delete stream]                   │
│ ⟳ spec-split     1 ahead · 0 queued                              │
│   synthesis-work/stream/spec-split                               │
│   Pull request #43 to main is merged. The stream is removed.     │
│ ⟳ ui-polish      2 ahead · 0 queued                              │
│   synthesis-work/stream/ui-polish                                │
│   Pull request #44 to main is closed without a merge.            │
│   The stream stays.                                              │
│ ⟳ api-shim   0 ahead · 3 behind · 0 queued                       │
│   synthesis-work/stream/api-shim                                 │
│   3 commits on main are not in this stream                       │
│  [Create a PR] [Update stream] [Delete stream]                   │
│   spike-undo   0 ahead · 0 behind · 0 queued                     │
│  [Create a PR] [Update stream] [Delete stream]                   │
├──────────────────────────────────────────────────────────────────┤
│ + New stream…                                                [⟳] │
└──────────────────────────────────────────────────────────────────┘
```

```
┌ Update stream "api-shim" ─────────────────────────┐
│ Source: main at 9f2c1ab                           │
│ 3 commits are not in this stream:                 │
│   9f2c1ab  tighten adapter timeouts               │
│   41b0d7e  drop the legacy shim                   │
│   c30a915  bump the toolchain                     │
│                                                   │
│ [ Merge source into stream ]                      │
│ [ Rebase stream onto source ]              [ Cancel ]│
└───────────────────────────────────────────────────┘
```

- Layout notes: the listing scrolls inside its own region and the New stream action and the Refresh button stay fixed beneath it, on one line. A row's three actions sit on the row, centered in the dropdown's width, and are reachable without a hover. A busy row, a missing row and a row whose update runs show their status line and keep **Create a PR** beside it as a disabled button with its reason in words; they show no other action of the idle row. A removed stream notice is one line of the listing with its dismiss control, and it shows no action of a row. A row that shows a pull request state or note keeps **Open in Runs…** beside it; a long path truncates from the end rather than wrapping the row. The paths a row names are cut to the first few with the rest counted (WSS-FR-JMWA), so no row outgrows the region it scrolls inside. Nothing scrolls horizontally at any width; a long branch name truncates from the middle and carries its whole value in accessible semantics. A row that is up to date with its base keeps **Update stream** in place and disabled rather than removing it, and a row that cannot open a pull request keeps **Create a PR** in place and disabled, so the actions of two rows stay in one column. The stream update window states the source revision in short form beside the branch name and carries the whole revision in accessible semantics; its commit list scrolls inside its own region, and the two strategies stand one above the other so neither reads as the default.

## UI contract boundary

**Owned by the UI**: the resting label, the dropdown's grouping and scrolling, the New stream dialog and its validation, the update and delete confirmations, the discard warning of a delete, and their wording, the stream update window's strategy choice and its display of the pinned source revision, the removed stream notices and their wording, the rendering of the target branch, of the pull request state and of the pull request note, of an update in progress and of what it settled, the **Create a PR** action, its enablement and the reason it states, the base branch it reads from the stack of the stream's branch, the update resolution window's placement, measure and treatment, the **Open in Runs…** control, which actions are enabled, and every inline refusal. The surface starts and cancels an update; it performs none of it, and it reads no repository of its own. It acts on no run and on no pull request.

**Delegated to backend (abstract)**:
- `"create work stream (name, base branch)"` — owned by `../core/WKS-work-streams.md`.
- `"list work streams"` — owned by `../core/WKS-work-streams.md`.
- `"list removed work streams"` — owned by `../core/WKS-work-streams.md`.
- `"dismiss removed work stream (id)"` — owned by `../core/WKS-work-streams.md`.
- `list_graduation_queue` — owned by `../core/GRD-graduation.md` (GRD-FR-LGDV). The surface reads each run's stream, state and run order from it, to find the newest `completed` run of a stream (WSS-FR-PLYQ). It changes nothing.
- `get_graduation_run` — owned by `../core/GRD-graduation.md` (GRD-FR-LGDV). The surface reads it once for each busy stream, for the name of the draft the run holding the stream works on (`input.draftName`). It reads nothing else of the run, and it changes nothing.
- `"get work stream (id)"` — owned by `../core/WKS-work-streams.md`.
- `"get run pull request (run id)"` — owned by `../core/RPR-run-pull-request.md` (RPR-FR-INSP). It gives the target branch, the pull request and the note of a run (WSS-FR-PLYQ, WSS-FR-PXYB). The surface never invokes `"refresh run pull request (run id)"` or `"create run pull request (run id)"`.
- `"refresh stream pull requests"` — owned by `../core/RPR-run-pull-request.md` (RPR-FR-GXVM). It reads the pull request state of every stream now (WSS-FR-ZTQB).
- `"update work stream (id, strategy, base revision)"` — owned by `../core/WKS-work-streams.md`.
- `"get work stream update (id)"` — owned by `../core/WKS-work-streams.md`.
- `"answer work stream update escalation (id, answers)"` — owned by `../core/WKS-work-streams.md`.
- `"retry work stream update (id)"` — owned by `../core/WKS-work-streams.md`.
- `"clear work stream update (id)"` — owned by `../core/WKS-work-streams.md`.
- `"cancel work stream update (id)"` — owned by `../core/WKS-work-streams.md`.
- `"delete work stream (id, force, discard uncommitted)"` — owned by `../core/WKS-work-streams.md`.
- `"get work stream uncommitted paths (id)"` — owned by `../core/WKS-work-streams.md`.
- `"activate worktree (path)"` — owned by `../core/WTC-worktree-context.md`.
- `"list branches"` — owned by `../core/GTC-git.md`.
- `"list pull requests (state)"` — owned by `../core/GTC-git.md`. The open pull requests make **Create a PR** of a row unavailable (WSS-FR-OBZK).
- `"get branch stack (branch)"` — owned by `../core/GTC-git.md`. It gives the base branch of the source of **Create a PR** (WSS-FR-ALEU).
- the event `"work stream update progress"` — owned by `../core/WKS-work-streams.md`.
- the event `"work streams changed"` — owned by `../core/WKS-work-streams.md`.
- the event `"graduation run changed"` — owned by `../core/GRD-graduation.md`. The surface reads the pull request of a row again on it (WSS-FR-LYHH).

## Non-functional requirements
- The listing is one read, and a `"work streams changed"` event reloads it rather than the surface polling.
- An update runs for as long as it takes. Nothing in this surface blocks on one: the dropdown opens, closes and reopens while it runs, and every other stream stays readable.
- The pull request state and the note of a row, and an update that stopped to ask the author, are still on the row after a window reload and after a relaunch, because the row renders what the backend holds.
- The stream update window opens from the listing the surface already holds and reads nothing further, so it appears without waiting on the backend.
- The dropdown renders a project with dozens of streams without blocking the chrome.
