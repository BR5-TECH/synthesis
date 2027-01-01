# GitHub polling

**Spec code:** `GPP`
**HLD:** GH-2

## Intent
The backend that finds project work which is ready to start on GitHub and lets the author claim it. It polls the repository that GitHub publication resolves, keeps the open issues of the GitHub type `Task` whose Status in one selected GitHub Project is the configured **Ready status**, and on a claim moves the issue to the configured **In Progress status**, records a pending claim on this machine, and creates an immutable **GitHub-shadow task** that the existing graduation-start dialog then graduates. It reuses the project's GitHub token and the publication remote resolution, so it adds no token flow and no repository setting. Out of scope: a second publication flow, any edit of an issue's title, body, labels, or comments, closing an issue or setting it to Done, attachments, GitHub Features, and the final completion state, which the project's CI/CD owns.

## Functional requirements
1. **GPP-FR-WOIM** Every GitHub request of this module goes to the host of the polling repository through the GraphQL URL that `GTS-github-token-storage.md` GTS-FR-PDWB resolves from that host, authenticated with the secret the open project resolves through `GTS-github-token-storage.md` (GTS-FR-13). No secret is stored, copied, or returned in any polling state, view, event, error, log record, task record, or project-local record.
2. **GPP-FR-OVOS** The selected GitHub Project is also the project's delivery where the delivery source resolves to `github` (per `DSR-delivery-source.md` DSR-FR-AECK). A change of the selection changes which plan the Map tab shows.
2. **GPP-FR-RGNM** The **polling repository** is the remote that `GHP-github-publication.md`'s `resolve_publication_repository()` resolves, with its persisted remote selection (GHP-FR-HVQG). Where it resolves none, a poll fails with that refusal code. This module stores no repository of its own.
3. **GPP-FR-NLPG** The **polling settings** are one selected GitHub Project, stored as its stable node ID, one polling interval, and the names of the **Ready status**, the **In Progress status**, and the **Blocked status**. All five are project-public and are read and written through `PSS-project-settings-storage.md` (PSS-FR-OPQD). The **GitHub Project settings** section of the Settings window presents them beside the publication settings that `GHP-github-publication.md` (GHP-FR-KVRH) owns.
4. **GPP-FR-HZDD** The interval is unset or one of `1`, `5`, `15`, `30`, and `60` minutes. `set_github_polling_settings` refuses any other value with `invalid_interval` and writes nothing.
5. **GPP-FR-WYRP** `list_github_projects()` returns every GitHub Project the token can read that belongs to the viewer or to the polling repository's owner, each with its node ID, title, owner login, and number, without duplicates. It changes nothing on GitHub.
6. **GPP-FR-DEZO** The **configuration** is valid only when the selected Project resolves, the token can read it, its single-select field named `Status` exists, and the Ready status and the In Progress status each resolve to an option of that field (GPP-FR-VXSB). A Project that does not satisfy this carries the typed error naming the cause.
7. **GPP-FR-VXSB** A stored status name resolves to the option whose name is exactly that name. An unset status name resolves to the first option, in the order of the field, whose name equals its default name, `Ready`, `In Progress`, or `Blocked`, case-insensitively. A stored name never resolves to an option of another name.
   - *Why:* a status that GitHub renamed or deleted must stop polling until the author chooses again, and never move issues through a status that the author did not choose.
