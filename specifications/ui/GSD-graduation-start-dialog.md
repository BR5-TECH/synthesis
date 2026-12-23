# Graduation start dialog

**Spec code:** `GSD`
**HLD:** FA-15, GR-5

## Intent
The one surface a graduation run is started from. A draft's **Implement** action opens it, and so does a claim of a ready GitHub Task, and it asks what a run cannot start without: where the run works. The author chooses a **running stream**, whose queue the run joins; **After current work**, which creates a stream from the branch checked out now and queues the run on it; the **Factory work queue**, which adds the change as ad-hoc work for the factory; or **Work directly** in the worktree that is active at confirmation. A stream run starts from the branch checked out now, and its pull request will target that branch (per `../core/RPR-run-pull-request.md`). Where a stream run must wait, either because the stream is busy or because the project-wide limit of graduation runs is full, the dialog also asks what the run does with work standing uncommitted there when its turn comes. Every answer travels with the run, so a run that waits behind another one needs no further decision before it starts. For a draft that follows an earlier run, the dialog proposes the place where that run worked. Out of scope: what the run then does, which is `../core/GRD-graduation.md`'s and is watched in `GRU-graduation-runs.md`; the streams themselves, which are `WSS-work-stream-selector.md`'s; the ad-hoc item the factory work queue holds, which is `../core/FOR-factory-orchestrator.md`'s; and the checks a start makes before a run exists, which are `../core/GSU-graduation-start.md`'s.

## Functional requirements
1. **GSD-FR-QMTF** The dialog opens from a draft's **Implement** action (per `NAW-new-artifact.md` NAW-FR-18), from the **Implement** entry of a GitHub-shadow row in the Changes panel (per `DRP-drafts-panel.md` DRP-FR-NPZO), and from the Ready tasks section of the Git panel (per `GIT-git.md` GIT-FR-NQTZ, GIT-FR-OLNA), and from nowhere else. It is a floating overlay of the main window (per `SNV-shell-navigation.md` SNV-FR-56), and it is the only surface that invokes `start_graduation`, `start_direct_graduation` and `add_factory_adhoc_item`.
2. **GSD-FR-VKLD** The dialog asks for the **destination** always (GSD-FR-BZHW), for what the run makes while OpenSpec mode is active (GSD-FR-DCLQ), and for the **standing-work choice** only where the run is a stream run that will wait, for either reason of GSD-FR-WQPD. It asks nothing about the prompt or about what type the files take.
3. **GSD-FR-ZPWN** **Running stream** lists every live stream of the project, each row naming the stream and how many runs are queued on it. A stream the backend reports as missing is not listed (per `WSS-work-stream-selector.md` WSS-FR-OQYG).
4. **GSD-FR-HRJE** A stream a run holds is offered like every other stream. The dialog states that a run holds that stream now, working or at rest, and that this run waits behind it until that run is completed or discarded.
4. **GSD-FR-GYOY** **Running stream** preselects the stream that a run holds now, working or at rest. Where no run holds a stream, it preselects the first live stream of the listing.
4. **GSD-FR-REPH** **Running stream** states `The pull request will target <branch>`, with the base branch of the selected stream (per `../core/RPR-run-pull-request.md` RPR-FR-UDHT).
5. **GSD-FR-TBQX** The standing-work choice has three positions: **keep** the work uncommitted, **commit** it, and **commit and push** it. `commit` is the resting position. The answer travels with `start_graduation`, and the run applies it when its turn comes (per `../core/GRD-graduation.md` GRD-FR-HQPD).
6. **GSD-FR-WQPD** The choice is asked whenever a stream run will **wait**: the chosen stream is occupied (a run holds it, working or at rest, or runs wait in its queue), or the project-wide limit of graduation runs is full (per `../core/GRD-graduation.md` GRD-FR-GRHC). A run onto a free stream with a free slot starts at once, carries the resting position, and is asked nothing.
    - *Why:* What a stream holds is unpredictable only while a run waits, so a run that starts at once makes the question one the author can already answer by looking.
