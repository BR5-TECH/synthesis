# Merge decision

**Spec code:** `MGD`
**HLD:** FA-18, GR-7

## Intent
The tab where the author reads the proof of delivery of a task and follows its pull request to the target branch (per `docs/HLD.md` FA-18 and GR-7). A finished Factory task ends in a pull request, so it waits here until the pull request merges on GitHub. The tab shows the proof page that the run made, in a restricted viewer, beside the facts of the pull request: its number, its link, its state, the task branch, the target branch, the commits, the review verdicts, and the checks. The author merges the pull request, opens it, reads its state, sends the task back, or publishes the proof. Where the merge rule of the task is **Merge when green**, a green pull request merges on its own, and the tab shows how. Out of scope: the run and its pull request end, which stay with `../core/RPR-run-pull-request.md`; the pull request window, which stays `CPR-create-pull-request.md`.

## Functional requirements
1. **MGD-FR-WNWC** The tab opens for one task from the card of a merge (per `DCC-decision-cards.md`), from the side of the Dashboard (per `DSD-dashboard-side.md`), from the work queue (per `WQU-work-queue.md`), and from the **Merge** step of `FRT-factory-run-tab.md`. A second open of the same task focuses the open tab.
2. **MGD-FR-CPMO** The tab's label is `Proof ·` and the task's HLD citation and id, or the `AH-<n>` id of an ad-hoc item. Its header chip is `DOC`.
3. **MGD-FR-JLTK** The tab reads `"read proof (run_id)"` for the latest run of the task, which answers the stored proof that the run made. The header names the size of the proof.
4. **MGD-FR-FCUO** The proof renders in a **restricted viewer**: a frame that runs no script, loads no remote resource, and submits no form. A line above the frame says that the page is agent output and that scripts are off.
5. **MGD-FR-VNKF** A link in the proof page does not navigate the frame. Activating a link to the web opens it in the system browser after a confirmation that names the address.
6. **MGD-FR-VQTP** Where the proof of the run is missing, the viewer area says so and offers **Make the proof again**, which invokes `"restart proof step (run_id)"`. Where the run records no source task, or its task holds no proof of this run on this machine, the viewer area states why in words and offers no restart. The pull request bar stays available.
7. **MGD-FR-LNQZ** **Open diff** opens the **Commits** panel in its branch mode against the target branch of the run (per `CHG-changes.md`).
8. **MGD-FR-EYSK** The **pull request bar** at the foot of the tab states the pull request in words: `Pull request #N is open`, `is merged`, `is closed`, or `No pull request yet`. One fact line shows the task branch, the target branch, the count of commits, the verdicts as `review N of M ready`, and the checks.
8. **MGD-FR-XKAW** While the run is `waiting`, or works on an attempt of assisted work, the bar also states the wait reason and the attempts in the words of `GRU-graduation-runs.md` GRU-FR-PWAT.
8. **MGD-FR-LZFV** Where the run holds `behaviors` (per `../core/GRD-graduation.md` GRD-FR-NUSG), the bar states what the review found: `7 behaviors confirmed`, or `6 of 7 behaviors confirmed, 1 not clear`. The line opens and closes the list, which is closed at first. Each row has the behavior, its state in words, and its note. The rows that are not clear come first.
8. **MGD-FR-LMLD** The list is information. It disables no action, asks for no answer, and has no warning tone. A run with no `behaviors` shows no line.
9. **MGD-FR-IACG** The tab reads `"get run pull request (run id)"` for the latest run of the task when it opens and on `"graduation run changed"`. The number in the bar is a link. Activating it opens the pull request in the system browser on the terms of MGD-FR-VNKF.
10. **MGD-FR-DQNE** The bar holds **Publish proof to Pages**, **Send back**, **Read state now**, **Open pull request**, and the primary action **Merge**. **Open pull request** and **Merge** are disabled with their reason while the task has no open pull request.
10. **MGD-FR-JGMO** While the pull request is open, the bar shows the merge state of the task (per `../core/FMR-factory-merge-rule.md`) in words: `Ready to merge`, `Waits for <reason>`, or `Needs you: <reason>`, with one line for each further reason, and the rule: `Merges when green` or `Asks you`.
10. **MGD-FR-INYI** **Merge** on a green pull request invokes `"merge factory item (item_id, expected_head, accept_reasons)"` at once with the head of the shown state. The click is the decision of the author, so no further confirmation shows.
10. **MGD-FR-HZNK** Where the state is not green, the action reads **Merge anyway…**. It lists each reason and asks for a confirmation, and then sends these reasons. While a check runs, it is disabled with the reason `Checks run`. Where GitHub blocks the merge, it is disabled with that reason. A key that is still held from the action answers nothing, and `Escape` cancels.
10. **MGD-FR-AZOQ** A refused merge states the reason in words in the bar and reads the state again. `head_moved` says that new commits arrived and that the author must look again.
10. **MGD-FR-WMKV** A merged pull request also states who merged it: `Merged by the rule`, `Merged by you`, or `Merged on GitHub`.
11. **MGD-FR-ANGW** **Read state now** invokes `"refresh run pull request (run id)"` and shows the state that it returns. A read that fails keeps the last state and says so in words.
12. **MGD-FR-MJJU** A run with a `pr_note` shows the reason in words under the bar: no remote, the remote is not on GitHub, no GitHub token, the push failed, the creation failed, the GitHub App could not act, or the archive was refused. **Create pull request** invokes `"create run pull request (run id)"`.
13. **MGD-FR-EKHS** A pull request that reads `closed` says in words that it closed with no merge and that the task branch stays. The bar then offers **Create pull request** in place of **Merge** as its primary action.
14. **MGD-FR-EAYS** A pull request that reads `merged` says in words which target branch it merged into and which task items it unblocks. The bar then holds **Open pull request** and **Publish proof to Pages** alone. The tab stays open on the proof.
15. **MGD-FR-MWJB** **Send back** asks what is wrong, in one text field with the focus. It says that the task branch stays and that a new run corrects the work with this text. Its **Send back** is disabled while the text is blank. It invokes `"send back factory item (item_id, instruction)"`, and it writes to no main branch.
15. **MGD-FR-QHTL** A refused send back says the reason in words and keeps the question open with the text and the focus in it. **Cancel** closes the question, starts nothing, and gives the focus back to **Send back**.
16. **MGD-FR-MSOM** **Publish proof to Pages** invokes `"publish proof (run_id)"` after the confirmation of `MBW-main-branch-write.md` for the publication branch, and shows the address of the published page.
17. **MGD-FR-LVQK** The tab re-reads the task on `"factory changed"`. A task whose pull request merged, or that was sent back in another surface, updates the bar and says what happened.
18. **MGD-FR-MZKA** The tab hosts the docked Factory discussion of the surface `merge`, with the task as its subject (per `FFL-factory-floor.md`).
19. **MGD-FR-LFAV** The tab logs each state read, each pull request creation, each send back, and each publication with the item id, the branch names, and the outcome, through `LOG-logs.md`.