7. **GPP-FR-BLVX** The Blocked status takes no part in the configuration of GPP-FR-DEZO and causes no configuration error. It resolves on the terms of GPP-FR-VXSB also where the Ready status or the In Progress status resolves to no option. Where it resolves to no option, no item is blocked by its `Status` (per `FDL-flow-delivery.md` FDL-FR-SBLQ).
8. **GPP-FR-NNSJ** `list_github_project_statuses(project_node_id)` returns the options of the single-select `Status` field of that Project, each with its option ID and name, in the order of the field. It refuses with `project_unavailable` or `status_field_missing`, and with the request errors of a poll. It changes nothing on GitHub or on disk.
9. **GPP-FR-EHRC** The configuration errors are `project_unavailable` for a missing or unreadable Project, `status_field_missing`, `ready_option_missing` where the Ready status resolves to no option, and `in_progress_option_missing` where the In Progress status resolves to no option. Each carries displayable text that tells the author what to choose or change in the GitHub Project settings section of Project settings.
10. **GPP-FR-YNOT** A configuration that is `invalid` with `ready_option_missing` or `in_progress_option_missing` names the **missing status**: the stored name that resolves to no option, or the default name where no name is stored. Its displayable text names that status and the Project, and asks the author to choose an option.
11. **GPP-FR-IURX** `set_github_polling_settings(project_node_id, interval_minutes, ready_status, in_progress_status, blocked_status)` persists the five values, then validates a selected Project at once and records the configuration state. A `null` Project clears the selection and the three status names, and puts the configuration in the `unset` state. An empty status name is stored as unset.
12. **GPP-FR-DBPI** `set_github_polling_settings` refuses with `duplicate_status_option` and writes nothing when two of the Ready status, the In Progress status, and the Blocked status hold the same name.
13. **GPP-FR-ANDE** While the configuration state is `invalid`, no poll runs, `poll_github_ready_issues` refuses with `polling_configuration_invalid`, and claims refuse on the same terms. The state stays `invalid` until the next `set_github_polling_settings` validates again.
14. **GPP-FR-BOQX** An issue is **eligible** only when it is open, its GitHub issue type is `Task`, it belongs to the polling repository, and its `Status` value in the selected Project is exactly the name of the option that the Ready status resolves to. No label is read or required.
15. **GPP-FR-XSKT** A poll reads the selected Project's items, validates the configuration on the terms of GPP-FR-DEZO, and keeps the eligible issues. Each kept row carries the repository host, owner, and name, the issue number, the title, the issue URL, and the Status name.
16. **GPP-FR-QCAM** A poll excludes an eligible issue that a GitHub-shadow task or a pending claim already names, by repository host, owner, name, and issue number. Such an issue is shown through its shadow-task row or its pending claim alone.
16. **GPP-FR-ATQQ** Each poll, timed or manual, also starts an update of the ticket index where ticket search is on (per `TIX-ticket-index.md` TIX-FR-DZLE). The poll does not wait for the update, and the update changes no result of the poll.
17. **GPP-FR-GPYE** A poll that succeeds replaces the snapshot rows, clears the stale mark and the last error, and records the instant of success.
18. **GPP-FR-PUXT** A poll that fails keeps the rows of the last successful poll, marks them stale, records the typed error with displayable text, and emits one diagnostic log record through `LGC-logging.md` naming the error code. A configuration error is recorded as the configuration state instead (GPP-FR-ANDE).
19. **GPP-FR-XZTP** At most one poll runs at a time per open project. A `poll_github_ready_issues` call made while a poll is in flight starts no second poll and returns the current view with `polling` true.
20. **GPP-FR-ELWS** A poll result is **discarded** when the open project, its active worktree, or the polling settings changed after the poll started. A discarded result changes no row, no stale mark, and no notification delta.
21. **GPP-FR-DATH** The **polling session** starts when a project opens or its active worktree changes and ends when either changes again or the project closes. The session holds the issue keys of the previous successful poll and the keys already reported, in memory only.
22. **GPP-FR-YROY** A successful poll reports as **new** each eligible issue that is absent from the previous successful poll of the session and not yet reported in the session. The first successful poll of a session compares against an empty result.
23. **GPP-FR-RRPB** A failed, discarded, or refused poll reports no new issue. An issue reported once is never reported again in the same session, even when it leaves the result and comes back.
24. **GPP-FR-TYOV** `"github polling changed"` is emitted after every change of the view: a poll that settles, a settings change, a configuration check of a delivery plan load (per `GDP-github-delivery-plan.md` GDP-FR-QSHX), a claim, a retry, and an acknowledgement. Its payload carries the new issues of the poll that caused it, each with its number and title, and an empty list for every other cause.
25. **GPP-FR-IFVC** `claim_ready_issue(issue_number)` re-fetches the issue from GitHub immediately before it changes anything. Where the re-fetched issue is no longer eligible (GPP-FR-BOQX), it refuses with `task_not_ready` and changes nothing.
26. **GPP-FR-ILGG** After the re-fetch, the claim changes the issue's `Status` in the selected Project to the option that the In Progress status resolves to, before it writes anything locally. It reads the two statuses from the polling settings and never from fixed names. Where that update fails, it refuses with `status_update_failed`, writes no pending claim, creates no task, and opens nothing.
27. **GPP-FR-DHQM** After the status update succeeds, the claim writes one **pending claim** to the project-local store (per `PSS-project-settings-storage.md` PSS-FR-TXBB) before it creates a task. The record names the repository host, owner, and name, the issue number, the issue URL, the selected Project node ID, and the shadow task ID once one exists.
28. **GPP-FR-XPUO** The claim then creates one GitHub-shadow task through `DRS-task-storage.md`'s `create_github_shadow_task` (DRS-FR-INCJ), named from the re-fetched title and holding the re-fetched body as its prompt. It reuses a shadow task that already names the same issue rather than creating a second one.
29. **GPP-FR-CWGH** After the shadow task exists, the claim writes its ID into the pending claim and returns the task's ID and name. A failure to create the task returns `shadow_task_create_failed` and leaves the pending claim and the GitHub status as they are.
30. **GPP-FR-DGWL** The claim starts no graduation. The caller opens the graduation-start dialog of `../ui/GSD-graduation-start-dialog.md` for the returned task.
31. **GPP-FR-BSLI** `acknowledge_github_claim(issue_number)` removes the pending claim for that issue of the polling repository. The caller invokes it only after the graduation-start dialog has opened for the shadow task.
32. **GPP-FR-IGER** A pending claim survives an application restart and appears in the view until it is acknowledged. A claim that refuses before the status update leaves no pending claim.
33. **GPP-FR-TOED** `retry_github_claim(issue_number)` re-fetches the issue for its latest title and body and performs only the unfinished local steps: it creates the shadow task only where the pending claim names no existing task and no shadow task names the issue. It never changes the GitHub status.
34. **GPP-FR-KSMZ** `retry_github_claim` against an issue that holds no pending claim refuses with `no_pending_claim`. A re-fetch that fails refuses with its typed error and keeps the pending claim.
35. **GPP-FR-RAQP** At most one claim or retry runs at a time for one issue. A second call for the same issue while one runs refuses with `claim_in_progress`, and `claim_ready_issue` against an issue that holds a pending claim refuses with `claim_pending`.
36. **GPP-FR-UBDE** The view lists every GitHub-shadow task of the project, whatever its status, with its task ID, name, status, repository host, owner, and name, issue number, issue URL, Project node ID, and whether a graduation run holds it, read from `"list tasks"` data and never cached.
37. **GPP-FR-ZLBF** A cancelled graduation-start dialog and a failed graduation start change nothing here: the issue stays in the In Progress status on GitHub, and the shadow task stays available to graduate.
38. **GPP-FR-CRWY** No operation of this module sets an issue to Done, closes an issue, or edits its title, body, labels, or comments. After a shadow task graduates, the issue stays in the In Progress status.
39. **GPP-FR-WOLE** `open_ready_issue(issue_number)` opens the OS default browser at the URL of that issue in the current snapshot rows or pending claims. It refuses an issue that neither holds, and any URL that is not an HTTPS issue address of the polling repository on its host.
40. **GPP-FR-WKZF** Every failure of a poll, a claim, a retry, or an acknowledgement emits one log record through `LGC-logging.md` with the operation, the error code, and the issue number where one applies. No record carries a token, an `Authorization` header, an issue body, or a credentialed URL.
41. **GPP-FR-SUFH** The typed error vocabulary is exactly `no_project_open`, `polling_unconfigured`, `polling_configuration_invalid`, `invalid_interval`, `duplicate_status_option`, `project_unavailable`, `status_field_missing`, `ready_option_missing`, `in_progress_option_missing`, the remote refusals of `GHP-github-publication.md` GHP-FR-ZRFP, `github_host_mismatch`, `github_unreachable`, `github_rate_limited` (per `GTC-git.md` GTC-FR-HZXW), `github_request_failed`, `task_not_ready`, `claim_pending`, `claim_in_progress`, `no_pending_claim`, `status_update_failed`, `pending_claim_write_failed`, `shadow_task_create_failed`, and `issue_not_listed`.
42. **GPP-FR-EWLZ** `poll_github_ready_issues` with no Project selected refuses with `polling_unconfigured` and changes no row.
43. **GPP-FR-RHWE** While the project holds a `waiting` run, the timed schedule also runs with no polling Project selected, at the stored interval, else every 5 minutes. It then reads the pull requests of runs alone, through `watch_run_pull_requests`. Opening such a project reads them at once (per `AWK-assisted-work.md`).
43. **GPP-FR-JOKP** The publication settings of `GHP-github-publication.md` (GHP-FR-KVRH) change no polling setting, configuration state, snapshot row, claim, eligibility rule, or Status value. A poll and a claim read the `Task` Type of GPP-FR-BOQX and never the parent issue Types, the sub-issue Type, or the Type mapping of `DSR-delivery-source.md`. Saving either group of settings leaves the other group's stored values unchanged.
44. **GPP-FR-HSTD** The Project listing, the Project item reads, the `Status` field and option reads, the Status update of a claim, and the issue re-fetch of a claim use the GraphQL URL of the host of the polling repository. Where the host of the token differs from the host of the polling repository, a poll refuses with `github_host_mismatch` and makes no request.
45. **GPP-FR-HSTE** The issue URL of a row, a claim, and a shadow task is the address that GitHub returned for the issue, on the host of the polling repository. A pending claim and a shadow-task link keep the repository host with the owner and the name, and one stored without a host reads as `github.com`.

