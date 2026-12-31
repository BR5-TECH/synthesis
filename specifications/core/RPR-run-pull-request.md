# Run pull request

**Spec code:** `RPR`
**HLD:** FA-18, ST-1, ST-3, ST-5, OS-5

## Intent
A run of a work stream ends in a pull request. When the author starts the implementation of a task, the run records the branch that is checked out at that moment as its **target branch**. When the work of the run is done, the application archives the OpenSpec changes on the stream branch, pushes the stream branch and creates one pull request from the stream branch to the target branch. The pull request belongs to the author's GitHub App where one is installed on the repository, and to the author where none is. The run is `waiting` while that pull request is open, and it is `completed` when the pull request merges or closes. The pull request replaces the local merge of a stream into its base branch. The application reads the state of the pull request (open, merged or closed) and shows it on the run. When the pull request merges, the application removes the stream. When it closes without a merge, the stream stays. A project that cannot make a pull request ends a run with a push only, and the run says why in a typed note. Out of scope: how a run works (`GRD-graduation.md`), the agent that drives an open pull request (`AWK-assisted-work.md`), how a stream is stored (`WKS-work-streams.md`), the author's own pull request window (`../ui/CPR-create-pull-request.md`), and the GitHub operations themselves (`GTC-git.md`).

## Functional requirements
1. **RPR-FR-DKQQ** A task run, an OpenSpec change run and a direct run that targets a stream's working copy record `target_branch` when they are enqueued: the branch that the project's active worktree has checked out at that moment. A stream that the enqueue creates takes the same branch as its `base_branch`.
2. **RPR-FR-UDHT** A run that joins an existing stream records the `base_branch` of that stream as its `target_branch`, so all runs of one stream end in one pull request target.
3. **RPR-FR-TRNZ** An enqueue returns the typed `target_branch_required` and creates no run where it names a stream whose `base_branch` is empty, or where the active head is detached and no stream records a base branch.
4. **RPR-FR-SRXY** `target_branch` is recorded once. A later checkout, a change of the active worktree or a change of the project's default branch never changes it.
5. **RPR-FR-YPYY** A run stays alive and stays listed whatever branch or worktree is active. No run refuses `activate_worktree` for a worktree, or a checkout of a branch, other than the working copy and the branch of its own stream. No run ends because the active branch changed.
6. **RPR-FR-SOHA** A task run, an OpenSpec change run and a direct stream run whose work is done start the **pull request end**. They are `waiting` from that moment (per `GRD-graduation.md` GRD-FR-WTGN). The end runs once, in this order: the archive step, the push, the pull request. A run with no stream, a pull run, a rework run and a PR summary run have none.
7. **RPR-FR-TCDJ** In OpenSpec mode the archive step of `OAR-openspec-archive.md` OAR-FR-SEQU runs first. Each archived change becomes one commit on the stream branch, before the push, so the pull request carries the archive. The step writes nothing to the target branch.
8. **RPR-FR-DOAV** A refusal of the archive step stops the end with `pr_note` set to `archive_refused`. The note names the typed refusal of the step (per `OAR-openspec-archive.md` OAR-FR-BEIK, OAR-FR-QTBK and OAR-FR-EUXZ), or `stream_dirty` with the uncommitted paths of the stream's working copy. The run ends on the terms of RPR-FR-WWSJ, and `create_run_pull_request` runs the end again.
9. **RPR-FR-PVKG** The push sends the stream branch to the project's primary remote through the push primitive of `GTC-git.md` GTC-FR-YHDU. It never forces. A failed push sets `pr_note` to `push_failed` and creates no pull request.
10. **RPR-FR-MILL** The end creates **one** pull request from the stream branch to `target_branch` through `create_pull_request` (per `GTC-git.md` GTC-FR-MMFM). Its title is the run's name. Its body is the PR summary text of that head and base when one exists, else the run summary of the run, else the **fallback description** of RPR-FR-VIKO. The body is never empty.
10. **RPR-FR-VIKO** The fallback description is one sentence that names the title of the pull request, then the `behaviors` of the run (per `GRD-graduation.md` GRD-FR-NUSG) as a list. The `confirmed` behaviors come first. The `not_clear` ones follow below the line `Not confirmed by the review:`. It holds no note of a behavior, no finding, and no text of the task.
10. **RPR-FR-OQWT** The creation of RPR-FR-MILL and the link of RPR-FR-WPXG act on the terms of `../tools/PRT-pull-request-tools.md` PRT-FR-ZBFK and PRT-FR-NHTW: as the author's GitHub App where one is installed on the repository, else with the token of the project. The push, each read, and the merge use the token of the project.
10. **RPR-FR-HVZD** An App that is installed and cannot act sets `pr_note` to `github_app_failed`, and the end creates no pull request. The App cannot act where `resolve_app_token` returns `github_app_rejected`, `github_app_suspended`, `github_app_key_invalid`, or `keychain_unavailable`, and where GitHub refuses the installation token or its permissions. The end does not continue with the token of the project.
    - *Why:* the author gave the work an identity of its own, and a broken key must not silently change who acts.
