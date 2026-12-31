# Graduation

**Spec code:** `GRD`
**HLD:** FA-6, GR-1, GR-2, GR-5, FA-22

## Intent
The backend module that turns a finished task prompt into committed work. A task is refined in conversation until its author judges the prompt ready (per `../ui/NAW-new-artifact.md`); **graduation** is what happens next. The prompt is captured as a snapshot, an execution agent is driven against a work stream's working copy until it reports the work finished, a fresh agent session reviews what it did, and the application commits the result onto the stream's branch. A run records the **target branch** it ends in: when a stream run completes, the application ends it in a pull request from the stream branch to that target (per `RPR-run-pull-request.md`). The same state machine also carries the **pull run**: when Git cannot settle the integration of a local branch with its upstream or with the default branch, a pull run drives an agent to resolve the conflicts, a fresh session reviews the result, and the application lands it on the local branch only after a `ready` review. The application enforces no shape on the work itself: what a change must contain is what the project's own instructions and skills say, read by the agent in the repository it stands in. The same machine also carries a **PR summary run**: one agent turn that reads the change of a head branch and returns a title and a description for its pull request, without a task, without a stream, and without changing a file. An **OpenSpec change run** (per `OCR-openspec-change-runs.md`) is a stream run with no task on an OpenSpec change that already stands on its stream: an apply run implements the tasks of the change and commits the work, and a rework run revises the change and gives the result to the author as a proposal. A task run that completes keeps the reviewer's **run summary** of its work, and a completed direct run keeps the **landing** of its work on its branch. A run works in one of three places: a work stream's working copy; for a **direct run**, the worktree that was active when the author confirmed, on the branch it held then; or, for a pull run and a rework run, an isolated worktree the run owns, so that no live branch and no live worktree is written before the author approves the result. This module owns the run's state machine, its durable checkpoint, the queues that decide which run writes a working copy and that stay held by a run that stopped before it completed, the durable history of every run the project has made, and the archive classification that history is filed under. Out of scope: the stream itself, and the Git integration that runs before any pull run exists and hands a conflict to one, which are `WKS-work-streams.md`'s and `GTC-git.md`'s; the pull request a stream run ends in, which is `RPR-run-pull-request.md`'s; the reconciliation of a stream update, which is `GRB-graduation-rebase.md`'s; and the loop that drives the agent turns, which is `../ai/GRL-graduation-loop.md`'s. "Graduation" is the internal name of an implementation (per `PVC-product-vocabulary.md` PVC-FR-HGTI).

## Functional requirements
1. **GRD-FR-QJHM** A run stands in exactly one state: `queued`, `working`, `reviewing`, `proving`, `awaiting_author`, `blocked`, `interrupted`, `waiting`, `completed`, `discarded`, or `failed`. The last three are terminal.
1. **GRD-FR-WTGN** A run is **`waiting`** while the pull request of its finished work is made or is `open` (per `RPR-run-pull-request.md` RPR-FR-SOHA, RPR-FR-KWCA). It holds its queue and no project slot. It is kept over an application relaunch.
1. **GRD-FR-DPQX** The work of a `waiting` run is done. A requirement that applies to a `completed` run for that reason applies to a `waiting` run too: the task lock and task status, send back, revert, landings, the proof, and the refusal of pause, discard, Continue and steering. The queue hold is the exception.
2. **GRD-FR-PZAK** Every stream run names the **work stream** it runs in, recorded once when the run is enqueued and never changed. The name outlives the stream: a run whose stream was deleted still names it (per `WKS-work-streams.md` WKS-FR-FJYN). A direct run names its pinned target (GRD-FR-BSNI) and names a stream only where that target is a stream's working copy.
3. **GRD-FR-BNTC** **One run holds a queue at a time.** A run holds its stream, or its pinned worktree, from its first dispatch until it is `completed` or `discarded`: in `working`, `reviewing`, `proving`, `blocked`, `awaiting_author`, `interrupted`, `waiting` and `failed`, for every reason. A `failed` pull run (GRD-FR-PUFC), a `failed` PR summary run (GRD-FR-CCHK), and a drift run with no turn that works (GRD-FR-DWAQ) hold none. The queue dispatches no other run while a run holds it, wherever that run stands in the order (GRD-FR-KKKN).
3. **GRD-FR-QWLP** **One loop works in a run and in a queue at a time.** A loop of this process holds its run and the run's queue from its claim until the loop returns, also after a command stopped its turn. A claim is refused while a loop of this process is still inside the same run or the same queue. When a loop returns, every queue is offered a dispatch again.
    - *Why:* A stopped turn can take seconds to end, and a second loop started in that time works in the same working copy as the first.
4. **GRD-FR-VLFO** The project keeps **one durable run order** holding every run it has made, except a queued run removed behind a discarded run (GRD-FR-EPWW). A new run is inserted at the latest end. Each queue is the subsequence of that order holding the queue's members, read from the earliest end. A queue belongs to one stream or to one ordinary worktree (GRD-FR-ZVNO).
4. **GRD-FR-KYFJ** A run order that exists and cannot be read refuses every write that changes it. The write returns an error, emits an `ERROR` record, and leaves the stored order as it is. Only a run order that does not exist reads as empty. Two writes of one project's run order never interleave.
5. **GRD-FR-EGWS** A queue that no run holds dispatches its **earliest eligible member**: the first member in `queued` whose auto-start is enabled. A queue that a run holds (GRD-FR-BNTC) dispatches no other member, and the holding run is not passed over, except on the terms of GRD-FR-HNDO. A direct run whose pinned worktree is not on its pinned branch is not eligible (GRD-FR-XRDY).
5. **GRD-FR-HNDO** A queue that only `waiting` runs hold dispatches a run that continues their work: a send-back run, an apply run or a rework run of the same stream. Every other member stays `queued`.
6. **GRD-FR-TKUR** Every run entering `queued` has `auto_start = true`. `set_graduation_auto_start(run_id, enabled)` is accepted from `queued` alone. Disabling keeps the run in its place and makes it ineligible, so the scheduler passes it over and it blocks nothing behind it.
7. **GRD-FR-MDQZ** `pause_graduation_run(run_id)` is accepted while the run is doing agent work — `working`, `reviewing`, or `proving` — and is refused elsewhere with `run_state_not_permitted` naming the state. It cancels the turn through the one cancellation path (per `../ai/GRL-graduation-loop.md` GRL-FR-ZDKP), persists the checkpoint, and keeps the queue and the project slot held (GRD-FR-BNTC). The interruption reason stays `author_pause` after the stopped turn returns.
7. **GRD-FR-HRXA** A loop whose turn a command stopped keeps the reason that command recorded. Where the run still rests on that stop, the loop completes it with what became of the turn's work (GRD-FR-SWOJ). Where a later command moved the run on, the loop writes no state and adds only the commit of the stopped turn to the stored record.
7. **GRD-FR-PDNY** A turn whose container the executor could not confirm removed (`../tools/EAC-execute-agent-cli.md` EAC-FR-26, EAC-FR-ZVRP; `DVC-devcontainer-environment.md` DVC-FR-TQHM) rests the run `blocked` with the code `agent_container_running`, whatever the turn answered and whatever state a later command wrote (GRD-FR-HRXA). Nothing of the turn is committed, and the run resumes at the phase it stopped in. A discarded run stays discarded.
    - *Why:* A container that still runs writes in the working copy, and a new turn beside it is a second agent in the same work.
7. **GRD-FR-HWKB** Where the turn that GRD-FR-PDNY rests is a `work` or `merge_work` turn that returned `completed`, and no command stopped it, the checkpoint keeps its answer as `kept_answer`: the response, the session, the Git tree of the working copy as the turn left it, the escalation of the tool form that was open, and the answers the author gave after its wait. The answer of every other turn is not kept, and that turn runs again after Continue.
    - *Why:* A completed work turn can hold an hour of work and the questions for the author. A review is not kept, because a container that still runs can change the work after the review read it.