## Contract surface
Every operation is a Tauri command. The Git bottom panel (`../ui/GIT-git.md`) and the GitHub Project settings section of the Settings window (`../ui/SET-project-settings.md`) invoke them. The quoted name is the canonical operation name and matches those specs' "Delegated to backend (abstract)" lines byte-for-byte.

### Record shapes
```
GithubPollingInterval = 1 | 5 | 15 | 30 | 60

GithubPollingSettings {
  project_node_id,        // string | null (GPP-FR-NLPG)
  interval_minutes,       // GithubPollingInterval | null (GPP-FR-HZDD)
  ready_status,           // string | null — the Ready status name (GPP-FR-VXSB)
  in_progress_status,     // string | null — the In Progress status name (GPP-FR-VXSB)
  blocked_status          // string | null — the Blocked status name (GPP-FR-BLVX)
}

GithubProjectStatusOption {
  id, name                // one option of the Project's `Status` field (GPP-FR-NNSJ)
}

GithubProjectOption {
  node_id, title, owner_login, number
}

GithubPollingConfiguration {
  state,                  // "unset" | "unchecked" | "valid" | "invalid"
  error_code,             // one GPP-FR-EHRC code; null unless "invalid"
  error,                  // displayable text; null unless "invalid"
  missing_status,         // the missing status name (GPP-FR-YNOT); null otherwise
  project_title           // string | null
}

GithubReadyIssue {
  repository_host, repository_owner, repository_name, issue_number, title, url, status
}

GithubPendingClaim {
  repository_host, repository_owner, repository_name, issue_number, issue_url,
  project_node_id,
  draftId,                // string | null until the shadow task exists
  claimed_at              // RFC 3339 UTC
}

GithubShadowTaskRow {
  task_id, name, status, // status: "github_shadow" | "graduated"
  repository_host, repository_owner, repository_name, issue_number, issue_url, project_node_id,
  locked                  // bool — a non-terminal graduation run holds the task
}

GithubPollingView {
  settings,               // GithubPollingSettings
  configuration,          // GithubPollingConfiguration
  repository,             // { host, owner, name } | null
  polling,                // bool — a poll is in flight
  tasks,                  // GithubReadyIssue[] of the last successful poll
  stale,                  // bool
  last_error_code,        // string | null
  last_error,             // displayable text | null
  last_success_at,        // RFC 3339 UTC | null
  pending_claims,         // GithubPendingClaim[]
  shadows                 // GithubShadowTaskRow[]
}

GithubClaimResult { task_id, task_name }
```

