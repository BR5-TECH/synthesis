# Merge decision

**Spec code:** `MGD`

## Intent
The tab where the author reads the proof of delivery of a task and decides its merge into the base branch (per `docs/HLD.md` FA-18 and GR-7). Each write to a main branch needs the author, so a finished Factory task waits here. The tab shows the proof page that the run made, in a restricted viewer, beside the facts of the merge: the task branch, the commits, the review verdicts, and the checks. The author merges, sends the task back, or publishes the proof. A task that changes a git submodule writes to more than one main branch, and the tab names each write. Out of scope: the conflict resolution of a merge run, which stays with `GRU-graduation-runs.md`; the pull request window, which stays `CPR-create-pull-request.md`.

## Functional requirements
1. **MGD-FR-WNWC** The tab opens for one task from a `merge` item of the decision inbox (per `INB-decision-inbox.md`), from the work queue (per `WQU-work-queue.md`), and from the **Merge** step of `FRT-factory-run-tab.md`. A second open of the same task focuses the open tab.
2. **MGD-FR-CPMO** The tab's label is `Proof ·` and the task's HLD citation and id. Its header chip is `DOC`.
3. **MGD-FR-JLTK** The tab reads `"read proof (run_id)"` for the run that made the proof. The header names the proof's path and size.
4. **MGD-FR-FCUO** The proof renders in a **restricted viewer**: a frame that runs no script, loads no remote resource, and submits no form. A line above the frame says that the page is agent output and that scripts are off.
5. **MGD-FR-VNKF** A link in the proof page does not navigate the frame. Activating a link to the web opens it in the system browser after a confirmation that names the address.
6. **MGD-FR-VQTP** Where the run has no proof, the viewer area says that the proof is missing and offers **Make the proof again**, which invokes `"restart proof step (run_id)"`. The merge decision stays available.
7. **MGD-FR-LNQZ** **Open diff** opens the Changes panel in its branch mode against the base branch of the task (per `CHG-changes.md`).
8. **MGD-FR-EYSK** The **decision bar** at the foot of the tab names the question `Merge <title> into <base>?` and one fact line: the task branch, the base branch, the count of commits, the review verdicts as `review N of M ready`, and the state of the checks.
9. **MGD-FR-BDLI** The decision bar offers a **publication choice**: **Merge commit on <base>**, selected by default, and **Changes in base worktree**. The choice maps to the `publication` of `"merge factory task (item_id, publication)"`.
10. **MGD-FR-DQNE** The decision bar holds **Publish proof to Pages**, **Send back**, and the primary action **Merge into <base>**.
11. **MGD-FR-EZCM** **Merge into <base>** first reads `"get branch write guard (branch, refresh)"` for each main branch that the merge writes, and shows the confirmation of `MBW-main-branch-write.md` for each branch the guard does not hold as confirmed.
12. **MGD-FR-ANGW** After every write is confirmed, **Merge into <base>** invokes `"merge factory task (item_id, publication)"` once. A refusal with `main_branch_write_unconfirmed` shows the confirmation again (per `MBW-main-branch-write.md` MBW-FR-YSMC).
13. **MGD-FR-MJJU** A merge whose outcome is a conflict says in words that a merge run resolves the conflict in its own worktree and that the decision returns to the inbox after its review. The tab then shows the merge run's state.
14. **MGD-FR-EAYS** A completed merge says in words which branch it wrote and which task items it unblocks, and closes the decision bar. The tab stays open on the proof.
15. **MGD-FR-MWJB** **Send back** asks for a confirmation that says the task branch stays and a new run of the task starts, and then invokes `"start factory runs (item_ids, hold)"` for the task. It writes to no main branch.
16. **MGD-FR-MSOM** **Publish proof to Pages** invokes `"publish proof (run_id)"` after the confirmation of `MBW-main-branch-write.md` for the publication branch, and shows the address of the published page.
17. **MGD-FR-XSUG** Where a merge answer or a merge refusal names more than one write (per `../core/FOR-factory-orchestrator.md` FOR-FR-CIIC), because the task changes a git submodule (per `../core/GSM-git-submodules.md`), the decision bar lists one **write row** for each, in merge order, with its repository, its branch, its count of changed files, and its state.
18. **MGD-FR-ZQXT** For a merge with several write rows, the line under the rows says that the writes are not one atomic step, that an earlier write stays when a later one fails, and that a new merge writes only what is not merged.
19. **MGD-FR-YUGW** A merge whose later write failed after an earlier write completed marks the completed write row `merged` and the failed one `failed` with its reason in words (per `../core/FOR-factory-orchestrator.md` FOR-FR-QWBR). It says: "Nothing was reverted. A new merge writes only what is not merged."
20. **MGD-FR-LVQK** The tab re-reads the task on `"factory changed"`. A task that was merged or sent back in another surface closes the decision bar and says what happened.
21. **MGD-FR-MZKA** The tab hosts the docked Factory discussion of the surface `merge`, with the task as its subject (per `FFL-factory-floor.md`).
22. **MGD-FR-LFAV** The tab logs each merge, send back, and publication with the item id, the branch names, and the outcome, through `LOG-logs.md`.