10. **RPR-FR-WJCE** Where GitHub refuses the installation token or its permissions, the end invokes `forget_app_tokens` (per `GAC-github-app-credential.md` GAC-FR-QKTD). So `create_run_pull_request` acts with the permissions that the author corrected on GitHub.
11. **RPR-FR-UCXK** Before it creates a pull request, the end reads the open pull requests of the same head and base. An open pull request that exists is recorded on the run, and none is created. A retry after a failure, a restart or a second run of the same stream creates no second pull request.
12. **RPR-FR-CRRJ** When GitHub answers `pull_request_exists`, the end records the existing open pull request on the run in place of the failure. Any other refusal of the creation, except that of RPR-FR-HVZD, sets `pr_note` to `create_failed` with the reason of GitHub.
12. **RPR-FR-WPXG** After the end recorded an `open` pull request, it links each ticket that the run delivers through `link_pull_request_issues` of `GTC-git.md` GTC-FR-ZHVO, which adds one line `* Resolves <ref>` for a ticket with none. So GitHub closes the ticket when the pull request merges into the default branch.
12. **RPR-FR-DFKO** The tickets of a run are the issue of the plan task or plan defect that a source task of the run is the text of, the issue of a GitHub-shadow task, and the issue on the ticket line of a Flow item (per `MPR-map-plan-proposals.md` MPR-FR-VIAQ) where it belongs to the polling repository. A feature and an epic are no ticket of a run.
12. **RPR-FR-VKOE** The source task of RPR-FR-DFKO is the one of `POD-proof-of-delivery.md` POD-FR-WMGJ. So a run that writes an OpenSpec change names no ticket, and the run that applies the change names the ticket of the task of that change.
    - *Why:* a merge of the planning files alone builds nothing.