`unchecked` is the state of a selected Project that no poll, no settings write, and no delivery plan load (per `GDP-github-delivery-plan.md` GDP-FR-QSHX) has validated yet in this session. It permits polling, it permits a delivery plan load, and it permits the plan tools of an agent (per `MPR-map-plan-proposals.md` MPR-FR-ZCAM).

### Tauri commands
- `"list github projects"` → `list_github_projects()` → `GithubProjectOption[]` (GPP-FR-WYRP).
- `"get github polling state"` → `get_github_polling_state()` → `GithubPollingView`. A read that contacts no network.
- `"list github project statuses (project node id)"` → `list_github_project_statuses(project_node_id)` → `GithubProjectStatusOption[]` (GPP-FR-NNSJ).
- `"set github polling settings (project node id, interval minutes, ready status, in progress status, blocked status)"` → `set_github_polling_settings(project_node_id, interval_minutes, ready_status, in_progress_status, blocked_status)` → `GithubPollingView` (GPP-FR-IURX, GPP-FR-DBPI).
- `"poll github ready issues"` → `poll_github_ready_issues()` → `GithubPollingView` (GPP-FR-XSKT, GPP-FR-XZTP).
- `"claim github task (issue number)"` → `claim_ready_issue(issue_number)` → `GithubClaimResult` (GPP-FR-IFVC). The claim, retry, and acknowledge commands are invoked by `../ui/GIT-git.md` (GIT-FR-NQTZ) and `../ui/MDL-map-delivery-lens.md` (MDL-FR-QEXS).
- `"retry github claim (issue number)"` → `retry_github_claim(issue_number)` → `GithubClaimResult` (GPP-FR-TOED).
- `"acknowledge github claim (issue number)"` → `acknowledge_github_claim(issue_number)` (GPP-FR-BSLI).
- `"open github task issue (issue number)"` → `open_ready_issue(issue_number)` (GPP-FR-WOLE).