7. **GRD-FR-VTQS** The first step of a run continued with a `kept_answer` settles that answer as the answer of its turn, and dispatches no turn for it. An escalation in it rests the run `awaiting_author` with its questions. Any other answer goes to the check gate and the review. The answer is settled once, and it adds nothing to `work_turns` or to the used total time. The check trees it sets (per `../ai/GRL-graduation-loop.md` GRL-FR-ICGH) are the kept tree. Where no tree was kept, it changes no check tree.
7. **GRD-FR-KSMB** A run moves into `working` or `reviewing` only from `queued`, `working` or `reviewing`, and into `proving` only from `reviewing` or `queued`. A move into agent work from any other state is refused and changes nothing.
7. **GRD-FR-JSKF** In-process `restart_live_turn(run_id, text)` stops the live turn of a run and starts the same phase again. It stops as GRD-FR-MDQZ does, with the reason `maintainer_restart`, and continues as GRD-FR-CYIB does. It refuses with `run_state_not_permitted` a run with no live turn, and one that waits for an answer or a permission of the author.
7. **GRD-FR-IYYT** The run keeps its queue, its slot, its pass, and its used total time over the restart. The text goes to the next work turn as a delivered steering entry of the Maintainer (per `RST-run-steering.md` RST-FR-SDEN). Where the turn cannot be started again, the run rests `interrupted`, and the author can continue it. The operation returns whether the run goes on.
8. **GRD-FR-CYIB** `continue_graduation_run(run_id)` is the one operation behind **Continue** and **Resume**. Against an interrupted or blocked run it retries at once and clears the blocker but not its repeat count. Against a spent pass budget it resets that budget alone and resumes from the checkpoint (per `../ai/GRL-graduation-loop.md` GRL-FR-XBUE, GRL-FR-CZBT). Against a pull run whose pinned tip moved it is accepted, and the dispatch that follows restarts the merge (GRD-FR-XHSE); against a pull run `blocked` at the apply whose tip stands it retries the apply alone (GRD-FR-JSBE). It also sets `auto_start` for an author-paused run. A held run keeps its queue and slot (GRD-FR-KKKN, GRD-FR-TNVD).
8. **GRD-FR-TNVD** A Continue, a Resume or an answer that is accepted while the loop of the stopped turn has not returned moves the run to `queued`. The run is dispatched when that loop returns (GRD-FR-QWLP).
9. **GRD-FR-RHNP** `reorder_graduation_run(run_id, expected_position, new_position)` moves one run within **its own** queue. Positions index that queue from its earliest member as zero. A stale `expected_position` is refused with `queue_position_stale` carrying the index the run holds.
10. **GRD-FR-WSXA** The operations that settle order, membership and eligibility — pause, resume, auto-start, reorder, and a discard or a revert that removes runs (GRD-FR-QCZF) — are serialized against each other and against dispatch, under one exclusive hold on the project's store. Each reads, checks its precondition, writes, and only then emits.
11. **GRD-FR-JOFE** A run carries an **archive state independent of its lifecycle state**. `archive_graduation_run` and `unarchive_graduation_run` are accepted from every state, are idempotent, and change nothing else: not the run's state, its queue place, its stream, or its observability.
12. **GRD-FR-LGDV** A run's record is the project's durable history. `list_graduation_queue` and `get_graduation_run` answer for every run the project holds in its run order, terminal runs included, with the complete record of each. A record survives an application restart and the deletion of the stream the run ran in.
13. **GRD-FR-FTBQ** `start_graduation(task_id, stream_id, standing_work, standing_work_message, openspec_change?)` captures the task's prompt, its name, and the checksum of the prompt bytes as a `CapturedGraduationInput`. The capture is a snapshot copy, taken once and immutable for the run's life. A later edit of the task changes no run, queued or running, and no other run.
   - *Why:* A run answers the prompt as it stood when the author judged it finished, so an edit made afterwards is a different prompt and belongs to a different run.
14. **GRD-FR-DXWL** A task a **non-terminal** run holds is locked, and the lock is enforced in task storage rather than trusted to a caller (per `DRS-task-storage.md` DRS-FR-19). A task with any `completed` run is not deletable.
15. **GRD-FR-JGEC** A GitHub-shadow task (per `DRS-task-storage.md` DRS-FR-XDWS) graduates on the terms of every other task. A run that commits makes it report `graduated` (DRS-FR-EZDB), and no run changes or reads the GitHub issue the task names (per `GPP-github-polling.md` GPP-FR-CRWY). The pull request of the run names the issue, so GitHub closes it at the merge (per `RPR-run-pull-request.md` RPR-FR-WPXG).
15. **GRD-FR-LKGC** A **propose run** is a stream task run whose record carries `openspec` data: the phase `propose` and the name of the OpenSpec change it writes, taken at enqueue from `openspec_change` (per `GSU-graduation-start.md` GSU-FR-MIVF). Every requirement of a task run holds for it, except where `../ai/GRL-graduation-loop.md` names a propose run.
15. **GRD-FR-SYHE** A completed propose run commits like every task run (GRD-FR-ARLT), so its task reports `graduated` (per `DRS-task-storage.md` DRS-FR-20). `get_task_graduation` returns that run with its `openspec` data, which is the link from the task to its change.
15. **GRD-FR-UJII** A run that rests `blocked` on an OpenSpec failure keeps its queue and its project slot. Its blocker codes are `openspec_validation_unavailable` (per `../ai/GRL-graduation-loop.md` GRL-FR-KDYL, GRL-FR-AGOA) and `openspec_image_cli_unavailable` (per `OFP-openspec-failure-policy.md` OFP-FR-XBNJ). Continue clears a kept `failed` CLI check and repeats the step: the review gate or the image probe (OFP-FR-TBHX).
15. **GRD-FR-KZBS** An **OpenSpec change run** (per `OCR-openspec-change-runs.md` OCR-FR-VHQW) is a stream run with no task. It takes no task lock (GRD-FR-DXWL), makes no task report `graduated` (GRD-FR-SYHE), and has no standing-work message (GRD-FR-RJFC). Its commit message, statistics, run summary, restart, and label are those of OCR, in place of GRD-FR-PQMX, GRD-FR-NHRY, GRD-FR-UUGP, GRD-FR-ZAMI, and GRD-FR-ZHNV.
15. **GRD-FR-YBUM** The run records the stream branch's revision as its **base commit** when its first turn is dispatched, before the container starts. Every commit of the run is measured from it. A pull run records its merge snapshot commit (GRD-FR-KZPT), a rework run its seed commit (`OCR-openspec-change-runs.md` OCR-FR-SSAI), and an apply run after a plan update its plan base (`OPU-openspec-plan-updates.md` OPU-FR-NQBK). A branch update of the run moves the base commit (`RBU-run-branch-update.md` RBU-FR-JQXU).
16. **GRD-FR-HQPD** What a run does with work standing uncommitted in its stream when it is dispatched is the `standing_work` choice recorded when the run was enqueued. `keep` commits nothing. `commit` commits those paths as the author's own commit, which becomes the run's base commit. `commit_and_push` commits them the same way. A pull run's choice is `keep` and it runs no standing-work step.
17. **GRD-FR-RJFC** A commit the standing-work choice makes takes the `standing_work_message` recorded with the choice. A run that carries none commits under its own name, which is the task name its captured input holds.
18. **GRD-FR-PXVJ** A run whose choice is `commit_and_push` pushes the stream branch to the project's primary remote before its first turn starts (per `GTC-git.md` GTC-FR-YHDU). A push the remote refuses does not change the run's state, does not stop the dispatch, and is not retried.
19. **GRD-FR-KDWA** The run records what the standing-work step did: the commit it made or none, and, where a push was asked for, whether the remote took it and the typed reason where it did not. The record is written before the first turn starts.
20. **GRD-FR-ARLT** A review that answers `ready` commits the work onto the branch of the run's working copy and moves the run to `completed`. The commit holds exactly the paths that differ from the base commit, and none that anything but the turn created after dispatch. Work whose tree equals the branch head's tree creates no commit, except where a branch update left a parent to record (`RBU-run-branch-update.md` RBU-FR-SFLC). A pull run and a rework run commit nothing at review (GRD-FR-AQNW, `OCR-openspec-change-runs.md` OCR-FR-ZNJT).
20. **GRD-FR-WQTN** Where the branch head already holds the reviewed tree and that head is the run's own abandoned-turn commit, a `ready` verdict rewrites that commit's message to the graduation message (GRD-FR-PQMX). The run records the rewritten revision in place of the abandoned one and moves to `completed`.
20. **GRD-FR-YTVE** Where the proof step applies (per `POD-proof-of-delivery.md` POD-FR-JUWC), a `ready` review moves the run to `proving` after the commit, in place of `completed`. The run moves to `completed` when the proof step ends.
20. **GRD-FR-PQMX** The **graduation message** is the message of the commit a `ready` verdict makes. For a direct run it is exactly the run's name, `input.draftName`, on one line with no body: each control character in the name is read as a space, and the result is trimmed. For an OpenSpec change run it is the message of `OCR-openspec-change-runs.md` OCR-FR-UZNC. For every other run it is the first non-empty line of the prompt, then a blank line, then `Implemented from the task "<task_name>".`. A direct run's empty name and any run's empty prompt line are each replaced by `Implementation run`.
20. **GRD-FR-NHYJ** A stream run records `target_branch`, and a run that has ended in a pull request or in a push only holds `pull_request` or `pr_note` (per `RPR-run-pull-request.md` RPR-FR-DKQQ, RPR-FR-AWLL, RPR-FR-WWSJ). Every run read returns the three fields.
20. **GRD-FR-BBNE** A task run, an OpenSpec change run and a direct run on a stream's working copy that reach `completed` start the pull request end of `RPR-run-pull-request.md` RPR-FR-SOHA. A run that the proof step covers starts it after that step ends (GRD-FR-YTVE). The end never moves a `completed` run to another state.
21. **GRD-FR-SWOJ** A turn that stopped without a review — cancelled, timed out, or ended by a failure — has whatever it wrote committed as an **abandoned turn**, marked as one in the commit message. A tree equal to the branch head's creates no commit, on the terms of GRD-FR-ARLT, and no commit holds an unresolved conflict (`RBU-run-branch-update.md` RBU-FR-ATKY). The run rests `interrupted` and keeps its queue and its project slot. A pull run and a rework run commit no abandoned turn: what the stopped turn wrote stays in the worktree the run owns, and the run rests `interrupted`.
    - *Why:* A shared stream cannot be discarded to clean up after a run, so the alternative to committing is a working copy that holds a stopped turn's writes unrecorded.