## Wireframes
```
┌ Restricted viewer: agent output, scripts off ── .synthesis/proofs/<file>.html · <size> ── [Open diff] ┐ ┌ Discussion ─┐
│ ┌──────────────────────────────────────────────────────────────────────────────────────────────────┐ │ │ Sees: proof │
│ │ <proof page, rendered without scripts>                                                           │ │ │ · verdicts  │
│ │                                                                                                  │ │ │ · no source │
│ └──────────────────────────────────────────────────────────────────────────────────────────────────┘ │ │ code        │
│ Merge <title> into main?                                                                              │ │             │
│ task/<branch> → main · N commits · review 2 of 2 ready · checks pass                                  │ │             │
│ (•) Merge commit on main  ( ) Changes in base worktree                                                │ │             │
│                              [Publish proof to Pages] [Send back] [Merge into main]                   │ │             │
└───────────────────────────────────────────────────────────────────────────────────────────────────────┘ └─────────────┘

Submodule merge:
│ 1  Merge into <submodule> main   write to main   task/<branch> → <submodule>/main   N files       │
│ 2  Merge into <parent> main      write to main   task/<branch> → main   the pointer and the proof  │
│ Not atomic: if step 2 fails, step 1 stays merged. A new merge writes only what is not merged.      │
```
- Layout notes: the viewer frame fills the document column and scrolls inside itself. The decision bar sticks to the foot of the document column. Write rows use `diff`-style mono type for branch names. **Merge into …** is `btn--primary`; **Send back** is `btn--ghost`. The discussion column uses the split of `DDS-draft-discussion.md` DDS-FR-PNXR.

## UI contract boundary
- **Owned by the UI**: the restricted frame and its sandbox attributes, the link confirmation, the decision bar and its wording, the publication choice, the write rows, button enablement, and focus.
- **Delegated to backend (abstract)**:
  - `"get factory state"`, `"merge factory task (item_id, publication)"`, `"start factory runs (item_ids, hold)"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"read proof (run_id)"`, `"restart proof step (run_id)"`, and `"publish proof (run_id)"` — owned by `../core/POD-proof-of-delivery.md`.
  - `"get branch write guard (branch, refresh)"` and `"confirm main branch write (branch)"` — owned by `../core/GTC-git.md`, through `MBW-main-branch-write.md`.
  - The docked discussion's operations are those of `FFL-factory-floor.md`.

## Non-functional requirements
- The proof page is untrusted agent output. The viewer never gives it script, storage, or network access, and never renders it outside the restricted frame.
- The tab writes to a main branch only after the author's click and the write guard. No agent tool reaches the merge.