Every command errors with `no_project_open` when no project is open.

### Events
- `"github polling changed"` — payload `{ new_issues: [{ issue_number, title }] }` (GPP-FR-TYOV). Consumed by `../ui/GIT-git.md`, `../ui/SET-project-settings.md`, `../ui/NTF-notifications.md`, and `../ui/MDL-map-delivery-lens.md`.

### Consumed from other modules
- `resolve_github_token_secret(remote_host)` — `GTS-github-token-storage.md` (GTS-FR-13).
- `resolve_publication_repository()` — `GHP-github-publication.md` (GHP-FR-YDAN).
- `load_github_polling_settings()`, `save_github_polling_settings(settings)`, `load_github_pending_claims()`, and `save_github_pending_claims(claims)` — `PSS-project-settings-storage.md` (PSS-FR-OPQD, PSS-FR-TXBB).
- `create_github_shadow_task(name, prompt, link)` and `list_tasks` — `DRS-task-storage.md` (DRS-FR-INCJ, DRS-FR-08).

## Non-functional requirements
- A poll is one remote resolution and a small, bounded number of GraphQL reads, whatever the number of tasks.
- Every network call runs off the window thread and is bounded by a request timeout, so a slow GitHub never freezes the application.
- `get_github_polling_state` answers from memory and disk alone, so the Git panel and Project settings render at once.
- Polling state outside the pending claims lives in memory for the polling session and is never written to disk.
