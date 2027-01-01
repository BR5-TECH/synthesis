# Edit destination

**Spec code:** `EDN`
**HLD:** DR-4, ST-6

## Intent
An agent proposes edits of a file in a conversation of the project, and the author accepts them. The **destination** says where an accepted edit is written: the active worktree, another worktree of the project, a work stream, or the branch of a task. An HLD edit often belongs to a task, and it must reach the main branch in the pull request of that task. So the module finds the destination that fits, says it before the author accepts, and lets the author select another one at each time. It never stops the author: where no destination fits, the author chooses from all of them. Out of scope: the proposal and its transaction (`PCP-prompt-change-proposals.md`), the dialog (`../ui/EDR-edit-redirect.md`), the destination of typed edits (`ERS-edit-redirect-session.md`), the edits of a task, which reach the `synthesis` branch alone, and the edits of a drift check (`DRF-drift-checks.md`).

## Functional requirements
### The destination of a proposal
1. **EDN-FR-FGPQ** A **destination** is one of four kinds: `worktree` with the path of a worktree of the repository, `stream` with the id of a live stream, `task_start` with the id of a plan item or an ad-hoc item, or with `task:` and the id of a task that is no item of the plan, and `active`, the active worktree at the moment of the accept. The branch of a task is a `stream`.
2. **EDN-FR-GTGG** Each proposal of `PCP-prompt-change-proposals.md` has one destination at a time. `set_prompt_change_destination` records the choice of the author in the proposal. The choice holds for each later accept of that proposal, until the author chooses again or the destination is gone.
3. **EDN-FR-NTFF** With no choice, the destination is the first of these that exists: the active worktree where its branch is no main branch (per `GTC-git.md` GTC-FR-TTSV) or where the project has no repository; the task branch of the fitting task (EDN-FR-BKER); the stream of the edit redirect of the session (per `ERS-edit-redirect-session.md` ERS-FR-IABE). Else the proposal has none.
4. **EDN-FR-BKER** An **open task** is a task, a defect, or an ad-hoc item that is not merged and not dropped, and each other task of the project that is not archived. The branch of a task is the one that the Factory made for it, else the stream of its newest run that is not discarded. A stream with the runs of more than one task is a stream of the author: it keeps its name, and it fits where one of these tasks fits. A task that a run holds outside a stream has no start to wait for, so it is none. The **fitting task** is the one open task that a plan proposal of the same discussion and topic made or changed. Where there is none, it is the one open task of the plan that links an HLD part that the edits add or change. A part that holds a changed line is a changed part. A task that is no item of the plan fits by its topic alone.
5. **EDN-FR-HKXF** Where the rule of EDN-FR-BKER finds more than one task, or its task has no task branch, no task is the default. These tasks then stand first in the choices.
   - *Why:* the author said that the application gives options here and does not decide.
6. **EDN-FR-XJSX** A direct choice of the session for typed edits (ERS-FR-QPLG) is no destination of a proposal.
7. **EDN-FR-VAFA** `get_edit_destinations(proposal_id?)` returns the destination of the proposal with the reason of EDN-FR-NTFF that gave it, or null, and each choice: the open tasks with a task branch or with no branch yet, the live streams of the author, the other worktrees, and the active worktree. The fitting tasks stand first, and with no proposal no task fits. It writes nothing and reaches no network.
8. **EDN-FR-PHMD** Each choice carries its name, its branch, whether a run works on it, whether it fits, and whether its branch is a main branch. A stream whose pull request is merged, a stream or a worktree whose folder is gone, a bare worktree, and the hidden worktrees of the application are no choices. A branch with no worktree is none.
9. **EDN-FR-QSCR** `set_prompt_change_destination(proposal_id, choice)` also takes `new_stream` with a name. It makes the stream on the terms of `ERS-edit-redirect-session.md` ERS-FR-IWPO and records it as the destination. It does not change the edit redirect of the session.
10. **EDN-FR-TSRK** A choice that names nothing returns `unknown_destination`, and one whose folder is gone returns `destination_missing`. Neither records anything. A `task_start` for an item that has a task branch is that branch, for a choice and for an accept. So an accept for a task that started a moment ago goes to its branch.

### The accept
11. **EDN-FR-FWKY** An accept uses the destination that the caller names, else the one of the proposal. Where there is none, it is refused with `destination_required`, and nothing is written and nothing is decided.
12. **EDN-FR-TMEN** Each edit is resolved against the file of the destination and is written there alone, in the transaction of PCP-FR-14. The active branch and the active worktree stay as they are where they are not the destination.
13. **EDN-FR-ZWZC** A write to a `stream` commits that one path on its branch, on the terms of `ERS-edit-redirect-session.md` ERS-FR-FNXP. A write to a `worktree` makes no commit.
14. **EDN-FR-QCMQ** The main branch write check of PCP-FR-RDSM runs on the branch of the destination, and only for the kinds `active` and `worktree`.
15. **EDN-FR-HICV** An accepted edit records where it is: the stream or the path of the worktree with the name of its branch, or the item whose start it waits for.
16. **EDN-FR-KLLN** The decision comment names each branch where accepted edits are, and each task whose start they wait for, where that is not the active worktree. Where only some of the accepted edits are there, it says how many.
   - *Why:* the agent reads the active worktree, and would report the accepted text as missing.