21. **GRD-FR-PUXO** An interrupted run records one **interruption reason**: `author_pause`, `application_shutdown`, `project_changed`, `execution_abandoned`, `log_persistence_failed`, `execution_timeout`, `agent_exited`, `agent_terminated`, `unreadable_answer`, `launch_failed`, `exchange_failed`, `maintainer_restart` (GRD-FR-JSKF), or `retryable_failure`. It also records when the run stopped and a short author-facing detail. `retryable_failure` names a stop whose cause was not recorded.
22. **GRD-FR-BLCR** `revert_graduation_run(run_id)` reverts the commits one run made, as new commits on the branch of the run's working copy, and rewrites no history. A commit with a target parent reverts on the terms of `RBU-run-branch-update.md` RBU-FR-IXGU. It is refused with `run_state_not_permitted` for a queued run and while the run is doing agent work (`working` or `reviewing`), and with `run_not_revertable` where the run made none and for every pull run. Reverting a `blocked`, `interrupted` or `awaiting_author` run moves it to `discarded` and removes the runs queued behind it (GRD-FR-QCZF).
22. **GRD-FR-TMFL** `revert_graduation_run` holds the index of the target's worktree for the whole revert (per `GTC-git.md` GTC-FR-19), and refuses with `revert_index_held` where another write holds it. It refuses with `revert_worktree_dirty` where uncommitted work of that worktree, staged or not, tracked or untracked, is at a path the revert changes, or at a folder that holds such a path or a file in its place. Uncommitted work at every other path does not refuse the revert and stays as it is. The check folder (per `../ai/GRL-graduation-loop.md` GRL-FR-DCKG) and the scratch folder of a plan update (per `OPU-openspec-plan-updates.md` OPU-FR-WINO) are never uncommitted work.
    - *Why:* A direct run reverts in the author's own worktree, which usually holds edits the app does not commit, such as a task's prompt (per `DRS-task-storage.md`). The move of GRD-FR-TXNE writes no file the author changed, so only the paths the revert writes can lose the author's work.
22. **GRD-FR-TXNE** A revert is all or nothing. Every revert commit is made before the branch moves, then the working tree, the index and the branch move once, to the last. That move writes no file that the author changed. Where one commit does not revert cleanly, the operation refuses with `revert_conflict: <first 12 characters of that commit>`, and the branch, the index, the working tree and the run stay unchanged. Where the move fails part of the way, the branch does not move, and each file the move wrote is put back, in the working tree and the index, as the head before the revert holds it. A file the author changed during the revert is kept. Where that put-back fails, the operation refuses with `revert_restore_failed`. Every refused revert writes one log record that carries the run id and the refusal code alone, at `ERROR` for `revert_restore_failed` and at `WARN` for every other code.
    - *Why:* A direct run reverts in the author's own worktree, so a half revert leaves conflict markers in the author's files.
23. **GRD-FR-EWTN** `discard_graduation_run(run_id)` is accepted from every state but `waiting`, `completed` and `discarded`, a `failed` run included. It is refused for a run that holds an `open` pull request. It cancels any turn in flight, moves the run to `discarded`, releases the queue and the project slot it held, removes the runs queued behind it (GRD-FR-QCZF, a drift run excepted), and unlocks the task. The cancelled turn commits nothing, and its work stays uncommitted in the working copy. It reverts no commit and removes no branch or working copy of a stream or of the author. A pull run that is discarded writes no branch and no live worktree, and reclaims what the run itself owns (GRD-FR-KZPT).
    - *Why:* A run nobody can discard is a captured prompt nobody can run again, and a failure is the case that most needs a second attempt.
24. **GRD-FR-RKWQ** A `failed` run, a pull run (GRD-FR-PUFC), a PR summary run (GRD-FR-CCHK), and a drift run (GRD-FR-DWAQ) excepted, holds its queue until the author discards it, and it holds no project slot. Every run behind it stays `queued`. `restart_graduation_run` against it is refused with `run_state_not_permitted`. The discard of a `failed` run ends it as `discarded` and removes the runs behind it (GRD-FR-QCZF).
24. **GRD-FR-QCZF** When a run that held its queue ends `discarded` — by `discard_graduation_run`, by `revert_graduation_run`, or by the discard of a `failed` run that holds its queue — every run queued behind it in that queue is removed (GRD-FR-EPWW), whatever its auto-start and kind. Runs ahead of it stay. The discard of a run that does not hold its queue removes no other run, and so does the discard of a drift run (GRD-FR-DWAQ).
    - *Why:* a drift check does not build on the check before it.
24. **GRD-FR-PUFC** A `failed` pull run holds neither its queue nor a project slot. The runs queued behind it are dispatched on the terms of every free queue. A new pull of the branch is accepted while the `failed` run stands.
    - *Why:* A pull run works in a worktree of its own, so its failure leaves no work in the stream that the next run could damage.
24. **GRD-FR-XAUK** A read of the queue releases each stream whose record names a `failed` pull run as its holder, and emits `"work streams changed"` where it released one.
24. **GRD-FR-EPWW** A **removed** run is deleted from the run history and the run order. It does not become `discarded`, is not archived, and offers no Restart. Its task is an active task again. Removal and discard are one step under the store hold of GRD-FR-WSXA. Then `"graduation queue changed"` is emitted and no notification is raised.
24. **GRD-FR-BSWV** A hold is read from the stored run, so it survives an application relaunch. A run the store holds in a state that holds its queue (GRD-FR-BNTC) still holds its queue and its project slot after the relaunch, whether or not a loop stands behind it.
24. **GRD-FR-ZAMI** `restart_graduation_run(run_id, stream_id, standing_work, standing_work_message)` is accepted from `discarded` alone and, for a run that is not a pull run, creates a **new run** over the discarded run's captured input, with its own id, place, checkpoint and observability. It records `restarted_from_run_id`, and the discarded run is not reopened. A discarded direct run restarts as a direct run (GRD-FR-PNMU). A discarded OpenSpec change run restarts on its own stream (per `OCR-openspec-change-runs.md` OCR-FR-SAVO). A pull run has no captured task input and is refused with `run_state_not_permitted` (GRD-FR-YTCR).
24. **GRD-FR-VKEN** A **send-back run** corrects the work of a `completed` run on the stream of that run, with `keep`. It records `sent_back_from_run_id`. Its captured prompt is the prompt of that run, then a statement that this work is committed on the branch and only the text that follows is to be corrected, then the author's text. It carries no `openspec` data.
24. **GRD-FR-JYQT** A send-back run of an apply run has no task. Its task name is the title of the apply run (per `OCR-openspec-change-runs.md` OCR-FR-FZVF). Its captured prompt starts with the statement that the OpenSpec change is implemented on the branch, in place of the prompt of the apply run.
24. **GRD-FR-WCPH** The subject of the commit of a send-back run is `Correct` and the name of the run. The author's text is not part of the message.
24. **GRD-FR-BWZO** `start_send_back_run(run_id, instruction)` takes the checks of `start_graduation` for the stream, the target branch, the write, and the image. A blank text is refused with `blank_instruction`. A run that is not a `completed` task run or apply run on a stream is refused with `run_state_not_permitted`. A refusal creates no run.
24. **GRD-FR-MXTR** `send_back_graduation_run(run_id, instruction)` sends back a run on a surface that shows runs. Where a task record of the Factory holds the run, it acts as `send_back_factory_item` for that item (per `FOR-factory-orchestrator.md` FOR-FR-KDSM). For every other run it acts as `start_send_back_run`. It returns the new run.
24. **GRD-FR-RHXD** A non-terminal run that holds the task refuses a send-back run with `task_locked_by_graduation`. The `graduated` status of the task does not refuse it, because the run it corrects holds that status.
24. **GRD-FR-UPGC** A restart of a discarded send-back run is a send-back run over the same captured input, on the stream of the discarded run, on the terms of GRD-FR-RHXD. It keeps `sent_back_from_run_id`. It reads none of the `stream_id`, `standing_work`, and `standing_work_message` that it is given.
25. **GRD-FR-XVUD** On the first read of a project's queue after launch, a run the store holds in `working`, `reviewing`, or `proving` with no loop behind it moves to `interrupted` with the reason `execution_abandoned`, and keeps the stream it held (per `WKS-work-streams.md` WKS-FR-LWEI). A run moved out of `reviewing` resumes at the review (per `GXD-graduation-execution.md` GXD-FR-ELUF), and a run moved out of `proving` resumes at the proof step (per `POD-proof-of-delivery.md` POD-FR-HERX). A run that a loop of this process is still inside is not moved, and a later read of the queue moves no run.
25. **GRD-FR-RMRS** A run that GRD-FR-XVUD or an application exit stopped, and that holds a remote turn session that is not read, continues by itself (per `REX-remote-execution.md` REX-FR-AUTO).
25. **GRD-FR-SVRS** In the service of a remote environment, each run that the end of the service stopped continues by itself at its next start (per `RNV-remote-environments.md` RNV-FR-STRT). A run that the author paused does not.
26. **GRD-FR-GMTX** A run reaching a terminal state reclaims **nothing of the stream**: no branch is deleted, no working copy is removed, and no commit is undone. A stream outlives every run that ran in it and is removed only by its own deletion. A pull run and a rework run reclaim what they own themselves, which is neither the stream nor a branch of the author (GRD-FR-KZPT, `OCR-openspec-change-runs.md` OCR-FR-FJFI).
26. **GRD-FR-LCWE** When a run completes, is discarded, or is reverted, the module deletes the run's exchange branch on the project remote (per `GBX-git-branch-exchange.md` GBX-FR-PZLR). The exchange branch belongs to the run, and is no branch of the stream or of the author. A failed delete changes nothing of the run.
26. **GRD-FR-UESX** A queue is **idle** when no run holds it (GRD-FR-BNTC), no member stands in `queued`, and this process has no claim on it for a run. When a run moves to `completed` or `discarded`, or a pull run moves to `failed`, and its queue is then idle, the module asks the executor to stop the queue's VM (per `../tools/EAC-execute-agent-cli.md` EAC-FR-LQRI). A run at rest holds its queue, so its VM keeps running.
27. **GRD-FR-NHRY** Every agent or model operation a run that has a source task performs is counted against that task. A pull run has no source task and writes no statistics line. An OpenSpec change run counts against its change (per `OCR-openspec-change-runs.md` OCR-FR-XIBE). When one finishes, this module appends one `agent_operation` line and one `token_usage` line for each provider-reported usage record (per `DSS-task-statistics-storage.md` DSS-FR-SVJU). Nothing is estimated.
28. **GRD-FR-KRTU** The interval recorded is the operation's actual execution and never anything else. Time a run spends queued, waiting for the author, blocked, or interrupted is not agent time and is recorded in no line.
29. **GRD-FR-OSCG** A run's two persisted log streams live in the run's own directory — `short_data_dir()/g/<run-id>/logs/activity.jsonl` and `.../logs/structured.jsonl` — and are retained for the lifetime of the run record (per `GRS-graduation-run-log-storage.md`).
30. **GRD-FR-IKVE** A required log stream that cannot be written stops the run before anything else happens. The run rests `interrupted` carrying the reason `log_persistence_failed`, and `continue_graduation_run` retries the pending writes first, before it attempts anything else.
31. **GRD-FR-EFAU** `"graduation queue changed"` carrying `{ project_key, stream_id, worktree_path }` follows every durable change to a queue. `stream_id` is empty for the queue of an ordinary worktree, and `worktree_path` is empty for a stream run. `"graduation run changed"` carrying `{ run_id, state }` follows every state change. Nothing is emitted before the change is durable.
32. **GRD-FR-TWMA** A project change and an application shutdown stop every running turn. The interruption each records carries `project_changed` or `application_shutdown` after the stopped turn returns. **A change of active worktree stops nothing**: a run works in its target's working copy. A dispatched direct run also prevents the change (`WTC-worktree-context.md` WTC-FR-FBJQ).
33. **GRD-FR-KVNZ** Every behaviour of this module is exercisable on a machine with no container runtime, no agentic CLI, no provider credential and no network. The state machine, the queues, the ordering rules, the refusals and the record are reached through the dispatch seam of `GXD-graduation-execution.md` alone.
34. **GRD-FR-WKMD** A run rests `awaiting_author` on an escalation, a review that did not settle, a spent pass budget (`../ai/GRL-graduation-loop.md` GRL-FR-XBUE), a spent total time (GRD-FR-SKLO), checks that did not pass (GRD-FR-PYJN), a plan rest (`OPU-openspec-plan-updates.md` OPU-FR-UOYJ), a rest of assisted work (`AWK-assisted-work.md` AWK-FR-YBNV), or a repeated blocker (GRL-FR-QZFB). Each other rest keeps its reason and holds no escalation. Every such run keeps its queue (GRD-FR-BNTC), and its project slot on the terms of GRD-FR-KKKN.
35. **GRD-FR-KQLD** `answer_graduation_escalation` appends the accepted answers to the run's decision ledger (per `GXD-graduation-execution.md` GXD-FR-NWSL). The ledger is part of the run record that every run read returns, survives a relaunch, an interruption, a resume and a Continue, and ends when the run completes or is discarded.
35. **GRD-FR-GGNZ** The run record carries `steering`, the run's steering log (per `RST-run-steering.md` RST-FR-VYNG), `live_turn` (per `GXD-graduation-execution.md` GXD-FR-LTVQ), `pending_permissions` (GXD-FR-PQRM), and `agent_notes` and `follow_ups` (per `RNF-run-notes-and-follow-ups.md` RNF-FR-HEJN). Every run read returns them. A stored run without them reads an empty log, a null `live_turn`, no pending permission, and no note or follow-up.
35. **GRD-FR-AZER** A run that GRD-FR-XVUD moves to `interrupted` holds no `live_turn` and no pending permission after the move, and its `queued` steering entries are `undelivered` (per `RST-run-steering.md` RST-FR-KCPL).

