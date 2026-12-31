# Graduation end-to-end tests

**Spec code:** `GTE`
**HLD:** none

## Intent
The backend end-to-end suite for graduation, and the scenario language it is written in. A graduation run is a state machine, a working copy, a set of commits, a checkpoint and a stream claim that move together, and a fault in one of them is invisible in a unit test of any one part. This suite drives the **production** loop, the production stream update job, the production pull run (a graduation run that carries `merge` data) and the production pull request end (per `../core/RPR-run-pull-request.md`), through `../core/GXD-graduation-execution.md`'s `agent_for` seam, with protocol-valid scripted agent answers, stubbed GitHub operations and a repository of its own, and asserts what the run, the stream and the repository then hold. Each scenario reads as one user journey: arrange the project, script the turns, act on the run, assert the record and the repository. Out of scope: the IPC registration of the commands, UI rendering, and frontend persistence, each of which has its own suite; the loop's decisions, which are `../ai/GRL-graduation-loop.md`'s; and the container a turn runs in, which is `../tools/EAC-execute-agent-cli.md`'s.

## Functional requirements
1. **GTE-FR-QVHM** The suite drives the production graduation loop, state machine, stream update job, pull run (handoff, passes, apply step and cleanup) and pull request end. It substitutes the dispatch seam of `../core/GXD-graduation-execution.md` GXD-FR-QLFA and the GitHub operations (GTE-FR-HXPP), and reaches no other route into them.
2. **GTE-FR-BWKD** A scenario is written in one fluent chain with four stages in a fixed order: **arrange** the project, the stream and the settings; **script** the turns the agent answers with; **act** on the graduation run; and **assert** the run record and the repository. A stage method is named for what the author does, not for what the loop calls.
3. **GTE-FR-ZPNC** Every scenario composes its task input, its turn outcomes, its agent response envelopes, its review verdicts, its escalations and its checkpoint reads from the **production types**, and each is validated by the production rules before the scenario uses it. No scenario asserts a private field of the loop.
4. **GTE-FR-LRJT** Each scenario owns a temporary project repository, a work stream, a working copy and a run store of its own, and nothing of one scenario is readable by another. Every temporary directory is removed when the scenario ends, whether it passed or failed.
5. **GTE-FR-XKGB** The scripted seam records **every** dispatch in order. A scenario asserts the turn kind, the purpose, the pass, the execution directory, the instruction, the resumed vendor session, and each field of the `GraduationTaskInput` — the correction, the agent failure, the loop instruction and the escalation answers included — for any dispatch by its position.
6. **GTE-FR-HNSA** A scripted turn changes the execution directory as a real turn does: it writes, edits, deletes and links paths there before it answers, so what the loop reads back is a working copy rather than a claim in an envelope (per `../ai/GRL-graduation-loop.md` GRL-FR-NVBZ).
7. **GTE-FR-HWQM** A scripted turn may run a **hook** before it answers. The hook receives the application, the run, the stream, the working copy and the store roots, and acts on them as the author, the application or the machine does during a turn: a pause, a discard, a shutdown, a held index, a lost log stream, or a second run's claim.
8. **GTE-FR-TPLD** A scenario acts on a resting run as the author does — continue, answer, discard, restart and revert — and removes the obstruction a hook left before it acts again. Each act rebinds the scripted seam, so the dispatch assertions after it read the turns of that act alone.
9. **GTE-FR-RZKC** A scenario asserts a refused command by its error code, and asserts that the refusal left the run's state, blocker, escalation, commits, pass and branch head unchanged.
10. **GTE-FR-YAEB** No scenario lets the production queue start a run through the production seam. The harness intercepts every dispatch the production queue attempts and fails the scenario over it. A run that waits on a stream is enqueued with auto-start disabled, and the scenario drives it through the scripted seam itself.
11. **GTE-FR-NMUF** A scenario updates a stream from its base branch with the semantic turn scripted through the same seam, and asserts the update record, the paths still unsettled, and what both branches and both working copies hold. A scenario of a pull follows GTE-FR-TNZF to GTE-FR-DQLR.
12. **GTE-FR-TCUW** A scenario asserts the persisted run state, the pass count, the work and review turn counts, the checkpoint, the escalation, the blocker and the interruption, read back from the run store rather than from a value the loop returned.
13. **GTE-FR-MDVQ** A scenario asserts the observable repository: the paths the run changed, the commits it created, each commit message, and the paths a commit does **not** hold, so work swept in by accident fails a scenario.
14. **GTE-FR-PFEO** A scenario asserts whether the stream is held or free at the moment the run comes to rest. A run at rest in `awaiting_author`, `blocked`, `interrupted` or `failed` holds the stream, and a run that is `completed` or `discarded` leaves it free, and so does a `failed` pull run, so a run that keeps a stream it must free, or frees one it must keep, fails.
15. **GTE-FR-JYWB** A failed assertion names the scenario, the turn it belongs to, and the thing that was compared. A dispatch nobody scripted fails the scenario naming the part and the purpose the loop asked for.
16. **GTE-FR-RSQD** The suite is **deterministic**. It takes no sleep, asserts no wall-clock duration, and reaches no network beyond the loopback interface (GTE-FR-UXLZ), no provider credential and no container runtime. A timeout and a cancellation are each produced by a bounded control of the harness rather than by waiting.
17. **GTE-FR-KAZX** The harness sets the project settings each scenario runs under. A scenario may set the graduation pass budget, stage time limit, total time limit and concurrency limit to any valid value (per `../core/PSS-project-settings-storage.md` PSS-FR-QBNE, PSS-FR-HVSM, PSS-FR-RKTW, PSS-FR-JRWC). A scenario that stores the shared execution timeout and retry budget proves no graduation turn reads them.
17. **GTE-FR-ZTLC** A scenario proves the **total time limit**. A turn stopped by the total time rests the run `awaiting_author` with `total_time_limit`, its work committed, the stream and the slot held. Continue resets the used total time alone and repeats no completed pass. A run with no remaining total time before a dispatch rests on the same reason and dispatches no turn.
17. **GTE-FR-QMVR** A scenario proves the **check gate**. A work turn whose answer holds a red, unfinished or missing check record gets one check correction in its session and one escalate correction, and the run then rests `awaiting_author` with `checks_not_passed`, unreviewed and uncommitted. A red check whose `waived_by` names a recorded decision passes, and Continue starts a new gate episode. A turn that takes answers and edits nothing carries the checks of the turn before it, and the review is told which checks were carried and what changed after they ran.
18. **GTE-FR-VNOU** A scenario proves that the settings are read **before every dispatch**, the semantic rebase turn included, by changing a value between two turns of one run and asserting the second turn carried the new value (per `../ai/GRL-graduation-loop.md` GRL-FR-KWNP).
19. **GTE-FR-GBLI** A scenario proves that a resumed run uses the values active at each resumed dispatch, by changing a setting while the run rests and asserting the resumed turn carried the changed value.
20. **GTE-FR-WUAP** The suite covers the journeys of the coverage matrix, one scenario each at least. A journey with no scenario is a gap the matrix names.
21. **GTE-FR-DKMF** One scenario launches the `../infra/ACM-agentic-cli-mock.md` executable through the production executor. It proves the mock refuses an invalid argument vector and invalid stdin, and that a valid protocol response is replayed and read, so the integration uses the declared protocol rather than a test-only shortcut.
21. **GTE-FR-QNXD** One scenario runs a drift check (per `../core/DRF-drift-checks.md`) from its request to its end. Each step goes through the production executor to a process of the `ACM-agentic-cli-mock.md` executable: the scope, two parts, and the proof of one difference. The scenario asserts the check, its difference with the decision that the history proves, and the comment that tells the agent.
21. **GTE-FR-EYCY** The suite runs one graduation run on each protocol, `a2a` and `acp`, through the production executors of `../tools/EAA-execute-a2a-agent.md` and `../tools/EAP-execute-acp-agent.md`, against a server mode of the `ACM-agentic-cli-mock.md` executable (ACM-FR-TKDQ). The A2A run exchanges code through a repository that the harness serves as the exchange remote.
21. **GTE-FR-TLJT** Each protocol run takes one steering message in `interrupt` mode while its turn is live, and asserts that the mock received it and that the entry is `delivered`. The ACP run also answers one permission prompt under `ask_author` through `answer_graduation_permission`, and asserts that the mock received the chosen option.
21. **GTE-FR-UXLZ** A protocol scenario reaches the mock on the loopback interface alone and starts no container. It waits for a state that the run or the mock reports, never for a time, and the mock's exit status is part of its assertion (per `ACM-agentic-cli-mock.md` ACM-FR-UOIL).
22. **GTE-FR-OYTZ** The suite runs in isolation by its own module filter and as part of the backend lane's `cargo nextest run --profile ci`, and the default nextest profile does not run it (per `TLR-test-layers.md` TLR-FR-XNOR). It needs nothing the lane does not already install.
23. **GTE-FR-CSEH** `src-tauri/src/graduation/tests/e2e/README.md` documents the scenario language, the harness boundary, how a scenario is added, and the coverage matrix. A journey added to the matrix without a scenario, or a scenario naming no journey, is a fault the suite reports.
24. **GTE-FR-TNZF** A scenario reconciles a pull through `reconcile_pull` (per `../core/GTC-git.md` GTC-FR-NJUY). A pull that Git settles lands at once (GTC-FR-SBLF), leaves no pull run in the run store or the queue index, and holds no slot. A refused pull (`pull_tips_moved`, `pull_would_overwrite`, `pull_in_progress`, `merge_in_progress`, `update_in_progress`, `not_a_git_repository`) writes nothing (per GTE-FR-RZKC).
25. **GTE-FR-LMXV** A scenario with a pull Git cannot settle asserts the **handoff**: `reconcile_pull` returns `handed_to_run`; the run is `queued`, named `Pull <upstream> into <branch>`, holds no task, and carries `merge` data with the pinned tips, merge base, snapshot commit, changed and unresolved paths. Branches and worktree hold what they held before. A refused image preflight creates no run. The harness holds the dispatch, and the scenario drives the run through the scripted seam (per GTE-FR-YAEB).
26. **GTE-FR-RDPE** A scenario scripts a pull run through `merge_work` and `merge_review` turns, and asserts every dispatch by position (per GTE-FR-XKGB): the part, the pass, the execution directory (the merge worktree for work, a review checkout for review), and the `merge` context of the input. A `revise` review carries its findings whole into the next `merge_work` turn. A `ready` review is followed by the apply step and no further turn. The local branch and its worktree stay unchanged until the apply.
27. **GTE-FR-YCQW** A scenario proves that a pull run takes its turn from its queue like every run. It waits behind a run in the same queue, and for a free slot while the concurrency limit is full (per GTE-FR-KAZX). It holds its queue and one slot from its first dispatch until it is `completed`, `discarded` or `failed` (per GTE-FR-PFEO). A worktree that holds a non-terminal pull run refuses a second pull with `pull_run_active`.
28. **GTE-FR-HJGA** A scenario proves the **pass budget** of a pull run: two passes whatever the project setting holds. A review that still answers `revise` rests the run `awaiting_author` with `pass_budget_exhausted` and keeps its queue and slot. Continue adds two numbered passes, keeps the merge worktree and snapshot, and repeats no pass. Minor findings alone still start another pass. Discard leaves the local branch and its worktree unchanged and reclaims the merge worktree, registration, scratch branch and snapshot ref.
29. **GTE-FR-KBVN** A scenario proves the **merge restart** of a pull run. The harness moves the local branch tip before a dispatch, during a turn, before a Continue, before an answer, and before the apply step. Each time the run restarts, a work turn and a review follow, and the merge commit has the new local tip and the pinned source tip as its parents. The result holds the new commits and the earlier resolutions.
29. **GTE-FR-UGRN** A scenario proves the ends of a merge restart: a local branch that already holds the source tip completes the run, a branch that cannot be read and an unsupported conflict end it `failed`, and a relaunch between the record write and the merge worktree write reverts no commit of either branch.
30. **GTE-FR-SFTU** A scenario proves both **strategies** at the apply step. With `merge` the local branch gains one merge commit with the two pinned tips as parents and the recorded message. With `rebase` it holds the replayed chain over the pinned source tip, and `merge.result` is `rebased` with the new tip. No earlier step writes the local branch.
31. **GTE-FR-CZPM** A scenario proves the **apply blockers**. An overwritten uncommitted path, a held repository update guard and a failing apply each rest the run `blocked` with `merge_dirty_side`, `merge_guard_held` and `merge_apply_failed` at the apply phase, with no new turn. Continue retries the apply alone (per GTE-FR-TPLD). A remaining conflict marker is a `revise` verdict with one `critical` finding that the next pass carries.
32. **GTE-FR-WXEJ** A scenario proves the **controls** of a pull run. An escalation of a merge turn rests the run `awaiting_author`, and the answers reach a turn of the phase that asked. Pause and discard behave as for any run. `restart_graduation_run` is refused with `run_state_not_permitted` and `revert_graduation_run` with `run_not_revertable`, each leaving the run unchanged.
33. **GTE-FR-DQLR** A scenario proves the **restart of the application** for a pull. A relaunch before the handoff leaves nothing durable. After it, a run found `working` or `reviewing` with no loop rests `interrupted` with `execution_abandoned` on the first queue read, and Continue resumes from the checkpoint. A run that ended before the relaunch has its merge worktree, registration, scratch branch and snapshot ref reclaimed by that read.
34. **GTE-FR-VRHN** A scenario reads the run's logs from the run store and proves that the turns of a pull run are attributed as `GRS-graduation-run-log-storage.md` GRS-FR-HBQT and GRS-FR-WNRC set out, and that the loop wrote no statistic for the run (per `../ai/GLG-graduation-loop-logging.md` GLG-FR-HRTD).
35. **GTE-FR-ANSL** A scenario proves the **queue hold** in a stream queue, in an ordinary worktree's queue and for a pull run. A run at rest in `blocked`, in `awaiting_author` for each reason, or in `interrupted` for each reason holds its queue and one project slot. No pass dispatches the run behind it until the run is `completed` or `discarded`. Continue and an answer take no new claim, also under a lowered limit. The hold survives a relaunch.
36. **GTE-FR-TKTJ** A scenario proves the **cascade** of a discard. Runs B and C queue behind a held run A, B with auto-start off and C a direct run or a pull run. A discard of A, a revert of an interrupted A, and a discard of a `failed` A each remove B and C from the run store, the run order index and the listing. A run ahead of A stays. Each removed run's task is unlocked with no run-state tag.
37. **GTE-FR-MRFT** A scenario proves the **failed run**. A `failed` run keeps its queue held and holds no project slot, the runs behind it stay `queued` and dispatch under no pass, `restart_graduation_run` against it is refused with `run_state_not_permitted` (per GTE-FR-RZKC), and the discard of the run releases the queue and removes the runs behind it. A `failed` pull run holds neither: the run behind it is dispatched, a second pull is accepted, and its discard removes no run.
38. **GTE-FR-KVYE** A scripted review turn may name one **act after its verdict**. The loop runs the act through the dispatch seam (per `../core/GXD-graduation-execution.md` GXD-FR-TBOW), once the `review verdict` record is durable and before the verdict has any effect. The act checks that record first. No act or hook waits for a Tauri event.
39. **GTE-FR-QPMA** An OpenSpec scenario drives the production loop with OpenSpec mode active and a fake OpenSpec CLI behind the process seam of `../core/OSM-openspec-mode.md`. The fake answers each subcommand from what the scenario's working copy holds, records every process, and is the only substitution beside the dispatch seam (GTE-FR-QVHM).
40. **GTE-FR-ZDCH** The fake OpenSpec CLI and the image probe seam answer at once, and the retry wait goes through the recorded wait seam of `../core/OFP-openspec-failure-policy.md` OFP-FR-MJZU. No OpenSpec scenario starts a real CLI, a container, or a real wait (per GTE-FR-RSQD).
41. **GTE-FR-WRPN** A scenario proves the **propose run** (per `../core/GRD-graduation.md` GRD-FR-LKGC, GRD-FR-SYHE): a work turn writes a change below `openspec/changes/<change>/`, the validate gate of `../ai/GRL-graduation-loop.md` GRL-FR-CDNI reads it as valid before the review, and the run completes with one commit that holds the change files alone.
42. **GTE-FR-BXHS** A scenario proves the **rework run** (per `../core/OCR-openspec-change-runs.md` OCR-FR-ZNJT, OCR-FR-WBZX): its turns stand in the rework worktree, its `ready` review records one change edit proposal with the hunks of each changed file, and the stream branch, the stream's working copy, and the change files are unchanged.
43. **GTE-FR-NFYK** A scenario proves the **apply run** (per `../core/OCR-openspec-change-runs.md` OCR-FR-XKTV, OCR-FR-UZNC): the work turn ticks tasks in `tasks.md`, the task counts are read from the fake CLI's `instructions apply` over the working copy and not from the answer, and the `ready` review lands one commit on the stream branch.
44. **GTE-FR-HAQO** A scenario proves the **plan update** (per `../core/OPU-openspec-plan-updates.md` OPU-FR-YBLE, OPU-FR-QXUE, OPU-FR-THOZ, OPU-FR-CAGI): the run rests `awaiting_author` on `plan_update` with its stream and slot held, Continue is refused while the questions are open, and Continue after the answers dispatches a work turn whose ledger holds them.
45. **GTE-FR-LOGE** A scenario proves the **archive at the pull request end** (per `../core/OAR-openspec-archive.md` OAR-FR-IAKL, OAR-FR-LZLS, OAR-FR-SOFQ): a stream with two completed apply runs of two changes ends its run with one archive commit for each change, in archive order, before the push, and the pull request holds them.
46. **GTE-FR-SBVT** A scenario proves the **archive conflict** (per `../core/OFP-openspec-failure-policy.md` OFP-FR-ETEN, OFP-FR-XQDY, OFP-FR-PSVR): an archive that the fake CLI refuses with a repair cause sets `pr_note` to `archive_refused`, pushes nothing, opens one change discussion, and enqueues one repair rework run. A second end with the same change files gives no second notice.
47. **GTE-FR-RTKU** A scenario proves the **transient retry** on a run path (per `../core/OFP-openspec-failure-policy.md` OFP-FR-PQNS, OFP-FR-TBHX): a CLI step whose first process times out runs once more after one recorded wait of 2000 ms and the run goes on; a step whose both processes time out rests the run `blocked` with its diagnostics and dispatches no turn.
48. **GTE-FR-YMEC** A scenario proves the **image probe** (per `../core/OFP-openspec-failure-policy.md` OFP-FR-BZDP, OFP-FR-XBNJ, OFP-FR-WACS): a probe that passes is recorded in the checkpoint and does not run again on Continue; a probe that finds no CLI rests the run `blocked` with `openspec_image_cli_unavailable` before the first turn.
49. **GTE-FR-HXPP** The harness stubs the GitHub operations of `../core/GTC-git.md` (the read and the creation of a pull request, the token, and the kind of the remote) and serves the push remote as a local bare repository. A scenario sets what the stub answers and reads each call it received. No scenario reaches GitHub.
50. **GTE-FR-ZJAH** A scenario proves the **pull request end** (per `../core/RPR-run-pull-request.md` RPR-FR-SOHA, RPR-FR-MILL, RPR-FR-UCXK, RPR-FR-SRXY): a stream run that reaches `completed` pushes its branch and creates one pull request to the recorded `target_branch`. A changed active branch leaves `target_branch` as it was. A retry and a second run of the stream create no second pull request.
51. **GTE-FR-TDUN** A scenario proves the **push only** end (per `../core/RPR-run-pull-request.md` RPR-FR-JOEU, RPR-FR-WWSJ, RPR-FR-TPMQ): each of `no_remote`, `not_github`, `no_token`, `push_failed`, `create_failed`, `github_app_failed` and `archive_refused` sets `pr_note` and leaves the run `completed`. `create_run_pull_request` runs the end again once the cause is removed, and a success clears the note.
52. **GTE-FR-VDPN** A scenario proves the **pull request state** (per `../core/RPR-run-pull-request.md` RPR-FR-ONCM, RPR-FR-SRPD, RPR-FR-NQZY): a read that answers `merged` removes the stream and keeps its run records, and a read that answers `closed` keeps the stream, its branch and its working copy. A read that fails keeps the last state.
53. **GTE-FR-FNLM** A scenario proves the **prompt snapshot** (per `../core/GRD-graduation.md` GRD-FR-FTBQ): the author edits the task after the start, and the captured input, the checksum and the `prompt` of each later dispatch of the run stay as they were at the start.