## Wireframes
```
┌ Restricted viewer: agent output, scripts off ── <size> ── [Open diff] ┐ ┌ Discussion ─┐
│ ┌──────────────────────────────────────────────────────────────────────────────────────────────────┐ │ │             │
│ │ <proof page, rendered without scripts>                                                           │ │ │ · verdicts  │
│ │                                                                                                  │ │ │ · no source │
│ └──────────────────────────────────────────────────────────────────────────────────────────────────┘ │ │ code        │
│ Pull request #<n> is open                                                                             │ │             │
│ task/<branch> → main · N commits · review 2 of 2 ready · checks pass                                  │ │             │
│ ▸ 6 of 7 behaviors confirmed, 1 not clear                                                             │ │             │
│                [Publish proof to Pages] [Send back] [Read state now] [Open pull request] [Merge]      │ │             │
└───────────────────────────────────────────────────────────────────────────────────────────────────────┘ └─────────────┘

Run with a note:
│ No pull request yet                                                                                    │
│ The remote is not on GitHub. The branch is pushed. Open the pull request by hand.   [Create pull request] │
```
- Layout notes: the viewer frame fills the document column and scrolls inside itself. The pull request bar sticks to the foot of the document column. Branch names use `diff`-style mono type. **Merge** is `btn--primary`; **Open pull request** is `btn--default`; **Send back** is `btn--ghost`. The discussion column uses the split of `DDS-task-discussion.md` DDS-FR-PNXR.

## UI contract boundary
- **Owned by the UI**: the restricted frame and its sandbox attributes, the link confirmation, the pull request bar and its wording, button enablement, and focus.
- **Delegated to backend (abstract)**:
  - `"get factory state"`, `"send back factory item (item_id, instruction)"`, and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.
  - `"merge factory item (item_id, expected_head, accept_reasons)"` — owned by `../core/FMR-factory-merge-rule.md`.
  - `"get run pull request (run id)"`, `"refresh run pull request (run id)"`, `"create run pull request (run id)"`, and the event `"graduation run changed"` — owned by `../core/RPR-run-pull-request.md`.
  - `"read proof (run_id)"`, `"restart proof step (run_id)"`, and `"publish proof (run_id)"` — owned by `../core/POD-proof-of-delivery.md`.
  - `"get branch write guard (branch, refresh)"` and `"confirm main branch write (branch)"` — owned by `../core/GTC-git.md`, through `MBW-main-branch-write.md`, for the publication of a proof.
  - The docked discussion's operations are those of `FFL-factory-floor.md`.

## Non-functional requirements
- The proof page is untrusted agent output. The viewer never gives it script, storage, or network access, and never renders it outside the restricted frame.
- The tab merges a pull request only through `FMR-factory-merge-rule.md`, on the click of the author. It writes to a main branch by itself only for the publication of a proof, after the click of the author and the write guard.