34. **GRD-FR-UTTX** A run records its **used total time**: the sum, in milliseconds, of the execution time of every turn it dispatched. Time the run spends `queued`, `awaiting_author`, `blocked` or `interrupted` is not added, and nor is the time a turn waits for an answer to a live escalation (per `GXD-graduation-execution.md` GXD-FR-WWDJ). A turn stopped at its effective timeout adds at least that timeout. The run record stores the value, so it survives an application restart.
34. **GRD-FR-SKLO** A run at rest on the total time limit records a **rest**: the reason `total_time_limit`, when it rested, the limit, and the used total time. `continue_graduation_run` against it clears the rest, resets the used total time alone, and resumes from the checkpoint (per `../ai/GRL-graduation-loop.md` GRL-FR-SPRE). A run with a rest is not a run whose pass budget is spent.
34. **GRD-FR-PYJN** A run whose check gate is spent (per `../ai/GRL-graduation-loop.md` GRL-FR-FGWT) records a **rest**: the reason `checks_not_passed`, when it rested, the cause, and each check that did not pass, with its name, whether it finished, and its exit status. Nothing goes to review and nothing is committed. The run keeps its queue, its project slot and its checkpoint.
34. **GRD-FR-OERK** `continue_graduation_run` against a run at rest on `checks_not_passed` clears the rest and the checkpoint's `check_gate`. It dispatches a fresh turn of the refused part in the same pass, which carries the check correction of the rest's cause and starts a new gate episode (per `../ai/GRL-graduation-loop.md` GRL-FR-LAVF). It resets neither the used total time nor the pass budget.
34. **GRD-FR-ZJHD** `continue_graduation_run` against a run in `awaiting_author` that holds an escalation is refused with `run_state_not_permitted` and changes nothing. Such a run moves on only by an answer (per `GXD-graduation-execution.md` GXD-FR-BJYT) or by `discard_graduation_run`. Against a run in another state that has not ended, Continue drops an escalation the record still holds and continues as for that state.
   - *Why:* a Continue without the answers runs the turn that asked again, which asks the same question again, but questions that no surface offers must not block a run.