7. **GSD-FR-MZTB** Where the choice is asked and it commits, the dialog offers an optional **commit message** of one line, which travels with `start_graduation`. The field is prefilled on the terms of GSD-FR-HVDN. A message the author leaves empty takes the run's own name (per `../core/GRD-graduation.md` GRD-FR-RJFC).
8. **GSD-FR-HVDN** The prefill of the commit message of a **Running stream** is the captured draft name (`input.draft_name`) of the newest non-terminal run assigned to the selected stream. The newest run is the last one in the project's run order (per `../core/GRD-graduation.md` GRD-FR-VLFO). A terminal run is never the source, and neither is the name of the draft this dialog starts. A stream with no non-terminal run has an empty prefill, and an empty field takes the run's own name.
    - *Why:* Work standing in an occupied stream most likely belongs to the newest run queued or working there, so that run's name describes the commit better than the name of the run that waits behind it.
    - The dialog reads `list_graduation_queue` when it opens and again on every `"graduation queue changed"`, and it adds no operation. A read that fails leaves the prefill empty and shows no refusal of its own.
    - The prefill is set when the stream is first selected and again each time the author selects another running stream. A selection of another stream replaces the field value with the default of that stream, also where the author edited the previous value. A queue change, a change of the standing-work choice, and an edit of the field change nothing else about the value.
    - A stream the dialog created is not a selection of another stream: a retry after a refused start keeps the field as the author left it. An **After current work** destination that asks the choice (GSD-FR-LHQY) starts with an empty field.
9. **GSD-FR-NWSC** The dialog renders no path set and reads no working copy. Each position states what the run does when its turn comes, and the keep position states that the standing work becomes part of what the run commits.
   - *Why:* The work standing in a stream when the run starts is not the work standing there now, so a path list here names files the choice does not apply to.
10. **GSD-FR-LDGM** A project that holds no live stream disables **Running stream** and says so. The other three destinations stay offered, and the dialog opens on **After current work**.
11. **GSD-FR-CXVA** A stream listing the backend refuses reads as a listing that could not be read, with the refusal beside it. The dialog does not report that the project holds no stream, and it offers no running stream until the listing is read.
12. **GSD-FR-JYRP** Every typed refusal that `start_graduation`, `start_direct_graduation` and `add_factory_adhoc_item` return is rendered in the dialog (per `../core/GSU-graduation-start.md` GSU-FR-ELZO, GSU-FR-SZTZ). The dialog stays open with every answer as the author left it, and nothing about the draft changes (per `NAW-new-artifact.md` NAW-FR-21).
13. **GSD-FR-BXKR** A start that the backend refuses with `docker_socket_unavailable` (per `../core/GSU-graduation-start.md` GSU-FR-RQDS), which occurs only where the effective isolation is None, renders an inline message in the dialog and raises an Error-level notification (per `NTF-notifications.md` NTF-FR-24). The message names the socket path the refusal carries and says what the author must do: start Docker or restore the socket at that path, or correct the Docker-in-Docker socket path in Project settings, and then start the run again. The toast says the same in a shorter form, and its address names the Docker section of the Project group of the Settings window. The refusal creates no run, no queue entry and no draft lock, and the dialog stays open on the terms of GSD-FR-JYRP, so the author can retry without entering an answer again.
13. **GSD-FR-YDJG** On open, the dialog reads "get project agentic stage integrations" and shows one line per stage, **Work** and **Review**, naming the agent that runs it: a CLI vendor, or a protocol backend with its protocol and transport, for example `Review · Gemini coder · ACP · WebSocket`. A failed read shows that the agents could not be read.
13. **GSD-FR-RMIL** A start refused with `backend_not_verified`, `stage_not_served`, `exchange_no_remote`, `exchange_no_token`, or `image_empty` (per `../core/GSU-graduation-start.md` GSU-FR-LWDT, GSU-FR-DWFQ, GSU-FR-BOZQ) renders inline under the line of the stage it names, with its correction in words: verify the backend, bind it to the stage, add a GitHub `origin` remote, add a GitHub token, or set the container image.
13. **GSD-FR-BFOU** One start is in flight at a time. Every control of the dialog is inert while a start is in flight, and the dialog closes when the backend reports the run and at no earlier moment.
14. **GSD-FR-WMTD** The dialog is operable by keyboard alone. Focus moves into it when it opens, **Escape** and the backdrop dismiss it while no start is in flight, and every choice, state and refusal is carried in words rather than by colour alone.
15. **GSD-FR-LXAF** For a GitHub-shadow draft the dialog is unchanged: it asks the same questions, offers the same choices, and starts nothing on its own. Cancelling it, or a refused start, changes nothing about the draft or its GitHub issue (per `../core/GPP-github-polling.md` GPP-FR-ZLBF).