12. **RPR-FR-RGHX** A link that fails logs its typed code and the count of the tickets. It changes no state of the run, sets no `pr_note`, and stops nothing. The next end of a run of the same stream links again.
13. **RPR-FR-JOEU** A project that cannot make a pull request ends with a **push only**. The stream branch is pushed when a remote exists. `pr_note` is `no_remote` when the project has no primary remote, `not_github` when the remote is not a GitHub remote, and `no_token` when the project resolves no GitHub token.
14. **RPR-FR-WWSJ** An end that records a `pr_note` moves its run from `waiting` to `completed`. Its work stays committed on the stream branch. The note is a typed code, never a free text. `create_run_pull_request(run_id)` runs the end again, and a success clears the note.
15. **RPR-FR-AWLL** A run records the pull request as `pull_request`: `{ number, url, state, head, base, created_at, state_checked_at }`. `state` is `open`, `merged` or `closed`. `closed` means closed with no merge. Every run of the stream that ended in that pull request holds the same record.
16. **RPR-FR-LXUO** The application also writes the newest pull request of a stream's runs to the stream record as `pull_request` (per `WKS-work-streams.md` WKS-FR-IJNP). Each recorded state change of a run's pull request updates the stream record in the same write.
16. **RPR-FR-ONCM** The application reads the state of each run pull request that is `open` in the background, on the polling interval of `GPP-github-polling.md` GPP-FR-NLPG and with each background refresh of `../ui/UFM-update-from-main.md` UFM-FR-KWDJ. The second schedule needs no polling setting and no `waiting` run. Both are schedules of a window, and RPR-FR-ZGIX serves a project with no window. `refresh_run_pull_request(run_id)` reads one now. A read that fails keeps the last state and sets nothing else. A change of state emits `"graduation run changed"` for each run it concerns. A `waiting` run whose stream record holds no `open` pull request is read by its own record.
16. **RPR-FR-ZGIX** Where no background read of an open project started in the last 6 minutes, the backend starts one itself. It looks once a minute, for each open project in its own context (per `PWN-project-windows.md` PWN-FR-VRTN), so a project that no window shows is read too. A background read that runs for one project never takes the place of the read of another project.
    - *Why:* The project of a remote environment stays open after its window closes (per `RNV-remote-environments.md` RNV-FR-DTCH), and its work continues. The time is longer than the 5 minutes of a window, so a window that reads keeps its own schedule and no pull request is read two times.
16. **RPR-FR-GXVM** `refresh_stream_pull_requests()` does the read of RPR-FR-ONCM for every stream of the project now, and answers when the read is done. It first waits for a background read that runs. It returns `unread`, the number of pull requests with no state read, which includes those that RPR-FR-LAWK left out. Any other failed read does not stop the read of the others.
16. **RPR-FR-LAWK** A read of several pull requests, in the background or by RPR-FR-GXVM, stops at the first answer `github_rate_limited` or `github_token_rejected`. It sends no request for the pull requests that are left. The watch of `AWK-assisted-work.md` AWK-FR-QZLN stops with it.
16. **RPR-FR-FZRA** A background read that GitHub refuses waits 5 minutes. Each further refusal doubles that, up to 1 hour. A 404 holds that pull request, and a 401 or 403 each one of the project. The read of the state and the watch of `AWK-assisted-work.md` wait apart. An answer, a change of a stored token, `refresh_run_pull_request` and `refresh_stream_pull_requests` end the wait.
17. **RPR-FR-SRPD** When a pull request reads `merged`, the application first ends its runs on the terms of RPR-FR-KWCA. It then removes the stream of the run through the removal of `WKS-work-streams.md` WKS-FR-EIBC with no `stream_unmerged` check. The refusals of `stream_busy`, `stream_has_runs`, `stream_active` and `stream_dirty` still hold, and the removal tries again at the next read.
17. **RPR-FR-LQTB** The removal of RPR-FR-SRPD keeps a stream that has a `completed` run of RPR-FR-SOHA whose own pull request does not read `merged`. The commits of that run came after the merge, so the stream branch can be their only copy.
18. **RPR-FR-NQZY** When a pull request reads `closed`, the application ends its runs on the terms of RPR-FR-KWCA and keeps the stream, its branch and its working copy. The run shows the state. `create_run_pull_request` then creates a new pull request on the terms of RPR-FR-UCXK.
19. **RPR-FR-TPMQ** `create_run_pull_request(run_id)` runs the pull request end for a `completed` or `waiting` run that has a stream and holds no `open` or `merged` pull request. For a run that holds one, it returns that record and creates nothing. For any other run it returns the typed `pull_request_not_applicable`.
20. **RPR-FR-INSP** `get_run_pull_request(run_id)` returns `{ target_branch, pull_request, pr_note }` and writes nothing. A run with no pull request returns `pull_request` and `pr_note` as null. An unknown run returns the typed `unknown_run`.
21. **RPR-FR-QQZA** The end writes no commit to `target_branch`. It needs no confirmation of the main branch write guard (per `GTC-git.md` GTC-FR-JWOL), because it writes the stream branch alone.
22. **RPR-FR-SHYE** No operation merges a stream branch into another branch on the author's machine. The pull request is the one route by which stream work reaches the target branch.
23. **RPR-FR-BWQV** The end logs through `LGC-logging.md` each start, each push, each creation, each recorded note and each state change, with the run id, the pull request number and the typed note. The record of each GitHub request of the end names the kind of identity that acted, `app` or `author`. No log record holds a token or a file's content.
24. **RPR-FR-KWCA** A run that records an `open` pull request is `waiting`, whether Assisted work is on or off. A `waiting` run whose pull request reads `merged` or `closed` becomes `completed`. A `completed` run that records an `open` pull request becomes `waiting` while its stream stands.