35. **GRD-FR-BSNI** A direct run and a pull run record a **direct target**: the absolute path of the worktree, the branch it held when the author confirmed, and the worktree's name. It is written when the run is enqueued, never changed, and kept through queueing, pauses, interruptions, restarts and relaunch. A stream run carries none.
36. **GRD-FR-ZVNO** A direct run on an ordinary worktree belongs to that worktree's **durable queue**. A direct run on a stream's working copy belongs to that stream's queue, so stream runs and direct runs of one working copy share one order and one lock. Runs that share a working copy never work at the same time.
37. **GRD-FR-KKKN** A run holds one **project slot** while it holds its queue (GRD-FR-BNTC). The exceptions are a `failed` run, a `waiting` run, a drift run with no turn that works (GRD-FR-DWAQ), and the runs of `AWK-assisted-work.md` AWK-FR-FTYA and AWK-FR-YBNV. Stream runs and direct runs share the slots of one project-wide limit (per `PSS-project-settings-storage.md` PSS-FR-JRWC). A claim past the limit leaves a run that was never dispatched queued. A run that holds its queue takes no new claim.
38. **GRD-FR-XRDY** A direct run is dispatched only while its pinned worktree stands on its pinned branch. A run for which that is false stays `queued`, records a **target hold** naming both branches, and is dispatched when the branch is restored. It is never redirected to another worktree or branch. `continue_graduation_run` against it offers it a dispatch at once.
39. **GRD-FR-RFRU** A direct run records its base commit at first dispatch as the pinned branch's head and commits no standing work. Its commit at review holds every path that then differs from the base commit, including edits the author made in the worktree after confirmation.
40. **GRD-FR-VAUE** Every commit a direct run makes is made in the pinned worktree and only while that worktree stands on the pinned branch. Otherwise the run commits nothing and rests `blocked` with `direct_target_changed`. A commit cannot land on another worktree or branch.
41. **GRD-FR-PNMU** A restart of a discarded direct run creates a direct run on the discarded run's pinned worktree and branch. It takes no stream and no standing-work choice, and a later change of the active worktree does not change its target.
42. **GRD-FR-OYPY** A direct run is **dispatched** from its first dispatch until it is terminal. A direct run that holds its claim is dispatched from the claim, even before its run record is saved as dispatched. The run order index names each run's worktree, whether it is a dispatched direct run, and whether it is a pull run, so a guard learns of one without opening a run record.
43. **GRD-FR-NYSH** When the project has a free slot, the scheduler starts the **oldest eligible queued run in the project's run order**, taken across every queue. It skips a run that is not eligible (GRD-FR-EGWS, GRD-FR-XRDY) and a run whose own queue is held (GRD-FR-BNTC). A skipped run blocks no run of another queue.
43. **GRD-FR-XCTR** The scheduler starts a run only where the run also gets an executor (per `EXP-executor-pool.md` EXP-FR-PLAC). A run that gets none is skipped on the terms of GRD-FR-NYSH.
44. **GRD-FR-IJKV** A limit lowered below the number of held slots stops no run and is refused by no operation. The scheduler starts no run until the held slots are fewer than the limit. A limit raised offers every queue a dispatch at once.
45. **GRD-FR-KPET** Under `unlimited` the scheduler starts every eligible run whose own queue is free. The rule of one holding run for each queue (GRD-FR-BNTC) still holds, so two runs never write to one stream or one worktree at the same time.
46. **GRD-FR-KPNP** In-process `has_free_slot()` is true where a new run of a free queue would work at once: the held slots are fewer than the limit, `executors_full` is false, and the scheduler does not wait for credentials.
46. **GRD-FR-FSQF** After each pass of the scheduler that leaves a free slot, it calls `slot_freed` of `FOR-factory-orchestrator.md`, so the next item of the Factory starts.
46. **GRD-FR-GRHC** `get_graduation_capacity()` reports the limit, the number of held slots, and the ids of the queued runs that wait for a slot alone. A run waits for a slot alone when it is the earliest eligible member of its queue, no run holds that queue, and the limit is full. The report holds no run that waits for its own queue.
46. **GRD-FR-WXEC** The report also holds `waiting_for_executor`, the ids of the queued runs that wait for an executor alone: the limit is not full, and each other condition of GRD-FR-GRHC is met. `executors_full` says that no executor of the pool can take a run now. No run is in both lists.
47. **GRD-FR-ZHNV** A run that is executing is reported through `PRG-progress-reporting.md` as one in-flight operation of kind `graduation`. The operation's activation destination is `{ type: "graduation_run", runId }` with the run's id (per PRG-FR-KXQW). Its label is supplied by this module and names the run's title, the task's name for a task run, `merge.name` for a pull run, `Summarize <head>` for a PR summary run, and `Apply <change>` or `Rework <change>` for an OpenSpec change run.
    - A run is executing from the moment it enters `working`, `reviewing`, or `proving`, and the operation is registered at that moment. A run that enters one of them while it has an operation registers no second one.
    - The operation ends when the run enters any other state, `queued`, `awaiting_author`, `blocked`, `interrupted`, `waiting`, `completed`, `discarded`, or `failed` among them, and it ends as `finished` when the run enters `waiting` or `completed`, as `failed` when the run enters `failed`, and as `cancelled` in every other state the run leaves execution for.
    - A run in `queued` is waiting and a run in `awaiting_author` or `blocked` is waiting on the author or on a condition, so none of the three is reported as work in flight. The loop ending for any reason ends the run's operation, so no run's operation outlives its loop.
    - The operation is not scoped to a content root, because a run works in its target's working copy and a change of the active worktree stops nothing (GRD-FR-TWMA).
    - *Why:* The author watches concurrent runs in the status bar and follows one to the Runs panel, and a status bar that said a waiting run was working would report a machine as busy while nothing ran.
47. **GRD-FR-MRNQ** A run is a **pull run** when its record carries `merge` data (`GraduationMergeData`). The pull handoff of `GTC-git.md` GTC-FR-EGIP and GTC-FR-JVJT enqueues it in state `queued`. No other operation creates one. A run that carries no `merge` data is not a pull run.
48. **GRD-FR-VCTH** A pull run has **no task**. Its title is `Pull <upstream> into <branch>` or `Update <branch> from <default branch>`, recorded as `merge.name`. Its task id and task name are empty. Its `input.prompt` is one sentence that states the pull, and `input.prompt_checksum` is its sha256. It takes no task lock and writes no statistics line.
49. **GRD-FR-DLWB** A pull run belongs to the queue of its worktree or stream (GRD-FR-PQKY) and shares that queue's order and lock with every other run. It holds one project slot on the terms of GRD-FR-BNTC and GRD-FR-KKKN. Pause, auto-start, reorder, archive, discard, Continue and escalation answers apply to it as to every run.
50. **GRD-FR-KZPT** A pull run pins, at enqueue and again at each merge restart (GRD-FR-KCZW), the tips of its source ref and local branch (`streamTip`, `baseTip`), the merge base, and a **merge snapshot**: a commit of the Git merge of the two tips, with diff3 conflict markers in each unmerged path and the two tips as parents, kept under the private ref `refs/synthesis/merge/<run-id>`. The run owns a **merge worktree** at `short_data_dir()/g/<run-id>/mw/`, registered as `<run-id>-mw`, on the scratch branch `synthesis-work/merge-run/<run-id>`, seeded from the snapshot. The snapshot is the base commit (GRD-FR-YBUM). A terminal run removes all of them.
51. **GRD-FR-XHSE** Before every dispatch, a pull run checks that its local branch still stands at its pinned tip. A moved tip **restarts** the merge on the current tips (GRD-FR-KCZW) and writes no branch and no live worktree. `continue_graduation_run` and `answer_graduation_escalation` are accepted where the tip moved, and the dispatch that follows restarts the merge.
51. **GRD-FR-KCZW** A **merge restart** pins the current tip of the local branch, keeps the pinned source tip, and builds a new merge snapshot of the two on the terms of GRD-FR-KZPT. The merge data and the run's base commit become those of the new snapshot. The run keeps its id and its publication.
51. **GRD-FR-BHHZ** A merge restart **carries** the work of the merge worktree to the new snapshot. The carried tree is the three-way merge of the new snapshot and the merge worktree over the old snapshot. A path that this merge cannot settle takes the content of the new snapshot and is a **redo path**.
51. **GRD-FR-PZPW** The new pins, the restart entry and the carried tree of a merge restart are durable in one write of the run record, before the merge worktree changes. A dispatch that finds a carried tree the merge worktree does not hold writes it there first. The private ref keeps both the snapshot and the carried tree reachable. Ignored files stay.
    - *Why:* An old merge worktree measured against a new snapshot would read as a change that reverts the new commits.