16. **GSD-FR-BZHW** The destination is one choice of four: **Running stream**, **After current work**, **Factory work queue** and **Work directly**, in one toggle of four equal segments. A choice not offered stays as a disabled segment. The toggle rests on **Running stream** where the project holds a live stream, else on **After current work**.
16. **GSD-FR-DCLQ** The dialog reads `"get openspec status"` when it opens. While OpenSpec mode is active, it first asks **Implement as**: **Propose OpenSpec change** or **Implement directly**, one segmented toggle that rests on **Propose OpenSpec change**. While the mode is not active, or the status cannot be read, the dialog shows no such choice and starts a draft run.
16. **GSD-FR-CKSV** **Propose OpenSpec change** shows a **OpenSpec change name** field. It is prefilled with the draft name in lowercase, each run of characters other than `a-z` and `0-9` replaced by one `-`, trimmed of `-` at both ends, cut to 59 characters, then `-` and the first four letters or digits of the draft id in lowercase.
16. **GSD-FR-DCBH** The field is checked as the author types, on the terms of `../core/OSM-openspec-mode.md` OSM-FR-IHUO. A name that is not valid disables the confirm and states the rule under the field. A refusal `invalid_change_name` or `openspec_change_exists` renders against the field.
16. **GSD-FR-RFIG** A propose start that the backend refuses with `openspec_mode_inactive` or `cli_unavailable` renders the failure notice of `OFN-openspec-failure-notices.md` in the dialog, with its actions, and states that no run started (per `../core/GSU-graduation-start.md` GSU-FR-MTDA).
16. **GSD-FR-AGPL** **Propose OpenSpec change** offers **Running stream**, **After current work** and **Factory work queue**. **Work directly** stays in the toggle as a disabled segment, with the reason that a proposed change lives on a stream. **Implement directly** offers all four.
16. **GSD-FR-ZAFX** Confirming **Propose OpenSpec change** invokes `start_graduation` with the change name as `openspec_change`, after `create_work_stream` where **After current work** is chosen. On **Factory work queue** it invokes `add_factory_adhoc_item` with the change name and no `start_graduation`. Confirming **Implement directly** invokes the start that the destination names, with no change name. The confirm names what it starts.
17. **GSD-FR-QGTC** **After current work** asks a name and creates a stream from the branch checked out in the active worktree (per `WSS-work-stream-selector.md` WSS-FR-XZRO). Confirming invokes `create_work_stream`, then `start_graduation` on the new stream. The stream is free, so the standing-work choice is asked only where the project-wide limit is full (GSD-FR-LHQY). A name refusal renders against the name field.
17. **GSD-FR-JCLL** **After current work** names the branch checked out in the active worktree, read only, and states `The run starts from <branch>. The pull request will target <branch>.` A later checkout does not change the target (per `../core/RPR-run-pull-request.md` RPR-FR-SRXY).
17. **GSD-FR-OCXC** **After current work** states that the run is queued, and that it starts in queue order when a project slot is free (per `../core/GRD-graduation.md` GRD-FR-KKKN).
17. **GSD-FR-RRBM** A detached active worktree disables **After current work** and says why in words. A start refused with `target_branch_required` renders inline (per `../core/RPR-run-pull-request.md` RPR-FR-TRNZ).
17. **GSD-FR-UQZH** **Factory work queue** asks a name and shows no stream, no standing-work choice and no commit message. Confirming invokes `"add factory adhoc item (draft id, name, openspec change)"` and invokes no `start_graduation`.
17. **GSD-FR-KLQD** **Factory work queue** states in words that the choice approves the item for the factory, and that the item shows in the work queue. A confirm that the backend accepts closes the dialog.
17. **GSD-FR-YCOM** When `list_worktrees_and_branches` fails, the dialog states `The branches could not be read.` under the branch line of **After current work**, and the failure is logged. While no active branch is known, the confirm of **After current work** stays unavailable, with that reason stated.
18. **GSD-FR-TZGT** A stream the dialog created stays when the start that follows is refused. The dialog lists it, selects it as a running stream, and a retry starts on it without creating a second one.
19. **GSD-FR-FQQP** **Work directly** names the active worktree by its directory name and absolute path, and its branch, read through `preflight_direct_graduation`. It states that the run writes in that worktree on that branch and commits there. It asks no standing-work choice and no commit message.
19. **GSD-FR-YSMC** While the destination is **Work directly**, the dialog reads the branch write guard of the active worktree's branch, because that start runs the branch write check (per `../core/GRD-graduation.md` GRD-FR-WJLO). On a main branch with no confirmation, it shows the inline section of `MBW-main-branch-write.md` MBW-FR-IOGF, and the confirm stays unavailable until the author confirms. A branch that GitHub protects shows the same section with the line of `MBW-main-branch-write.md` MBW-FR-JZME, and its Confirm write action stays available, so the author can confirm. The primary action of the window stays unavailable until the author confirms.
20. **GSD-FR-USOH** The confirm of **Work directly** is enabled only while the preflight reports a branch and no uncommitted path. A detached worktree disables the choice and says why in words. A dirty worktree names every uncommitted path and says to commit or discard them first. A preflight that cannot be read disables the choice with the refusal beside it.
21. **GSD-FR-YBLC** The preflight is read when **Work directly** is chosen and again when `"worktree context changed"` arrives while the dialog is open. A refusal of the start that names a changed worktree, a changed branch, a detached worktree or uncommitted paths re-reads it, so the dialog states what is true now.
22. **GSD-FR-LHQY** The dialog reads `get_graduation_capacity` when it opens and again on every `"graduation queue changed"`. Where the selected stream is free and the project-wide limit is full, the dialog states that the run waits for a project slot, and it asks the standing-work choice.
23. **GSD-FR-KDBU** Where the selected stream is occupied and the limit is full too, the dialog states both reasons. A limit of **Unlimited** never makes a run wait for a slot.
24. **GSD-FR-NOID** A capacity the dialog cannot read is stated as unread, with the refusal beside it. The dialog then treats the project limit as not full, and it asks the standing-work choice for an occupied stream alone.
25. **GSD-FR-WJHN** The name field of **After current work** and of **Factory work queue** shows the draft's name as a placeholder. A name the author leaves empty takes the draft's name, so the confirm is enabled with an empty name field. A name the author types takes the place of the draft's name.
26. **GSD-FR-RAFP** For a draft that holds `follows_run_id` (per `../core/DRS-draft-storage.md` DRS-FR-MUWV), the dialog finds that run in `list_graduation_queue` and preselects its place (per `GRU-graduation-runs.md` GRU-FR-GDUL), in place of the rest of GSD-FR-BZHW and GSD-FR-GYOY. The author can change every choice.
27. **GSD-FR-TKIF** For a stream run whose stream is listed with its working copy, the dialog preselects **Running stream** with that stream. For a direct run whose worktree is active, it preselects **Work directly**, and **Implement directly** while OpenSpec mode is active. Every check of the destination applies unchanged.
28. **GSD-FR-ERPB** Where the place cannot be preselected, the dialog rests as for any draft and says why in words: the run's stream was removed, the working copy of that stream is gone, the run's worktree is not the active worktree, or the followed run or its place could not be read.
29. **GSD-FR-HRBJ** The dialog names the followed run and the preselected place in words. The confirm is unavailable until the preselection is settled. A destination, a stream, or an **Implement as** choice that the author makes before then stands.