## Contract surface

### Where the suite lives
```
src-tauri/src/graduation/tests/e2e/           the suite
src-tauri/src/graduation/tests/e2e/README.md  the scenario language and the matrix
src-tauri/src/graduation/tests/mod.rs         the fixture and the scripted seam every graduation suite shares
tools/agentic-cli-mock/                       the binary the protocol scenario launches
```

### The scenario language
One chain per journey, in the order of GTE-FR-BWKD:

```text
Scenario::named("ready first pass")
    .with_setting(Setting::PassBudget, 2)              // GTE-FR-KAZX
    .with_stream("editor")
    .with_prompt("Add the empty state to the panel.")
    .work_turn(Script::reports_success().writes("src/panel.ts", "…"))
    .review_turn(Script::answers_ready("The work answers the prompt."))
    .run()
    .expect_state(GraduationRunState::Completed)
    .expect_pass(1)
    .expect_commits(1)
    .expect_committed_paths(&["src/panel.ts"])
    .expect_stream_released()
    .expect_dispatch(0, |d| d.part("work").purpose("generate").pass(1))
```

`expect_dispatch` reads one recorded dispatch through `DispatchAssert` (GTE-FR-XKGB).

### The turn script
What one scripted turn does, and what it then answers:

```text
Script
  answer:  reports_success                          // with a passing check record (GRL-FR-IJTT)
         | reports_checks(records)                  // GRL-FR-CPXI
         | reports_failure(message)                 // GRL-FR-TYRV
         | answers_ready(rationale) | answers_ready_with(findings)
         | answers_revise(severity, description) | answers_revise_with(findings)
         | answers_revise_without_findings | answers_with_blank_rationale
         | answers_unreadably                       // GRL-FR-TVXI
         | rechecks(checks)                         // on a verdict: its prior_findings (GRL-FR-AXSN);
                                                    //   without it a verdict resolves each open finding
         | answers_refused(reason)                  // GRL-FR-QKDC
         | escalates(questions) | escalates_because(reason, questions)
         | claims_paths(paths)                      // GXD-FR-LBYG
         | is_cancelled | times_out | exits_nonzero | answers_malformed | is_terminated
         | cannot_launch(error)                     // GXD-FR-XEUX
  effects: writes, deletes, removes_dir, links     // GTE-FR-HNSA
           leaves_a_session
           changing(setting, value)                 // GTE-FR-VNOU
  hooks:   then(|context| …)                        // GTE-FR-HWQM
           pausing_the_run | discarding_the_run | stopping_the_application(reason)
           holding_the_index | losing_the_log(stream) | abandoned_by_a_relaunch
           starting_another_run(label, scripts)
```