51. **GRD-FR-VVFL** After a merge restart the run continues with a work turn, whatever phase it stood in, and a review judges the result before an apply. The restart starts the next pass where the current pass has a verdict, and opens a new pass budget window at the pass it stands in. It does not reset the used total time.
51. **GRD-FR-HYUN** A merge restart keeps the open findings, the decision ledger and the review history. It clears an open check gate, a saved answer correction, a blocker with its repeat count, and the saved session and the answers of a review turn. The decision ledger carries those answers to the work turn.
51. **GRD-FR-SQXC** Each merge restart appends an entry to `merge.restarts`: the instant, the pass that follows it, the old and the new tips, and the redo paths. The redo paths of an earlier restart stay in the new entry where no review gave a verdict between the two.
51. **GRD-FR-YQXE** A merge restart that finds the local branch already holds the pinned source tip moves the run to `completed` with `merge.result.published` as `already_merged`, no commit and no merged paths. It writes no branch and no worktree.
51. **GRD-FR-LXXH** A merge restart that cannot read a branch ends the run `failed` with `merge_branch_moved`. One that meets a conflict that involves a symbolic link or a submodule, or a path that is a file on one side and a directory on the other, ends the run `failed` with `unsupported_conflict`. Any other failure rests the run `blocked` with `merge_restart_failed` and keeps the merge worktree. Continue makes the restart again, or finishes one whose record is written (GRD-FR-PZPW).
52. **GRD-FR-AQNW** A pull run that receives a `ready` review **applies** its result before it completes. The apply takes the repository update guard (per `WKS-work-streams.md` WKS-FR-HLGN), verifies the pinned tip of the local branch, derives the result tree from the merge worktree (per `../ai/GRL-graduation-loop.md` GRL-FR-XNQU), and checks that no conflict marker stands in a path Git could not merge (GRL-FR-NDHW). It lands the result on the terms of `GTC-git.md` GTC-FR-VOXB and GTC-FR-YLTM, and needs no clean side. The run records `merge.result` and then moves to `completed`. A tip that moved before the apply restarts the merge (GRD-FR-XHSE), and the apply writes nothing. A pull run is `completed` only when its result is landed, or on the terms of GRD-FR-YQXE.
53. **GRD-FR-JSBE** An apply that cannot proceed leaves the run `blocked`, holding its queue and slot, with the blocker `merge_dirty_side` (the landing would overwrite an uncommitted path), `pull_rebase_unsettled` (GRD-FR-PRBZ), `merge_guard_held` or `merge_apply_failed`. The checkpoint records the resume phase `apply` (per `GXD-graduation-execution.md` GXD-FR-GMDI). A resume there dispatches no turn and spends no pass, and Continue retries the apply. A blocked apply leaves no partial result.
53. **GRD-FR-PLSB** A pull run's `merge` data carries a `pull` subject. The subject names the local branch, its source ref, the source kind `upstream` or `default_branch`, the worktree that holds the branch, and the strategy, `merge` or `rebase`. Its `baseBranch` is the local branch, its `streamBranch` the source ref, and its publication `commit`.
53. **GRD-FR-PQKY** A pull run records the direct target of the worktree in its subject (GRD-FR-BSNI). It belongs to that worktree's durable queue, or to the queue of the stream whose working copy that worktree is (GRD-FR-ZVNO).
53. **GRD-FR-PAPX** A pull run lands a `merge` strategy as one merge commit with the recorded message and the two pinned tips as parents, and records it in `commits`. A worktree that no longer holds the local branch ends the run `failed` with `pull_target_changed`. A recorded result on a run that is not `completed` is completed at the next dispatch, never applied twice.
53. **GRD-FR-PRBZ** A pull run with the strategy `rebase` replays the local commits onto the pinned upstream tip and answers each conflicting step from the result tree. A replay whose tree differs from the result tree, or that holds a conflict marker, leaves the run `blocked` with `pull_rebase_unsettled` and writes nothing. A landed replay records `merge.result` as `rebased` with the new tip.
54. **GRD-FR-YTCR** `restart_graduation_run` against a pull run is refused with `run_state_not_permitted`, and `revert_graduation_run` with `run_not_revertable`. A pull run holds no task and no standing work. Discard, pause, failure and a review that is not `ready` leave the local branch, the source ref and the worktree unchanged.
55. **GRD-FR-PFMD** A pull run exists from the moment its handoff is durable. A restart before that leaves no run, and the author starts the pull again. After it, a run found `working` or `reviewing` with no loop moves to `interrupted` with `execution_abandoned` on the first queue read (GRD-FR-XVUD), and Continue resumes it. That read also removes the merge worktree, registration, scratch branch and private ref of each ended pull run, and logs a failed removal.
56. **GRD-FR-BHCS** The title of a pull run is the name every listing of runs carries for it. `list_graduation_queue` and `get_graduation_run` answer for a pull run with its `merge` data, its pass history, its findings and its logs, as for every run (GRD-FR-LGDV). A pull run's `merge.result` is present from the moment it is `completed` and absent before.
57. **GRD-FR-KAKU** A run is a **PR summary run** when its record carries `pr_summary` data. It has no task and no stream. It takes no task lock, has no standing work, writes no statistics line, makes no commit, and makes no landing.
58. **GRD-FR-HMDW** `start_pull_request_summary(head, base, mode)` enqueues a PR summary run in `queued` in the queue `pr:<head>` and offers the project a dispatch. `mode` is `diff` or `combine`. A `head` or `base` that is not a branch returns `"unknown branch"`, and nothing is enqueued.
59. **GRD-FR-JAUJ** `start_pull_request_summary` is refused with `pr_summary_active`, carrying the run id, while the queue `pr:<head>` holds a run that is not terminal. A PR summary run holds its queue and one project slot on the terms of every run (GRD-FR-BNTC, GRD-FR-KKKN). Its title is `Summarize <head>`, recorded as `pr_summary.name`.
60. **GRD-FR-TYVT** At its first dispatch, a PR summary run pins the head tip and the merge base of the head and the base. Each turn stands in a disposable checkout at `short_data_dir()/g/<run-id>/ps-<nonce>/`, detached at the pinned head tip. The run removes the checkout and its registration when it is terminal. It changes no branch and no worktree of the author.
60. **GRD-FR-XKGC** A PR summary checkout follows `../ai/GRL-graduation-loop.md` GRL-FR-BIQX, GRL-FR-PQLM and GRL-FR-LYXG, with the directory `ps-<nonce>`, the earlier directory name `ps`, the registration `<run-id>-ps-<nonce>` or `<run-id>-ps`, and the scratch branch `synthesis-work/pr-summary/<run-id>`.
61. **GRD-FR-MACY** A `combine` run captures, at enqueue, the run summaries of `list_branch_completed_runs(head)` in landing order, skipping each run with no summary. A `combine` request when no run has a summary is refused with `no_run_summaries`, and nothing is enqueued.
62. **GRD-FR-SWHW** A turn that returns a valid `PullRequestSummary` (per `../ai/GRL-graduation-loop.md` GRL-FR-UNKD) completes the run and records the answer in `pr_summary.result`. Every other end of the turn ends the run `failed` with its typed cause, and no result is recorded.
63. **GRD-FR-CCHK** A `failed` PR summary run holds neither its queue nor a project slot, so a new one for the same head can start at once. A cancelled turn rests the run `interrupted`, and Continue dispatches the turn again from the start.
64. **GRD-FR-CQGB** Pause, Continue, discard, auto-start, reorder, and archive apply to a PR summary run as to every run. `restart_graduation_run` against it is refused with `run_state_not_permitted`, and `revert_graduation_run` with `run_not_revertable`.
64. **GRD-FR-VVZH** A run is a **drift run** when its record carries `drift` data. It belongs to one check of `DRF-drift-checks.md`. It has no task and no stream, on the terms of GRD-FR-KAKU, it makes no commit, and it works in the queue `drift`. So one drift run of the project works at a time. It holds this queue and a project slot only while a turn of it works.
64. **GRD-FR-LFVP** A drift run starts only when no other queued run is eligible (GRD-FR-NYSH) and `slot_freed` starts no item of the Factory (GRD-FR-FSQF).
64. **GRD-FR-GVUS** After each part, a drift run gives its project slot back while another eligible run or a ready item of the Factory waits for it. The run is then `queued`, keeps its place and its checkout, and goes on with its next part when a slot is free.
   - *Why:* the default limit is one run, and a check of a large project can take hours.
64. **GRD-FR-DWAQ** A drift run in each state but `working` holds neither its queue nor a project slot: `queued`, also after Continue, `interrupted`, `blocked`, `awaiting_author`, and `failed`. The discard of a drift run, in each state, removes no other run, and the next check then starts on the terms of GRD-FR-LFVP. Pause, Continue, discard, auto-start, reorder, and archive apply to it. Continue goes on with the first part that is not finished. A drift run that the end of the application or the close of the project stopped, or that GRD-FR-XVUD found, continues by itself on the first read of the queue, on the terms of GRD-FR-LFVP. One that the author paused waits for Continue. Restart and revert are refused as for a PR summary run (GRD-FR-CQGB).
    - *Why:* a drift run changes nothing and has the lowest priority, so while it rests no other work waits for it, and the author asked for it already.
64. **GRD-FR-PFSB** The checkout of a drift run stands at `short_data_dir()/g/<run-id>/dr-<nonce>/` with the scratch branch `synthesis-work/drift/<run-id>`, on the terms of GRD-FR-XKGC. All turns of the run use it, one after the other. A run that continues in a new process, or after a container that could not be removed (GRD-FR-PDNY), makes a new one at the same commit.
65. **GRD-FR-UUGP** A task run, an OpenSpec change run, and a direct stream run record in `run_summary` the **run summary** of the review that ended the loop (per `../ai/GRL-graduation-loop.md` GRL-FR-TKOD), when they complete. A review with no valid summary leaves `run_summary` empty and changes nothing else. Pull runs, PR summary runs, and direct runs with no stream record none.
65. **GRD-FR-NUSG** A run records in `behaviors` the latest list that a review of the run gave (per `../ai/GRL-graduation-loop.md` GRL-FR-BBYM). A review that gives no entry, or a list that cannot be read, leaves `behaviors` as it is and changes nothing else.
66. **GRD-FR-PXQN** A **landing** records that the work of a completed run is on a branch: the branch, a commit, and the time. A direct run records one when it completes, on its pinned branch, with its last commit. A run that made no commit records none.
68. **GRD-FR-BHFP** `list_branch_completed_runs(branch)` returns each completed run with a landing on the branch whose commit the branch tip reaches, oldest landing first. A run with a revert whose commit the branch tip reaches is left out, because its work is not on the branch. It reads local objects alone and writes nothing. A branch that does not exist returns `"unknown branch"`.
68. **GRD-FR-RVXK** `revert_graduation_run` (per GRD-FR-BLCR) records a **revert** in the run's `reverts`: the branch of the revert, its last revert commit, and the time. A run with a revert whose commit a branch tip reaches leaves the list of that branch (GRD-FR-BHFP).
69. **GRD-FR-WJLO** `start_graduation`, `restart_graduation_run`, `start_direct_graduation`, and the starts of `OCR-openspec-change-runs.md` run the main branch write check of `GTC-git.md` GTC-FR-JWOL before they enqueue anything: on the stream branch for a run that holds a stream, and on the pinned branch of a direct run. A run with a task takes no check on the active branch, because the tasks are stored on the `synthesis` branch and the run reaches the target branch through a pull request alone.
70. **GRD-FR-MOWZ** A run that started past the check of GRD-FR-WJLO makes its later commits, its revert (GRD-FR-BLCR), and a pull run its apply, with no further check, also after an application relaunch. The check covers the start, which is the moment the author decides.
71. **GRD-FR-LFRU** Graduation runs and their queue are held per open project, keyed by project id. Every command takes `project_id`, and every event carries it and goes to the window of that project only. A run of a project tab that is not in front continues, and a run that needs the user raises through that project's window (`../ui/NTF-notifications.md` NTF-FR-ZTGX).


## Contract surface

### Storage
Everything one run owns stands under `FSA-filesystem-access.md`'s `short_data_dir()`:

```
short_data_dir()/q/<project-key>.toml      the project's one run order
short_data_dir()/g/<run-id>/run.toml       the run record
short_data_dir()/g/<run-id>/logs/          activity.jsonl, structured.jsonl
short_data_dir()/g/<run-id>/rv-<nonce>/    a review turn's throwaway checkout
short_data_dir()/g/<run-id>/mw/            a pull run's merge worktree (GRD-FR-KZPT)
short_data_dir()/g/<run-id>/cw/            a rework run's rework worktree (OCR-FR-QUSP)
short_data_dir()/g/<run-id>/ps-<nonce>/    a PR summary turn's disposable checkout (GRD-FR-TYVT)
short_data_dir()/g/<run-id>/dr-<nonce>/    the disposable checkout of a drift run (GRD-FR-PFSB)
short_data_dir()/w/<stream-id>/            the stream's working copy (WKS)
```

