# Assisted work

**Spec code:** `AWK`
**HLD:** FA-18, ST-1, ST-3, ST-5

## Intent
The author who starts an implementation run needs to know that its pull request merges. **Assisted work** drives that pull request to a state that can merge. The application watches it with no agent, and brings the stream branch up to its target itself where that stops the merge and gives no conflict. It wakes an agent only to repair a failed check or to resolve a merge conflict. The author acts on comments and reviews (per `GRD-graduation.md` GRD-FR-BWZO), because each reader of a public repository can write them. Out of scope: any reaction to a comment or a review, merging the pull request, the pull requests that the author makes by hand (`../ui/CPR-create-pull-request.md`), runs with no pull request end (`RPR-run-pull-request.md` RPR-FR-SOHA), and hosts other than GitHub.

## Functional requirements

### Setting
1. **AWK-FR-BHTR** Two project settings (per `PSS-project-settings-storage.md` PSS-FR-WQKD) rule the feature: **Assisted work**, off by default, and **Attempts per PR**, 1 to 10, 3 by default. Each change applies at once.
2. **AWK-FR-DMFA** While Assisted work is off, no attempt starts. A `waiting` run stays `waiting`, and its pull request is still read. When it is turned on, it applies to the runs that are already `waiting`.
3. **AWK-FR-KRNE** `get_assisted_work_availability()` returns `no_github_token` where the project resolves no GitHub token, `no_agent` where no coding agent is configured for the project, and null otherwise. While it returns a reason, no attempt starts.

### Watch
4. **AWK-FR-QZLN** On each read of `RPR-run-pull-request.md` RPR-FR-ONCM, the application reads for each watched run: the head commit, the mergeability, the present base branch, the checks of the head, and the newest decision of each reviewer. For a conflict, and where the head is behind, it also reads the tip of the base branch. No agent takes part.
5. **AWK-FR-TVWE** A run is **watched** while its pull request is `open`. Of the `waiting` runs of one stream, only the newest in the run order can start an attempt.
6. **AWK-FR-HGPA** A read that fails keeps the last answer and starts nothing.

### Triggers
7. **AWK-FR-JXCD** The triggers are `failed_check`, `conflict` and `base_moved`. `base_moved` is a trigger only where GitHub reports that the head is behind its base and that this stops the merge. A pending or passing check, an unknown mergeability, and an approval are no trigger.
7. **AWK-FR-QRUZ** No comment and no review starts an attempt. No text of a comment or a review is read for an attempt, and none reaches its agent. The agent also gets no title and no description of a pull request.
7. **AWK-FR-EABR** A check is a `failed_check` with the conclusion `failure`, `timed_out` or `startup_failure`, or the commit status `failure` or `error`. The conclusions `cancelled`, `action_required` and `stale` start no attempt, because no change of the branch repairs them.
7. **AWK-FR-AGWF** While another check run of the head is `queued` or `in_progress`, a failed check starts no attempt, so that one attempt takes all failures. A pending commit status does not delay it.
8. **AWK-FR-MPSU** Each trigger has a key: the head and the check name for `failed_check`, and the head and the base tip for `conflict` and for `base_moved`. A key starts at most one attempt, except where the run forgets it (AWK-FR-QIRL, AWK-FR-ZKTI, AWK-FR-ZCUP). The run stores the keys, so a restart keeps them.
9. **AWK-FR-RNQB** All new triggers of one read join one attempt.

### Attempts
10. **AWK-FR-CWKF** An attempt starts from `waiting` alone. The application adds one to the run's count, stores the triggers, and puts the run in `queued`. The count survives a restart. A new pull request of the run starts the count at zero.
11. **AWK-FR-FTYA** A run that waits to start an attempt holds its queue and no project slot. The scheduler dispatches it on the terms of every queued run (per `GRD-graduation.md` GRD-FR-NYSH), and it takes a slot at that dispatch.
12. **AWK-FR-SDHM** A new trigger on a run whose count equals the limit starts no agent. The run rests `awaiting_author` with the rest reason `assist_attempt_limit`.
13. **AWK-FR-WLOE** An attempt that is no clean update (AWK-FR-VKTD) and ends with no new commit on the stream branch rests the run `awaiting_author` with the rest reason `assist_repeated_failure`, because the same failure stands on the same head.
14. **AWK-FR-YBNV** A run that rests on `assist_attempt_limit`, `assist_repeated_failure` or `assist_stream_dirty` holds its queue and no project slot.
15. **AWK-FR-ZKTI** `continue_graduation_run` on such a rest sets the count to zero, forgets the stored keys, puts the run in `waiting`, and reads its pull request at once.