### Acts
```text
run                                   drive the run to rest
continued(scripts)                    the author's Continue            // GTE-FR-TPLD
answered(answers, scripts)            the author's answers
discarded | restarted(choice, scripts) | reverted
releasing_the_index | deleting_branch(name) | repairing_the_log(stream) | removing_the_working_copy
driving(label, scripts)               drive a second run the scenario enqueued   // GTE-FR-YAEB
refusing_continue | refusing_pause | refusing_discard
refusing_revert | refusing_restart | refusing_answers                    // GTE-FR-RZKC
expect_stream_held | expect_stream_released | expect_runs_removed(ids)   // GTE-FR-PFEO, GTE-FR-TKTJ
updated(strategy, scripts)                                              // GTE-FR-NMUF
update_answered | update_retried
pulling(strategy)                     the author's reconcile pull: returns the PullReconcileOutcome   // GTE-FR-TNZF
ending_the_run                        drive the pull request end of a completed run with the stubbed GitHub   // GTE-FR-ZJAH
relaunching                           drop every in-memory state, read the stores again   // GTE-FR-DQLR
moving_the_local_tip                  advance the local branch as another author does // GTE-FR-KBVN
```

A pull run is driven with the acts above. `driving(label, scripts)` drives it through the scripted seam, `continued`, `answered` and `discarded` act on it, and `refusing_restart` and `refusing_revert` assert the refusals of GTE-FR-WXEJ.