17. **EDN-FR-JNTL** After a write to a stream that a live and steerable run holds, the module adds one `after_step` entry of the author to its steering log (per `RST-run-steering.md` RST-FR-MWAE). The entry names the file and says that the author accepted this text, which the agent must keep. For another run it adds none, and the accept stands.

17. **EDN-FR-DZOC** Where the stream has an open pull request and no run works on it, the module then pushes the branch in the background, with no force. So the edit is in that pull request. A push that fails changes nothing of the accept, and emits `"edit push failed"`.

### With the task, when it starts
18. **EDN-FR-BUCE** An accept with the destination `task_start` writes no file. The edit is `accepted` and **waits** for the start of the item.
19. **EDN-FR-XHOI** At a start of the item, before its run works, the module writes each edit that waits for it, in the order of the accepts, and commits it. The place is the task branch (per `FOR-factory-orchestrator.md` FOR-FR-EHHU), the stream of a start by the author (per `GSU-graduation-start.md` GSU-FR-ELZO), or the active worktree for a direct run (per GSU-FR-SZTZ).
20. **EDN-FR-VITX** An edit that cannot be written then, because its text is not in the file, the branch has no folder, or the write fails, returns to `pending`. The start goes on. The proposal is open again and shows wherever an open proposal shows.
21. **EDN-FR-DLXK** An edit that waits for an item that is dropped, merged, archived, or gone returns to `pending`. The module looks for such edits when the decision inbox or the proposals of a file are read.
22. **EDN-FR-VERN** An undo of an accept whose edits wait moves them back to `pending` and writes no file.

### Records
23. **EDN-FR-KZAK** Each change of a destination, each write at a start, and each edit that returns to `pending` emits `"prompt change proposals changed"` (PCP-FR-17).
24. **EDN-FR-NQIS** Each operation logs through `LGC-logging.md` under the `backend` domain with the proposal id, the kind of the destination, the reason, and the error. No record holds a text of a file or a path outside the project.

## Contract surface

### Tauri commands
- `"get edit destinations"` → `get_edit_destinations(proposal_id?)` → `EditDestinations`. No side effect. Invoked by `../ui/EDR-edit-redirect.md`, `../ui/PCR-prompt-change-review.md`, and `../ui/DCC-decision-cards.md`.
- `"set prompt change destination"` → `set_prompt_change_destination(proposal_id, choice)` → `EditDestinations`. Side effects: the record of the proposal, one event, and for `new_stream` a stream, its branch, and its working copy. Invoked by `../ui/EDR-edit-redirect.md`.

### Events
- `"edit push failed"` — payload `{ name, branch, reason }`, where `reason` is a `pr_note` of `RPR` (EDN-FR-DZOC). `../ui/PCR-prompt-change-review.md` shows it.

### Internal
- `write_waiting_edits(item_id, stream_id)` — EDN-FR-XHOI. Called by `FOR-factory-orchestrator.md`.
- `write_edits_of_task(task_id, destination)` — EDN-FR-XHOI. Called by `GSU-graduation-start.md`.

### Payload shapes
```
EditDestination =                    // camelCase on the wire
  | { kind: "active" }
  | { kind: "worktree", path }
  | { kind: "stream", streamId }
  | { kind: "task_start", itemId }

EditDestinationChoice = EditDestination | { kind: "new_stream", name }

EditDestinations {
  selected,        // DestinationOption | null
  reason,          // "chosen" | "active_branch" | "task" | "session" | null
  options: DestinationOption[]
}

DestinationOption {
  destination: EditDestination,
  name,            // the task, the stream, or the folder of the worktree
  branch,          // null for a task with no branch yet
  is_task,
  fits,            // EDN-FR-BKER
  busy,            // a run works on it
  is_main
}

LandedAt {                           // on an accepted ledger row (EDN-FR-HICV), and as `elsewhere`
                                     //   on a proposal whose last accepted edit is not in the active worktree
  destination: EditDestination,      // never `active`
  name,
  branch
}
```

Errors are typed: `unknown_destination`, `destination_missing`, `destination_required`, and those of `create_work_stream`.

## Non-functional requirements
- The destination is ready before the author can read the edit. It costs one read of the Factory state, one of the streams, and one of the worktrees.
- An accept on a branch other than the active one never moves, checks out, or changes an open branch of the author.