A direct run's working copy is the author's own worktree and stands wherever that worktree does.

Each review and PR summary turn has its own `<nonce>` (`../ai/GRL-graduation-loop.md` GRL-FR-BIQX). A review checkout is registered as `<run-id>-rv-<nonce>` on the scratch branch `synthesis-work/review/<run-id>`. A PR summary checkout is registered as `<run-id>-ps-<nonce>` on the scratch branch `synthesis-work/pr-summary/<run-id>`.

A pull run also owns, in the repository, the scratch branch `synthesis-work/merge-run/<run-id>`, the worktree registration `<run-id>-mw`, and the private ref `refs/synthesis/merge/<run-id>` that keeps its merge snapshot reachable. Nothing of the three outlives the run (GRD-FR-KZPT).

`<project-key>` is the project key of `GSS-global-settings-storage.md` GSS-FR-18, so every worktree of one repository shares one run order. Nothing of this store is written into a project's `.synthesis/`, and none of it is committed.

### Tauri commands
- `start_graduation(task_id, stream_id, standing_work, standing_work_message, openspec_change?)` → `GraduationRun`
- `start_direct_graduation(task_id, expected_worktree, expected_branch)` → `GraduationRun` (per `GSU-graduation-start.md`)
- `preflight_direct_graduation()` → `DirectGraduationPreflight` (per `GSU-graduation-start.md`)
- `list_graduation_queue()` → `GraduationQueue`
- `get_graduation_run(run_id)` → `GraduationRun`
- `get_graduation_capacity()` → `GraduationCapacity`
- `get_task_graduation(task_id)` → `GraduationRun?`
- `continue_graduation_run(run_id)` → `GraduationRun`
- `pause_graduation_run(run_id)` → `GraduationRun`
- `set_graduation_auto_start(run_id, enabled)` → `GraduationRun`
- `reorder_graduation_run(run_id, expected_position, new_position)` → `GraduationQueue`
- `answer_graduation_escalation(run_id, answers)` → `GraduationRun`
- `answer_graduation_permission(run_id, request_id, option_id)` → `GraduationRun` (per `GXD-graduation-execution.md` GXD-FR-DMEX)
- `steer_graduation_turn(run_id, text, mode)` → `SteeringEntry` and `withdraw_graduation_steering(run_id, steering_id)` → `SteeringEntry` (per `RST-run-steering.md`)
- `revert_graduation_run(run_id)` → `GraduationRun`
- `discard_graduation_run(run_id)` → `GraduationRun`
- `"send back graduation run (run_id, instruction)"` → `send_back_graduation_run(run_id, instruction)` → `GraduationRun` (GRD-FR-MXTR)
- `restart_graduation_run(run_id, stream_id, standing_work, standing_work_message)` → `GraduationRun`
- `archive_graduation_run(run_id)` / `unarchive_graduation_run(run_id)` → `GraduationRun`
- `start_pull_request_summary(head, base, mode)` → `GraduationRun` (GRD-FR-HMDW)
- `list_branch_completed_runs(branch)` → `[BranchCompletedRun]` (GRD-FR-BHFP)
- `get_run_pull_request(run_id)`, `refresh_run_pull_request(run_id)` and `create_run_pull_request(run_id)` → `RunPullRequestStatus` (per `RPR-run-pull-request.md`)
- `start_change_apply(stream_id, change)` → `GraduationRun` and `start_change_rework(stream_id, change, instruction)` → `ChangeReworkStart` (per `OCR-openspec-change-runs.md`)
- `restart_proof_step(run_id)` → `GraduationRun`, `read_proof(run_id)` → `{ html, size, runId, runName }`, and `publish_proof(run_id)` → `{ url }` (per `POD-proof-of-delivery.md`)

### Events (Tauri event bus)
- `"graduation queue changed"` — `{ project_key, stream_id, worktree_path }`
- `"graduation run changed"` — `{ run_id, state }`; also emitted when `pull_request` or `pr_note` of a run changes (per `RPR-run-pull-request.md` RPR-FR-ONCM)
- `graduation-steering-changed` — `{ run_id, steering_id, state }` (per `RST-run-steering.md` RST-FR-NUZP)