### The pull run turn script
The same `Script` answers, effects and hooks serve a pull run. One act scripts its turns:

```text
driving_the_merge(scripts)    the answers of the merge_work and merge_review turns, in dispatch order   // GTE-FR-RDPE
```

`expect_dispatch` reads a pull run dispatch with `d.part("merge_work")` or `d.part("merge_review")`, and reads the `merge` context of the task input.

### The coverage matrix
```text
 1  ready first pass          work → ready review → completed, only changed paths committed
 2  revise then ready         findings reach the second work turn, ready ends the run
 3  two revise reviews        awaiting_author with the findings, no third pass
 4  advisory ready            revise of at most two minor findings completes, no further work turn
 5  agent-reported failure    gated as work_failed: no review, a check correction, then an escalate correction
 6  escalation and answer     ordered questions persisted, stream and slot held, same pass continues
 7  invalid verdict twice     one corrected review, then blocked with review_verdict_invalid
 8  interruption              cancel, execution_timeout and launch_failed each rest interrupted with its reason;
                              a missing Docker socket rests launch_failed with a detail naming the path
 9  resume from checkpoint    no completed pass is repeated and no scripted context is lost
10  binary protocol           the mock refuses bad arguments and stdin, and replays a valid response
11  budget exhausted          awaiting_author with the reason, stream and slot held, Continue resets that budget alone
12  author pause              author_pause kept, Continue resumes at the phase that stopped
13  application stops         application_shutdown, project_changed and execution_abandoned each kept
14  turn with no answer       agent_exited, unreadable_answer and agent_terminated rest the run, no empty commit
15  log persistence           log_persistence_failed, Continue refused until the stream is repaired
16  commit blockers           commit_failed and base_commit_failed block, Continue resumes at the phase
17  repeating blockers        the same code twice rests for the author, stream_missing, review_checkout_failed
18  discard                   refusals after discard, nothing reverted, a turn in flight commits nothing
19  restart                   a new run over the discarded prompt, refused from any other state
20  revert and terminal       revert adds commits, refusals, a completed run refuses every act
21  escalations               session resumed, partial answers refused, review answers reach a review turn
22  change set                ignored output named to the review, review writes reach nothing
23  standing work             keep, commit and commit_and_push each settle the base as recorded
24  queue and streams         a run stacks on the run before it, waits behind a resting run, obeys the limit
25  verdict edges             ready with findings, revise without, blank rationale, mixed severities
26  update after graduation   clean, conflicted, escalated, bounded, cancelled and refused updates
27  semantic turn settings    a setting changed during one semantic turn reaches the next
28  pull, no run              a pull Git settles lands at once with no run, refusals write nothing
29  pull handoff              a conflict creates one queued Pull run, branches and worktree unchanged, preflight refusals create none
30  pull revisions           findings reach the next merge_work turn, ready applies once, markers left count as a critical finding
31  pull queue               the run waits behind a run in its queue, obeys the project limit, keeps queue and slot at rest
32  pull budget              two passes, awaiting_author with queue and slot kept, Continue adds two passes, discard reclaims and writes no branch
33  pull tip moved           dispatch, turn, Continue, answer and apply each restart the merge and keep the earlier work
34  pull apply               merge and rebase strategies, overwritten path, guard held and failed apply block at the apply phase
35  pull restart             nothing durable before the handoff, interrupted and resumable after it, ended run reclaimed
36  pull controls            escalation answered, pause, discard, restart and revert refused
37  pull logs                turns attributed as work and review turns, apply record, no statistic line
38  queue hold                a resting run holds its queue and slot in every resting state and across a relaunch, Continue dispatches at once
39  discard cascade           discard, revert and discard of a failed run remove the queued runs behind, runs ahead stay, tasks unlocked
40  failed run                a failed run holds the queue and no slot, runs behind stay queued, no restart, discard removes them; a failed pull run holds neither
41  total time limit          awaiting_author with total_time_limit, work committed, stream and slot held, Continue resets the used time alone
42  diverged pull             a pull run lands a merge commit or a replayed chain, an unsettled rebase blocks at the apply, a moved target fails the run
43  answer corrections        a refused answer is corrected once in its session, a second refusal rests the run, an uncorrectable refusal stops at once, a restart keeps the correction
44  check gate                a red, unfinished or missing check record gets one check correction and one escalate correction, then checks_not_passed; a waiver passes
45  decision ledger           every answer enters the ledger and every later turn carries it, a repeated question adds an entry
46  openspec propose          a change written by the work turn passes the validate gate, one commit holds the change files alone
47  openspec rework           a ready review records one change edit proposal, no branch and no working copy written
48  openspec apply            ticks read from instructions apply over the working copy, one commit lands, a plan update rests and Continue carries the answers
49  openspec archive          one archive commit per completed change before the push, the pull request holds them
50  openspec archive conflict a repair cause sets archive_refused, one notice and one repair run, no second notice for the same files
51  openspec retry            one retry after a recorded 2000 ms wait, two timeouts block the run with diagnostics
52  openspec image probe      a passing probe is kept in the checkpoint, a missing CLI blocks before the first turn
53  resume while stopping     a Continue during a stopping turn starts no second loop, the run waits in the queue
54  container left running    a stopped turn whose container removal is unconfirmed rests blocked, also after a Resume, and commits nothing
55  codex run                 the production executor drives a Codex run: the 0.172 vector, milestones, an escalation that resumes
                              its thread under the same auth mode, graduation; an auth mode switch between turns starts a fresh thread
56  protocol agent runs       an ACP run answers a permission and takes steering, an A2A run exchanges code through a served repository
58  open finding re-check     each finding keeps one ID, a later review answers each open one, a wrong re-check is corrected once
                              and then asked afresh, the findings that stand reach the next pass and the rest
59  pull request end         a completed stream run pushes and creates one pull request to the recorded target, a changed active branch changes nothing, a retry creates no second
60  push only                 each typed note leaves the run completed, create_run_pull_request ends it once the cause is gone
61  pull request state        merged removes the stream, closed keeps it, a failed read keeps the last state
62  prompt snapshot           a task edit after the start changes neither the captured input nor a later dispatch
63  kept answer               the answer of a completed work turn whose container was left is settled at Continue with no second
                              turn, its questions reach the author, a review and a stopped turn run again
64  drift check              scope, two parts and one proof in processes of the mock, one line tells the agent at the end
```

## Non-functional requirements
- The whole suite completes in the time its scripted turns take, which is milliseconds each: no scenario waits for a clock.
- A scenario reads as a journey rather than as a call graph, so a reader who knows the specification and not the module can tell what is asserted.
- Adding a journey costs one scenario and one matrix line, and changes no other scenario.
- The suite writes nothing outside its own temporary directories and the build's target directory.
- Every file of the suite holds at most 1000 lines.