## Wireframes

```
        ┌─ ↥  Implement "Run logs" ──────────────────────────── ✕ ─┐
        │                                                          │
        │  An agent does the work this prompt asks for, in a work  │
        │  stream, and commits it there when a review lets it       │
        │  through.                                                │
        │                                                          │
        │  WHERE THE RUN WORKS                                     │
        │  ┌────────────┬────────────┬────────────┬────────────┐   │
        │  │▓ Running  ▓│   After    │  Factory   │    Work    │   │
        │  │▓  stream  ▓│current work│ work queue │  directly  │   │
        │  └────────────┴────────────┴────────────┴────────────┘   │
        │                                                          │
        │  WORK STREAM                                             │
        │  ┌────────────────────────────────────────────────────┐  │
        │  │ Test stream · 1 queued                          ▾  │  │
        │  └────────────────────────────────────────────────────┘  │
        │  A run works in "Test stream" now. This one waits        │
        │  behind it.                                              │
        │                                                          │
        │  WORK STANDING IN THE STREAM WHEN THIS RUN STARTS        │
        │  ( ) Leave it. The run works on top of it, and it        │
        │      becomes part of what the run commits.               │
        │  (•) Commit it first, under your name. The run starts    │
        │      from that commit.                                   │
        │  ( ) Commit it first, then push the stream branch.       │
        │                                                          │
        │  COMMIT MESSAGE (OPTIONAL)                               │
        │  ┌────────────────────────────────────────────────────┐  │
        │  │ Fix tab order                                      │  │
        │  └────────────────────────────────────────────────────┘  │
        │                                                          │
        │                             [ Cancel ]  [ Implement ]    │
        └──────────────────────────────────────────────────────────┘
```