### Record shapes
```
GraduationRunState =
    "queued"            // waiting for its queue to be free, or for a project slot
  | "working"           // a work turn holds the stream
  | "reviewing"         // a review turn is judging what the work turn wrote
  | "proving"           // the work is committed; the proof turn is writing the proof of delivery (POD)
  | "awaiting_author"   // an escalation, or a review that did not settle; holds its queue
  | "blocked"           // a condition the author clears; holds its queue
  | "interrupted"       // stopped; GraduationInterruption says why; holds its queue
  | "waiting"           // the work is done and its pull request is made or open; holds its queue, no slot
  | "completed"         // terminal: the work is committed on the stream, or a pull run's result is landed
  | "discarded"         // terminal
  | "failed"            // terminal; holds its queue, and no slot, until discarded; a pull run and a
                        //   PR summary run hold neither (GRD-FR-PUFC, GRD-FR-CCHK)

CapturedGraduationInput {
  draftId, draftName, prompt, prompt_checksum, captured_at
}

StandingWork =
    "keep"              // the run works on top of what stands in the stream
  | "commit"            // commit it first, under a message naming the author
  | "commit_and_push"   // commit it first, then push the stream branch

StandingWorkOutcome {
  commit?,                       // the revision the standing work was committed as
  pushed?,                       // null where the choice asked for no push
  push_failure?                  // { code, message }; the run is not stopped by it
}

DirectTarget {
  worktree_path,                 // GRD-FR-BSNI; absolute
  worktree_name,                 // the directory's basename
  branch                         // the branch pinned at confirmation
}

TargetHold {
  code,                          // "target_branch_changed"
  expected_branch,
  actual_branch?                 // absent where the worktree is detached or gone
}

GraduationInterruptionReason =   // GRD-FR-PUXO
    "author_pause" | "application_shutdown" | "project_changed"
  | "execution_abandoned" | "log_persistence_failed"
  | "execution_timeout" | "agent_exited" | "agent_terminated"
  | "unreadable_answer" | "launch_failed"
  | "exchange_failed"            // GBX-git-branch-exchange.md GBX-FR-BFVX
  | "maintainer_restart"         // GRD-FR-JSKF; stands only until the turn starts again
  | "retryable_failure"          // the cause was not recorded

GraduationRest {                 // GRD-FR-SKLO, GRD-FR-PYJN, OPU-FR-UOYJ
  reason,                        // "total_time_limit" | "checks_not_passed" | "plan_update"
                                 //   | "plan_findings" | "plan_update_invalid"
                                 //   | "assist_attempt_limit" | "assist_repeated_failure"
                                 //   | "assist_stream_dirty" (AWK-assisted-work.md)
  at,                            // RFC 3339 UTC
  limit_ms?,                     // total_time_limit: the total time limit the run rested under
  used_ms?,                      // total_time_limit: the used total time when it rested
  cause?,                        // checks_not_passed: "record_missing" | "checks_unfinished"
                                 //   | "checks_red" | "work_failed"
  checks?,                       // checks_not_passed: [{ name, finished, exit_status }], each check
                                 //   that did not pass; empty where the answer held no record
  origin?, thread_id?, proposal_id?, set_id?,
  questions?, answers?, plan_reason?, findings?
                                 // the plan rests alone; the plan fields of OPU's contract surface
}

GraduationInterruption {
  reason,                        // GraduationInterruptionReason
  at,                            // RFC 3339 UTC
  detail,                        // GXD-FR-WJOW; author-facing, no file content
  resume_requested_at?
}

GraduationRun {
  id,
  stream_id, stream_name,        // GRD-FR-PZAK; empty for a direct run on an ordinary worktree
  direct_target?,                // DirectTarget; present on a direct run alone
  target_hold?,                  // TargetHold; GRD-FR-XRDY
  state,
  input,                         // CapturedGraduationInput
  standing_work,                 // GRD-FR-HQPD; chosen when the run was enqueued
  target_branch?,                // RPR-FR-DKQQ; the branch the run's pull request targets; recorded once
  pull_request?,                 // RunPullRequest of RPR-run-pull-request.md; RPR-FR-AWLL
  pr_note?,                      // PullRequestNote of RPR; set on a push only or a refused end (RPR-FR-WWSJ)
  merge?,                        // GraduationMergeData; present on a pull run alone (GRD-FR-MRNQ); holds
                                 //   openspecGate (OFP-openspec-failure-policy.md OFP-FR-AQDH)
  standing_work_message?,        // GRD-FR-RJFC; null takes the run's own name
  standing_work_outcome?,        // GRD-FR-KDWA; written at the first dispatch
  base_commit,                   // GRD-FR-YBUM; null before the first dispatch; the snapshot of a pull run
  commits,                       // the revisions this run created, in order
  auto_start,
  archived, archived_at,
  work_turns, review_turns,      // spent against the bounds of GRL
  turn_time_used_ms,             // GRD-FR-UTTX; the used total time, 0 for a new run
  rest?,                         // GraduationRest; GRD-FR-SKLO, GRD-FR-PYJN, OPU-FR-UOYJ
  assist?,                       // RunAssist; AWK-assisted-work.md AWK-FR-BVSO
  checkpoint,                    // GraduationCheckpoint; holds the optional pending_answers of GXD-FR-SDJY, the optional answer_correction { part, reason, resume, prior_findings? } of GRL-FR-HWLD,
                                 //   the optional check_gate { cause, step, resume } of GRL-FR-BVTS,
                                 //   the optional kept_answer { response, session, tree?, escalation?, late_answers } of GRD-FR-HWKB,
                                 //   the optional openspec_image_cli { version } of OFP-FR-WACS,
                                 //   the run's decisions (GraduationDecision[], GXD-FR-NWSL) and
                                 //   review_history (ReviewHistoryEntry[], GXD-FR-WRVH), both append-only,
                                 //   and its findings ledger (FindingRecord[], GXD-FR-MCKO)
  observability,                 // per GOB-graduation-observability.md
  escalation?,                   // the questions waiting on the author; also carries route
                                 //   ("envelope" | "result" | "tool", ESU-FR-05) and live_until
                                 //   (RFC 3339 UTC, while a tool-form call waits; GXD-FR-QPXW)
  steering,                      // SteeringEntry[] of RST-run-steering.md; GRD-FR-GGNZ
  live_turn,                     // LiveTurn | null; GXD-FR-LTVQ
  work_backend,                  // LiveBackend | null; GXD-FR-CFSM
  pending_permissions,           // PendingPermission[] of GXD-graduation-execution.md; GXD-FR-PQRM
  agent_notes,                   // AgentNote[] of RNF-run-notes-and-follow-ups.md; RNF-FR-HEJN
  branch_updates,                // BranchUpdate[] of RBU-run-branch-update.md; RBU-FR-MZEC
  follow_ups,                    // FollowUp[] of RNF-run-notes-and-follow-ups.md; RNF-FR-HEJN
  blocker?,                      // what blocks it and the act that clears it; an OpenSpec blocker also holds
                                 //   its cause, its detail (the CLI state of `cli_unavailable` and
                                 //   `openspec_image_cli_unavailable`), and its diagnostics (OFP-openspec-failure-policy.md OFP-FR-TBHX)
  interruption?,                 // GraduationInterruption; why it stopped
  restarted_from_run_id?,
  sent_back_from_run_id?,        // the completed run that a send-back run corrects (GRD-FR-VKEN)
  failure?,                      // { code, message, retryable }
  pr_summary?,                   // PrSummaryData; present on a PR summary run alone (GRD-FR-KAKU)
  drift?,                        // { name, check_id, commit?, part, parts }; present on a drift run alone (GRD-FR-VVZH):
                                 //   part is the one in work, counted from 1, and 0 in the scope step
  openspec?,                     // OpenSpecRunData of OCR: { phase: "propose" | "apply" | "rework", change,
                                 //   instruction?, thread_id?, requester?, proposal_id? }; a propose run
                                 //   (GRD-FR-LKGC) and an OpenSpec change run (GRD-FR-KZBS) alone
  run_summary?,                  // RunSummary; a completed run of GRD-FR-UUGP only
  behaviors,                     // [BehaviorCheck] of GRL; empty where no review gave one (GRD-FR-NUSG)
  proof,                         // ProofRecord of POD-proof-of-delivery.md; state "off" where the step does not apply
  landings,                      // [Landing]; empty until the run's work is on a branch (GRD-FR-PXQN)
  reverts                        // [Landing]; one per revert of the run (GRD-FR-RVXK)
}

RunSummary {
  title,                         // one line, never blank
  description                    // Markdown, never blank
}

Landing {
  branch,
  commit,                        // the full object id the branch must reach
  at                             // RFC 3339 UTC
}

PrSummaryData {
  name,                          // "Summarize <head>"; the run's title (GRD-FR-JAUJ)
  head, base,
  mode,                          // "diff" | "combine"
  headTip?, mergeBase?,          // pinned at the first dispatch (GRD-FR-TYVT)
  inputs,                        // [{ runId, title, description }]; combine mode only (GRD-FR-MACY)
  result?                        // RunSummary; written when the run completes (GRD-FR-SWHW)
}

BranchCompletedRun {
  run_id, title,
  task_id, task_name,
  kind,                          // "direct"
  landing,                       // Landing
  run_summary?                   // RunSummary
}

GraduationMergeData {
  name,                          // "Pull <upstream> into <branch>" or
                                 //   "Update <branch> from <default branch>"; the run's title (GRD-FR-VCTH)
  streamBranch,                  // the source ref of the pull (GRD-FR-PLSB)
  baseBranch,                    // the local branch
  baseTip,                       // the pinned full object id of the local branch (GRD-FR-KZPT)
  streamTip,                     // the pinned full object id of the source ref
  mergeBase,                     // the full object id both branches last shared
  snapshotCommit,                // the merge snapshot commit id
  publication,                   // { kind: "commit", message }
  changedPaths,                  // project-relative: every path the Git merge changes against baseTip,
                                 //   Git-clean paths and unresolved paths included
  unresolvedPaths,               // project-relative: the paths Git could not merge
  conflicts,                     // [{ path, baseChange, streamChange }], each change one of
                                 //   created | updated | deleted | unchanged
  result?,                       // GraduationMergeResult; written when the merge is applied (GRD-FR-AQNW)
  restarts,                      // [MergeRestart], oldest first; empty where no tip moved (GRD-FR-SQXC)
  carriedCommit?,                // a commit of the carried tree that the merge worktree does not hold yet
                                 //   (GRD-FR-PZPW)
  pull                           // { branch, upstream, source: "upstream" | "default_branch", worktreePath,
                                 //   strategy: "merge" | "rebase" }; GRD-FR-PLSB;
                                 //   upstream holds the source ref; no source reads as "upstream"
}

MergeRestart {                   // GRD-FR-SQXC
  at,                            // RFC 3339 UTC
  pass,                          // the pass that follows the restart
  previousBaseTip, previousStreamTip,
  baseTip, streamTip,            // the tips the restart pinned
  redoPaths                      // project-relative (GRD-FR-BHHZ)
}

GraduationMergeResult {
  published,                     // "commit" | "rebased" | "already_merged"
  commit?,                       // the merge commit id, or the new tip of a rebased branch
  mergedPaths                    // project-relative
}

QueueIndexEntry {
  run_id, stream_id, draftId, state,
  worktree_path,                 // GRD-FR-OYPY
  dispatched_direct,             // GRD-FR-OYPY
  merge,                         // true on a pull run (GRD-FR-OYPY)
  pr_summary,                    // true on a PR summary run (GRD-FR-KAKU)
  drift                          // true on a drift run (GRD-FR-VVZH)
}

GraduationQueue {
  project_key,
  runs                           // every run, in the project's run order
}

GraduationCapacity {
  limit,                         // integer of 1 or more, or "unlimited" (PSS-FR-JRWC)
  in_use,                        // slots held now (GRD-FR-KKKN)
  waiting_for_slot,              // ids of queued runs that wait for a slot alone (GRD-FR-GRHC)
  waiting_for_executor,          // ids of queued runs that wait for an executor alone (GRD-FR-WXEC)
  executors_full                 // no executor can take a run now (GRD-FR-WXEC)
}
```

The fields of `GraduationMergeData`, `GraduationMergeResult`, and `PrSummaryData` are camelCase on the wire and in `run.toml`.

A PR summary run's errors are `pr_summary_active` and `no_run_summaries` (GRD-FR-JAUJ, GRD-FR-MACY). The run-start operations also return `main_branch_write_unconfirmed` (GRD-FR-WJLO).

A pull run's failure codes are `merge_branch_moved` and `unsupported_conflict` (GRD-FR-LXXH). Its blocker codes are `merge_dirty_side`, `pull_rebase_unsettled`, `merge_guard_held` and `merge_apply_failed` (GRD-FR-JSBE), and `merge_restart_failed` (GRD-FR-LXXH). The OpenSpec blocker codes of every run are `openspec_validation_unavailable` and `openspec_image_cli_unavailable` (GRD-FR-UJII). A run whose stopped turn left its container running has the blocker code `agent_container_running` (GRD-FR-PDNY).

Typed errors: `target_branch_required`, `pull_request_not_applicable`, `direct_target_changed`, `run_state_not_permitted`, `queue_position_stale`, `queue_position_out_of_range`, `run_archived`, `run_not_revertable`, `revert_worktree_dirty`, `revert_index_held`, `revert_conflict`, `revert_restore_failed`, `unknown_run`, `task_locked_by_graduation`, `task_not_single_file`, `stream_busy`, `unknown_stream`.

### Internal (Rust API, not registered as Tauri commands)
- `agent_for` — the single seam to an execution agent (`GXD-graduation-execution.md` GXD-FR-DRFF).
- The run's checkpoint read and write, and the stream claim and release of `WKS-work-streams.md`.

## Non-functional requirements
- Reading the queue reads a summary index rather than every run record, so a task write that checks the lock opens no run file.
- The queue and its runs are recoverable after an application restart, which is what makes an interrupted run something to continue rather than something to notice missing.
- No log record and no event carries a credential, a token, or a byte of a project file.