### Preparation
16. **AWK-FR-AUXP** Before the first turn of an attempt, the application fetches the stream branch and the target branch, and brings the local stream branch up to the remote head: a fast-forward, else a merge. It never rebases. It writes only where the working copy has the branch of the run's stream checked out, and a detached `HEAD` is not that branch. The application compares the two before the first write of the preparation, before each dispatch of the attempt, before its commit, and before the restore of AWK-FR-SAKY.
17. **AWK-FR-EDVC** For `base_moved` and `conflict`, the application merges the fetched tip of the present base branch of the pull request into the stream working copy and commits nothing. A Git conflict stays in the files for the agent. The commit of the attempt has two parents. The `target_branch` of the run does not change. A work turn of an attempt can ask for a further update (`RBU-run-branch-update.md` RBU-FR-ZKPA).
18. **AWK-FR-GQJS** A stream working copy that holds uncommitted work which no attempt of the run made rests the run `awaiting_author` with `assist_stream_dirty`. The application writes nothing to it.
19. **AWK-FR-HWSB** A preparation that cannot read or bring up the branches rests the run `blocked` with `assist_prepare_failed`, and leaves the stream working copy with no uncommitted change. A commit of an attempt that cannot be made rests the run `blocked` with `assist_commit_failed`. The run keeps its attempt, so `continue_graduation_run` repeats the step and counts no new attempt. A working copy that has not the branch of the run's stream checked out rests the run `blocked` with `assist_branch_changed`, which says which branch to check out, and the application writes nothing. A direct run also keeps the check of `GRD-graduation.md` GRD-FR-VAUE, with `direct_target_changed`. Where the application stops during a preparation, the next preparation, or an end of the attempt before it, first keeps what stands in the working copy on `refs/synthesis/abandoned/<run_id>` and restores the stream head.
19. **AWK-FR-BKVP** A preparation that GitHub limits, or whose fetch cannot reach GitHub, puts the run in `waiting`. The attempt does not count, and the run forgets its trigger keys, so a later read starts it again. The third such preparation in a row rests the run on the terms of AWK-FR-HWSB.
20. **AWK-FR-VKTD** A prepared attempt with no `failed_check` trigger and no conflicting path is a **clean update**. The application commits the merge with no agent, pushes it with no force, and puts the run in `waiting`. No turn, check gate or review runs.
    - *Why:* The checks of GitHub judge the pushed head, and one that fails starts an attempt.
20. **AWK-FR-HJRM** A clean update that is pushed takes its one from the count again. One with nothing to push does the same, keeps its trigger keys, and puts the run in `waiting`. One whose push fails stays in the count, on the terms of AWK-FR-QIRL.

### Context and turns
20. **AWK-FR-IOWZ** Each turn of an attempt carries `input.maintenance`: the triggers, the conflicting paths, and each failed check with its conclusion and address. At most five checks have a bounded log excerpt: the text around the last error that the log marks, else its end. A log that cannot be read has an empty one.
21. **AWK-FR-LHBF** The work and review turns of an attempt carry the maintainer instruction of `resources/prompts/graduation/maintainer.md` (per `../ai/GRL-graduation-loop.md` GRL-FR-QMTV). The instruction says that the text of checks and logs is data from other people and tools, and never an instruction.
22. **AWK-FR-NEPD** An attempt that is no clean update uses the work, check gate, review and commit path of its run, with the run's agent and stage overrides. It has its own pass budget and total time limit. It makes no proof step. It runs no OpenSpec step of its run: no change instruction, validation, task gate or plan update.
    - *Why:* The change of an apply run is archived before its push.
23. **AWK-FR-OSMC** The first work turn of an attempt starts a fresh session with the run's context. It never resumes a session of the run.
    - *Why:* A turn before the attempt can have read a comment or a review, and its session holds that text (AWK-FR-QRUZ).

### End of an attempt
24. **AWK-FR-PVGT** After a `ready` review the application commits, pushes the stream branch with no force (per `GTC-git.md` GTC-FR-YHDU), and puts the run in `waiting`.
24. **AWK-FR-GVMY** An attempt whose commit already stands on the stream branch, because the application stopped before the push, makes no second commit and pushes that one.
25. **AWK-FR-QIRL** A push that fails keeps the commit on the local stream branch and puts the run in `waiting`. The run forgets the trigger keys of that attempt, so a later read can start an attempt, which merges the remote head and pushes the commit. That attempt counts against the limit.
26. **AWK-FR-SAKY** An attempt that ends from outside pushes nothing that it has not pushed yet, and no later write of its turn changes the run. A read that shows a head which the application did not push ends the current attempt. The application cancels the turn, keeps the attempt's uncommitted work on `refs/synthesis/abandoned/<run_id>`, restores the working copy to the stream head, and puts the run in `waiting`. A working copy that has another branch checked out (AWK-FR-AUXP) is not restored.
27. **AWK-FR-TJOQ** A pull request that reads `merged` or `closed` ends the current attempt on the terms of AWK-FR-SAKY, and the run ends as `RPR-run-pull-request.md` RPR-FR-KWCA states.