A stream that dispatches at once asks the stream and nothing else:

```
        ┌─ ↥  Implement "Run logs" ──────────────────────────── ✕ ─┐
        │                                                          │
        │  An agent does the work this prompt asks for, in a work  │
        │  stream, and commits it there when a review lets it       │
        │  through.                                                │
        │                                                          │
        │  WHERE THE RUN WORKS                                     │
        │  ┌────────────┬────────────┬────────────┬────────────┐   │
        │  │▓ Running  ▓│   After    │  Factory   │    Work    │   │
        │  │▓  stream  ▓│current work│ work queue │  directly  │   │
        │  └────────────┴────────────┴────────────┴────────────┘   │
        │                                                          │
        │  WORK STREAM                                             │
        │  ┌────────────────────────────────────────────────────┐  │
        │  │ Editor work                                     ▾  │  │
        │  └────────────────────────────────────────────────────┘  │
        │  The pull request will target main.                      │
        │                                                          │
        │                             [ Cancel ]  [ Implement ]    │
        └──────────────────────────────────────────────────────────┘
```

A stream that is free while the project limit is full asks the standing-work choice and names the project slot as the reason:

```
        ┌─ ↥  Implement "Run logs" ──────────────────────────── ✕ ─┐
        │  WORK STREAM                                             │
        │  ┌────────────────────────────────────────────────────┐  │
        │  │ Editor work                                     ▾  │  │
        │  └────────────────────────────────────────────────────┘  │
        │  "Editor work" is free, but the project already works    │
        │  its limit of 2 implementation runs. This one waits      │
        │  for a project slot.                                     │
        │                                                          │
        │  WORK STANDING IN THE STREAM WHEN THIS RUN STARTS        │
        │  ( ) Leave it.  (•) Commit it first.  ( ) Commit, push.  │
        │                                                          │
        │                             [ Cancel ]  [ Implement ]    │
        └──────────────────────────────────────────────────────────┘
```

After current work creates a stream from the branch checked out now:

```
        ┌─ ↥  Implement "Run logs" ──────────────────────────── ✕ ─┐
        │  WHERE THE RUN WORKS                                     │
        │  ┌────────────┬────────────┬────────────┬────────────┐   │
        │  │  Running   │▓▓▓▓After▓▓▓│  Factory   │    Work    │   │
        │  │   stream   │current work│ work queue │  directly  │   │
        │  └────────────┴────────────┴────────────┴────────────┘   │
        │  NAME                                                    │
        │  ┌────────────────────────────────────────────────────┐  │
        │  │ Run logs                                           │  │
        │  └────────────────────────────────────────────────────┘  │
        │  The run starts from main. The pull request will target  │
        │  main. The run is queued and starts in queue order when  │
        │  a project slot is free.                                 │
        │                             [ Cancel ]  [ Implement ]    │
        └──────────────────────────────────────────────────────────┘
```