## Contract surface

### Tauri commands
Names match `../ui/GRU-graduation-runs.md` byte-for-byte:

- `"get run pull request (run id)"` → `get_run_pull_request(run_id)` → `RunPullRequestStatus`. No side effect.
- `"refresh run pull request (run id)"` → `refresh_run_pull_request(run_id)` → `RunPullRequestStatus`. Side effects: the run record is updated, and the stream is removed where RPR-FR-SRPD applies.
- `"refresh stream pull requests"` → `refresh_stream_pull_requests()` → `StreamPullRequestRefresh`. Side effects: those of `refresh_run_pull_request` for each stream of the project whose pull request is `open`, and the removal of RPR-FR-SRPD for each stream whose pull request is `merged` (RPR-FR-GXVM).
- `"create run pull request (run id)"` → `create_run_pull_request(run_id)` → `RunPullRequestStatus`. Async. Side effects: archive commits on the stream branch, a push, a pull request on GitHub, and the run record.

### Events
- `"graduation run changed"` — payload `{ run_id, state }`. Emitted when `pull_request` or `pr_note` of a run changes (RPR-FR-ONCM).
- `"work streams changed"` — payload `{ project_key }`. Emitted when the removal of RPR-FR-SRPD removes a stream.

### Payload shapes
```
RunPullRequestStatus {              // camelCase on the wire
  target_branch,                    // RPR-FR-SRXY
  pull_request,                     // RunPullRequest or null
  pr_note                           // PullRequestNote or null
}

StreamPullRequestRefresh {          // camelCase on the wire
  unread                            // RPR-FR-GXVM: a count, 0 when each read answered
}

RunPullRequest {
  number, url,
  state,                            // "open" | "merged" | "closed"
  head, base,
  created_at,                       // RFC 3339 UTC
  state_checked_at                  // RFC 3339 UTC
}

PullRequestNote =                   // RPR-FR-JOEU, RPR-FR-DOAV, RPR-FR-PVKG, RPR-FR-CRRJ, RPR-FR-HVZD
  | "no_remote" | "not_github" | "no_token"
  | "push_failed" | "create_failed" | "github_app_failed" | "archive_refused"
```

Typed errors: `target_branch_required`, `pull_request_not_applicable`, `unknown_run`, `change_has_pending`, `change_not_archivable`, `archive_failed`, `stream_dirty`.

## Non-functional requirements
- The background read of RPR-FR-ONCM uses the polling interval of `GPP-github-polling.md` GPP-FR-NLPG and the background refresh of `../ui/UFM-update-from-main.md`. The one timer of the backend is that of RPR-FR-ZGIX, and it starts no read while those two schedules keep the reads recent.
- The end runs on a background thread and never blocks the run queue, a checkout or a switch of worktree.
- Every behavior that needs GitHub is exercisable with a stub of the GitHub operations of `GTC-git.md`.