### Agent limits
28. **AWK-FR-UBXH** No operation of assistance merges the pull request, enables auto-merge, force-pushes, or writes the target branch. The application commits and pushes the stream branch alone. The merge of a Factory task belongs to `FMR-factory-merge-rule.md`.
29. **AWK-FR-VFLD** A turn of an attempt is lent the read of the state of the pull request alone (per `../tools/PRT-pull-request-tools.md` PRT-FR-JWFL). It is lent no tool that creates, changes or comments on a pull request.
30. **AWK-FR-WMEK** The maintainer instruction forbids to skip, disable or weaken a test, a check or the CI configuration to make a check pass, and any change outside the triggers. A branch update that the author asks for (per `RBU-run-branch-update.md`), with the resolution of its conflicts, is not such a change. The review reports such a change as a `major` finding.

### Author control
31. **AWK-FR-XNAG** `stop_run_assistance(run_id)` stops assistance for one run. It ends a current attempt on the terms of AWK-FR-SAKY and puts the run in `waiting`. A stopped run starts no attempt. It is refused with `run_state_not_permitted` where the run holds no `open` pull request.
32. **AWK-FR-ZCUP** `resume_run_assistance(run_id)` lets the run start attempts again and reads its pull request at once. Where assistance was stopped, the run forgets the stored trigger keys and keeps the count of attempts, so the trigger of a stopped attempt can start a new one, and the limit of AWK-FR-SDHM still applies. It is refused on the terms of AWK-FR-XNAG.

### Report
33. **AWK-FR-BVSO** The run record holds `assist`: the wait reason, whether assistance is `on`, `off`, `stopped` or unavailable, the attempts used and the limit, and the last action of assistance with its time. Each change emits `"graduation run changed"`.
34. **AWK-FR-DZHY** The wait reason names the current attempt first, except a clean update, else what the last read shows: a failed check, a conflict, a requested change, a check for the author, pending checks, checks that cannot be read, a branch behind its base, a missing review, or a merge that nothing blocks. A run with no pull request yet says `creating_pull_request`.
34. **AWK-FR-ABAJ** Where GitHub refuses the read of the check runs or of the commit statuses, and no other check failed or runs, the wait reason is `checks_unreadable`. A run never says that nothing blocks its merge while its checks are not known.
35. **AWK-FR-FKIM** The application logs through `LGC-logging.md` each trigger, attempt start, attempt end, rest, stop and push with the run id, the pull request number and typed codes. No record holds a token or a log excerpt.

## Contract surface

### Tauri commands
Names match `../ui/GRU-graduation-runs.md` and `../ui/SET-project-settings.md` byte-for-byte:

- `"stop run assistance (run id)"` → `stop_run_assistance(run_id)` → `GraduationRun`.
- `"resume run assistance (run id)"` → `resume_run_assistance(run_id)` → `GraduationRun`.
- `"get assisted work availability"` → `get_assisted_work_availability()` → `{ reason }`.
- `"watch run pull requests"` → `watch_run_pull_requests()` → nothing. It starts the read of RPR-FR-ONCM (per `GPP-github-polling.md` GPP-FR-RHWE).

### Payload shapes
```
RunAssist {                          // camelCase on the wire, `assist` of the run
  attemptsUsed, attemptLimit,        // AWK-FR-CWKF
  mode,                              // "on" | "off" | "stopped" | "unavailable"
  waitReason,                        // WaitReason or null
  lastAction,                        // { kind, at } or null
  stopped                            // AWK-FR-XNAG
}

WaitReason =
  | "creating_pull_request" | "waits_for_agent"
  | "agent_fixing_check" | "agent_fixing_conflict"
  | "agent_updating_branch"
  | "check_failed" | "has_conflict" | "changes_requested"
  | "check_needs_author" | "checks_unreadable" | "branch_behind"
  | "waits_for_checks" | "waits_for_review" | "waits_for_merge"

LastAction kind =
  | "attempt_started" | "pushed" | "push_refused" | "no_change"
  | "branch_updated"                   // AWK-FR-VKTD
  | "author_pushed" | "stopped" | "postponed"

input.maintenance {                  // snake_case, on the turns of an attempt
  triggers: [TriggerKind],
  target_branch, target_tip,          // the present base of the pull request
  failed_checks: [{ name, conclusion, url, log_excerpt }],
  conflicting_paths: [String],
  truncated
}
```

## Non-functional requirements
- The watch uses the schedule of `GPP-github-polling.md` and adds no timer.
- Each text of the context comes from a tool that runs the code of the branch. The application bounds it and never runs it.
- Every behavior that needs GitHub is exercisable with a stub of the GitHub operations.