Factory work queue adds the change as ad-hoc work and starts no run:

```
        ┌─ ↥  Implement "Run logs" ──────────────────────────── ✕ ─┐
        │  WHERE THE RUN WORKS                                     │
        │  ┌────────────┬────────────┬────────────┬────────────┐   │
        │  │  Running   │   After    │▓▓Factory▓▓▓│    Work    │   │
        │  │   stream   │current work│ work queue │  directly  │   │
        │  └────────────┴────────────┴────────────┴────────────┘   │
        │  NAME                                                    │
        │  ┌────────────────────────────────────────────────────┐  │
        │  │ Run logs                                           │  │
        │  └────────────────────────────────────────────────────┘  │
        │  This choice approves the item for the factory. It shows │
        │  in the work queue.                                      │
        │                       [ Cancel ]  [ Add to the queue ]   │
        └──────────────────────────────────────────────────────────┘
```

Work directly names the worktree and asks nothing else:

```
        ┌─ ↥  Implement "Run logs" ──────────────────────────── ✕ ─┐
        │                                                          │
        │  WHERE THE RUN WORKS                                     │
        │  ┌────────────┬────────────┬────────────┬────────────┐   │
        │  │  Running   │   After    │  Factory   │▓   Work   ▓│   │
        │  │   stream   │current work│ work queue │▓ directly ▓│   │
        │  └────────────┴────────────┴────────────┴────────────┘   │
        │                                                          │
        │  The run works in acme-platform-main, on branch          │
        │  feature/new-window, and commits there. Edits you make   │
        │  in that worktree while it works are part of the commit. │
        │  /Users/me/dev/acme-platform-main                        │
        │                                                          │
        │                        [ Cancel ]  [ Implement here ]    │
        └──────────────────────────────────────────────────────────┘
```

- Layout notes: the dialog is one modal window over a backdrop, with a head carrying the draft's name and a close control, a body, and an action row at the foot. The body scrolls on its own where the window is short, and the action row stays reachable at every window height. The destination toggle fills the width of the body, and the chosen segment shows by fill and by weight. What is asked reads top to bottom in the order it is answered: the destination first, then the fields of that destination, then — for a waiting stream run — what the run does with standing work in it, then the message that commit takes. The busy statement stands with the stream control it is about, and the message field stands under the positions that commit. A refusal renders above the action row and moves no answer.

## UI contract boundary

**Owned by the UI**: which destination and which stream are proposed first, the preselection of a followed run's place and its statement, the default of the commit message and when it is replaced, the fields of **After current work** and of **Factory work queue**, the wording of the **Work directly** statement and its disabled reasons, whether the standing-work choice is asked, the wording of the three positions, of the busy-stream statement and of the full-limit statement, the enablement of the confirm, the inline rendering of every refusal, the wording of the Docker socket refusal and the Error toast that goes with it (GSD-FR-BXKR), the stage agent lines and the inline rendering of a protocol backend refusal (GSD-FR-YDJG, GSD-FR-RMIL), and the dismissal routes.

**Delegated to backend (abstract)**:
- `list_work_streams`
- `create_work_stream`
- `"add factory adhoc item (draft id, name, openspec change)"` (`add_factory_adhoc_item(draft_id, name, openspec_change?)`), owned by `../core/FOR-factory-orchestrator.md`
- `list_worktrees_and_branches`
- `preflight_direct_graduation`
- `start_graduation`
- `start_direct_graduation`
- `get_openspec_status`
- `get_graduation_capacity`
- `list_graduation_queue`
- "get project agentic stage integrations" (`get_project_agentic_stage_integrations`), owned by `../core/AIC-agentic-integrations.md`

## Non-functional requirements
- Opening the dialog costs one stream listing, one capacity read, one queue read and one OpenSpec status read. It reads no working copy until **Work directly** is chosen, and then one status read. It computes no change set.
- The dialog holds nothing that outlives it: a dismissal keeps neither the stream, nor the standing-work choice, nor the message, and the next opening rests where the first one did. A stream the dialog created is the one exception, being a stream of the project.
