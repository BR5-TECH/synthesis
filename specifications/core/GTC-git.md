# Git

**Spec code:** `GTC`
**HLD:** ST-4, ST-5, ST-6

## Intent
Backend anchor for the UI Git surface (`../ui/GIT-git.md`). Locks the v1 operation names and payload shapes today so the walking skeleton can render the Git panel against typed stub data; the Git engine specification (gitoxide-driven operations, conflict surfacing, output streaming) is deferred to a follow-up spec. The same module reads the commit history of the active worktree and of a branch, answers what a commit changed, answers what a branch changed against the branch it grows from, deletes a local branch together with its linked worktree after re-checking the state it stands in, brings the active worktree's branch up to its upstream on request — at once when Git can, and through a pull run when it cannot — reads a pull request's description and full timeline from GitHub, links a created pull request to the issues it resolves, and tells which branches are main branches that the application writes only after the author confirms. A main branch is the default branch of the repository or a branch that GitHub protects, and a write to it is a decision the author makes once per branch and session, never a side effect of other work. The module also knows GitHub **stacks** of pull requests: it reads whether a branch is in a stack, records on this machine a new branch that stands on top of a stack before the branch has a pull request, and adds a created pull request to its stack, so that stacked work reaches GitHub as a stack without the `gh` program. Git is first-class in v1 because the interactive loop (`author → commit → external agent picks up artifacts`) depends on commit and push. Operations that reach GitHub authenticate with the token the open project resolves to; this module presents that credential but does not own it, store it, or decide which one applies — all of that belongs to `GTS-github-token-storage.md`. Out of scope: multi-remote support and Git-provider pluggability; the PR surface assumes a single primary remote per project.

## Contract surface
Tauri commands — names match `../ui/GIT-git.md` byte-for-byte:

- `"get working tree status"` → `get_working_tree_status(expected_worktree)` → `WorkingTreeStatus` — the complete set of changed paths in the active worktree, each carrying its **staged status and its unstaged status separately** so a path that is both is described as both (GTC-FR-30). `expected_worktree` is optional and is the identity guard of GTC-FR-31: supplied, the read is bound to that one checkout and refuses rather than quietly describing another. The name carries no third term because the guard is optional and a caller that supplies none is served exactly as before. No UI consumer: the change set the Commits panel renders is computed by `CHC-changes.md`.
- `"get diff (for path, for staged set, for branch comparison)"` → `get_diff(scope)` where `scope` is a path, the staged set (no UI consumer), or a branch comparison — a path taken against the merge-base of the current branch and a named target branch, resolved as `CHC-changes.md` CHC-FR-04 resolves it. Returns a typed diff payload (unified-diff hunks for text; an "untouched binary" marker for non-text). The Git panel's commit log does not use it (it uses `get commit file diff`). It is **not** what a Diff tab renders: that tab derives its own comparison from the two revisions it holds, because the target half of it is a buffer the author is editing and a diff computed on disk cannot describe one (`../ui/DFV-diff-viewer.md` DFV-FR-43).
- `"get file revisions for comparison"` → `get_file_revisions(scope)` where `scope` is the same scope `get_diff` takes, and already names the path — passing it a second time would give one call two sources for the file it is about, and a disagreement between them would diff one file against another. Returns `{ old: string | null, new: string | null, is_binary: bool }` — the file's complete text on each side of the comparison, with `null` on a side the comparison has no version for (`old = null` for a file the comparison adds, `new = null` for one it deletes) and both texts omitted when the file is binary. A side that exists but is empty is `""`, not `null`. The staged set names no single file, so it is not a scope this operation serves and it returns a typed error. It reads and returns content only; it computes no diff and writes nothing. Its `old` side is the original revision every mode of `../ui/DFV-diff-viewer.md` compares against, and its `new` side is what tells that tab whether the comparison adds or deletes the file at all (DFV-FR-25); the target the tab renders and edits comes from the artifact's own load and save path instead, which is the one that carries the baseline checksum a write needs.
- `"commit paths (message, paths)"` → `commit_paths(message, paths, expected_worktree)` → `CommitOutcome { commit_id, committed_paths, repositories }`. Creates a commit holding exactly the named paths in each repository that owns one of them, and reports what it recorded (GTC-FR-19, GTC-FR-CHEC). `expected_worktree` is the same optional identity guard `get_working_tree_status` takes (GTC-FR-31), so a caller committing into a checkout it resolved earlier cannot have its commit land in another one; the operation name carries no third term because a caller that supplies none — the Commits panel, committing the checkout it is rendering at that moment — is served exactly as before. This is the commit the application makes; it is invoked by `../ui/CMW-commit-message.md`, whose caller closes the Diff tabs those paths name (`../ui/TAB-tabs.md` TAB-FR-22).
- `"rollback paths (paths)"` → `rollback_paths(paths)` → `RollbackOutcome`. Returns exactly the named paths to the state `HEAD` holds for them in the active worktree — restoring the ones Git tracks and removing the ones it does not — and reports what became of each path on its own (GTC-FR-23, GTC-FR-25). This is the discard the Commits panel performs (`../ui/CHG-changes.md` CHG-FR-62). It is **per-path rather than atomic**, so its outcome names the paths it confirmed on disk and carries a typed failure for every one it did not reach, which is what lets the caller reset the artifact sessions behind the successful paths alone.
- `"get upstream sync state"` → `get_upstream_sync_state()` → `{ has_remote, has_upstream, ahead, behind, repositories }`, the current branch's standing against its upstream, resolved from local refs alone (GTC-FR-21). `repositories` holds one `RepositorySyncState` for each member of the repository set (GTC-FR-OQJB). It is what decides whether a push is offered (`../ui/CHG-changes.md` CHG-FR-37).
- `"stage / unstage paths"` → `stage_paths(paths)` / `unstage_paths(paths)` (no UI consumer).
- `"commit (message, staged set)"` → `commit(message)`. Commits the currently staged set (no UI consumer).
- `"list commit history"` → `list_commit_history()` → `CommitHistory` — at most the latest 100 commits reachable from the active worktree's `HEAD`, newest first (GTC-FR-BQNM).
- `"list commit files (commit id)"` → `list_commit_files(commit_id)` → `[CommitFile]` — the paths one commit changed (GTC-FR-YCEV).
- `"get commit file diff (commit id, path)"` → `get_commit_file_diff(commit_id, path)` → `DiffPayload` — one commit's change to one path (GTC-FR-PDSK).
- `"list branches"` → `list_branches` — returns local and remote branches with the current branch marked.
- `"list branch compare files (name, kind)"` → `list_branch_compare_files(name, kind)` → `BranchComparison` — the paths one branch changed against its base (GTC-FR-YQVD, GTC-FR-MBBH).
- `"get branch compare file diff (name, kind, path)"` → `get_branch_compare_file_diff(name, kind, path)` → `DiffPayload` — one branch's change to one path against its base (GTC-FR-PYVV).
- `"get branch information (name, kind)"` → `get_branch_information(name, kind)` → `BranchInformation` — what one branch is and holds (GTC-FR-TGOI).
- `"inspect branch deletion (name)"` → `inspect_branch_deletion(name)` → `BranchDeletionPlan` — read-only; what deleting a local branch would remove and discard, or the typed refusal (GTC-FR-UMXA).
- `"delete branch (name, delete remote, discard uncommitted)"` → `delete_branch(name, delete_remote, discard_uncommitted)` → `BranchDeletionOutcome` — deletes a local branch, its linked worktree, and optionally its remote branch (GTC-FR-WNZH).
- `"create branch"` → `create_branch(name, from?)`.
- `"checkout branch"` → `checkout_branch(name)`. Accepted only while the project's active worktree is the repository's primary one (GTC-FR-08).
- `"push current branch"` → `push_current_branch` — pushes each affected repository of the repository set (GTC-FR-PQQV) and emits push output incrementally through an event stream owned by this module (mirrors `ADP-adapters.md`'s event-bus pattern for long-running output). Authenticated against a GitHub remote (GTC-FR-09).
- `"push branch (branch)"` → `push_branch(branch)` — pushes the named local branch to the project's primary remote from the checkout that holds it (GTC-FR-RZNQ, GTC-FR-KUVE). It emits on the same channels as `push_current_branch` (GTC-FR-04, GTC-FR-22). Authenticated against a GitHub remote (GTC-FR-09).
- `"pull current branch"` → `pull_current_branch()` → `PullOutcome` — fetches, then brings the active worktree's branch up to its upstream when the branch holds no commit the upstream lacks (GTC-FR-QHMT, GTC-FR-KDRW). A diverged branch is reported and not written. It emits pull output incrementally (GTC-FR-04). Authenticated against a GitHub remote (GTC-FR-09).
- `"reconcile pull (strategy, local tip, remote tip)"` → `reconcile_pull(strategy, local_tip, remote_tip)` → `PullReconcileOutcome` — integrates a diverged branch with its upstream by `"merge"` or `"rebase"`, at the tips the author was shown (GTC-FR-NJUY). Git settles it, or a pull run settles it (GTC-FR-EGIP). It makes no network request and emits on the same channels as `pull_current_branch`.
- `"get default branch update (worktree path)"` → `get_default_branch_update(worktree_path)` → `DefaultBranchUpdate` — what an update from the remote default branch brings into the branch of one worktree, read from local refs alone (GTC-FR-QXHP).
- `"update from default branch (worktree path, strategy, local tip, default tip)"` → `update_from_default_branch(worktree_path, strategy, local_tip, default_tip)` → `PullReconcileOutcome` — integrates the remote default branch into the branch of one worktree by `"merge"` or `"rebase"`, at the tips the author was shown (GTC-FR-USMQ). Git settles it, or a pull run settles it (GTC-FR-JVJT). It makes no network request and emits on the same channels as `pull_current_branch`.
- `"list pull requests (state)"` → `list_pull_requests(state)` → `[PullRequestSummary]` — the PRs of the project's primary GitHub remote, where `state` is `"open"` or `"closed"`. Authenticated (GTC-FR-09, GTC-FR-GXUB).
- `"create pull request (title, body, base, head, draft)"` → `create_pull_request(title, body, base, head, draft)` → `CreatedPullRequest` — opens a pull request from `head` into `base` on the project's primary GitHub remote (GTC-FR-MMFM). It pushes and commits nothing; `push_branch` publishes the head first. Authenticated (GTC-FR-09).
- `"get branch stack (branch)"` → `get_branch_stack(branch)` → `BranchStack` — whether `branch` is in a stack, which branch is its parent, which branch is the top, and which open pull request has `branch` as its head (GTC-FR-TBQW). It says too whether the top has an open pull request (GTC-FR-ZPUA). Stacks that GitHub cannot read give `available` false and no error (GTC-FR-JMVC). Authenticated (GTC-FR-09).
- `"add branch to stack (branch, parent)"` → `add_branch_to_stack(branch, parent)` → `BranchStack` — records on this machine that `branch` stands on top of the stack whose top is `parent` (GTC-FR-LCYE, GTC-FR-OIMF). It sends no write to GitHub. Authenticated (GTC-FR-09).
- `"submit pull request to stack (title, body, base, head, draft)"` → `submit_pull_request_to_stack(title, body, base, head, draft)` → `StackedPullRequest` — creates the pull request as `create_pull_request` does, then adds it to the stack of `base` (GTC-FR-UYGD, GTC-FR-HEXN). A failed stack step does not fail the call. Authenticated (GTC-FR-09).
- `"link pull request issues (number, issues)"` → `link_pull_request_issues(number, issues)` → `PullRequestLinkOutcome` — links a pull request to each issue it resolves by a closing keyword in its description (GTC-FR-ZHVO). It never fails the pull request itself. Authenticated (GTC-FR-09).
- `"get branch write guard (branch, refresh)"` → `get_branch_write_guard(branch, refresh, repository?)` → `BranchWriteGuard` — whether a branch is a main branch, how GitHub protects it, and whether the author confirmed a write to it in this session (GTC-FR-TTSV). An absent `branch` names the branch of the active worktree, and a detached `HEAD` returns a guard with an empty branch that is not a main branch. `refresh` reads the protection again.
- `"confirm main branch write (branch)"` → `confirm_main_branch_write(branch, repository?)` → `BranchWriteGuard` — records the author's confirmation of writes to a main branch, also one that GitHub protects, until the application restarts (GTC-FR-YWRZ). The optional `repository` names a submodule of the repository set (GTC-FR-ZBAL).
- `"get pull request head state (head, base)"` → `get_pull_request_head_state(head, base)` → `PullRequestHeadState` — what stands between a local branch and a pull request for it: whether the remote holds the branch, whether it holds all of it, whether its checkout is clean, and whether it holds a commit its base lacks (GTC-FR-NEIW). Local reads only.
- `"get pull request detail"` → `get_pull_request_detail(id)` → `PullRequestDetail` — the PR's description and header fields, where `id` is the PR number. Authenticated (GTC-FR-09, GTC-FR-ZIHE).
- `"list pull request timeline (id)"` → `list_pull_request_timeline(id)` → `PullRequestTimeline` — the PR's full conversation and activity. Authenticated (GTC-FR-09, GTC-FR-CKTM).
- `"list pull request review comments"` → `list_pull_request_review_comments(id)` (no UI consumer). Authenticated (GTC-FR-09).

### Events
- `"branches changed"` — owned by `WTC-worktree-context.md`; `delete_branch` emits it on the terms of GTC-FR-NPCT.

### Internal (Rust API)
- `push_branch_at(checkout, branch?)` — pushes a branch from a checkout to the project's primary remote: the named branch when one is given, else the branch that checkout has out (GTC-FR-YHDU). Authenticated against a GitHub remote (GTC-FR-09). It is not registered as a Tauri command; `push_current_branch` composes it for the active worktree, `push_branch` composes it for a named branch, and `GRD-graduation.md`'s run driver composes it for a work stream's checkout.
- `fetch_remote_branches()` — updates the repository's remote-tracking refs from the project's primary remote and drops the ones whose upstream branch is gone (GTC-FR-12). Authenticated against a GitHub remote (GTC-FR-09). It is not registered as a Tauri command, so no frontend call can reach it; it is the single fetch primitive in the codebase and `WTC-worktree-context.md` WTC-FR-22 composes it.
- `branch_tip(name)` — the commit id at the tip of the branch `name` (GTC-FR-FWYK). Read-only; no Tauri command. `EMB-embeddings-index.md` composes it for its root tip (EMB-FR-HDFV).
- `list_files_at(commit, prefix)` — every file of the tree of `commit` below `prefix`, with its path and blob id (GTC-FR-SHLL). Read-only; no Tauri command.
- `read_blob(blob_id)` — the bytes of one blob (GTC-FR-GUSU). Read-only; no Tauri command. `EMB-embeddings-index.md` composes this primitive and `list_files_at` for its root layer (EMB-FR-LGLI).

### Payload shapes
```
RollbackOutcome {
  entries: [RollbackEntryOutcome]    // one per path named in the request, in the order given
}

RollbackEntryOutcome {
  id,                        // the entry's stable path-derived key (ASC-artifact-scanning.md ASC-FR-13)
  path,                      // the project-relative current path that was named
  previous_path?,            // the pre-rename path; present only for a renamed entry
  outcome,                   // "restored" | "removed" | "failed"
  restored_paths: [path],    // project-relative paths confirmed written back to HEAD
  removed_paths: [path],     // project-relative paths confirmed deleted from the working tree
  failures: [PathFailure]    // one per path that did not succeed; empty unless outcome is "failed"
}

PathFailure {
  path,                      // the project-relative path that failed
  kind                       // "not_found" | "permission_denied" | "write_failed"
                             //   | "path_outside_content_root" | "is_directory"
                             //   | "submodule_pointer"
}

CommitOutcome {
  commit_id,                 // the commit of the main repository; the last commit made when the main repository holds none
  committed_paths: [path],   // project-relative; every path that a commit of this call recorded, pointer paths included
  repositories: [RepositoryCommit]   // one per commit made, in the order made
}

RepositoryCommit {
  repository,                // project-relative root of the member; "" for the main repository
  commit_id,
  committed_paths: [path]    // project-relative
}

RepositorySyncState {
  repository,                // project-relative root of the member
  branch?,                   // absent when HEAD is detached
  has_remote,
  has_upstream,
  ahead?,
  behind?
}

PushSummary {               // carried by the "git operation finished" event of push_current_branch
  pushed: [repository],      // the members pushed, in the order pushed
  skipped: [{ repository, reason }]  // reason: "detached_head" | "no_remote"
}

WorkingTreeStatus {
  worktree_path,             // absolute; the active worktree the status describes
  entries: [WorkingTreeEntry]
}

WorkingTreeEntry {
  path,                      // project-relative, at its current location
  staged_status,             // what the index holds against HEAD, or null where it holds nothing:
                             //   "added" | "modified" | "deleted" | "renamed" | "type_changed"
  unstaged_status,           // what the working tree holds against the index, or null where it
                             //   agrees with it: "modified" | "deleted" | "renamed"
                             //   | "type_changed" | "untracked"
  previous_path?             // the pre-rename path; present only for a renamed entry
}
```

At least one of the two statuses is non-null, and both are non-null for a path staged and then changed again — the combined state Git reports as two letters (GTC-FR-30).

```
CommitHistory {
  branch?,                   // the active worktree's current branch; absent when detached
  is_detached,
  head_id?,                  // full id at HEAD; absent when the branch has no commit
  commits: [CommitSummary]   // at most 100, newest first
}

CommitSummary {
  id,                        // full commit id
  short_id,
  author_name,
  author_email,
  authored_at,               // Unix seconds, UTC
  subject,                   // first line of the message
  message,                   // the whole message
  refs: [string]             // short names of the local and remote-tracking branches whose tip is this commit
}

CommitFile {
  path,                      // project-relative, as the commit leaves it
  previous_path?,            // the pre-rename path; present only for a renamed or copied entry
  status,                    // "added" | "modified" | "deleted" | "renamed" | "copied" | "type_changed"
  is_binary
}

BranchInformation {
  name,                      // local branch name, or the remote-tracking branch's short name
  kind,                      // "local" | "remote"
  upstream?,                 // short name of the upstream; local branches only
  is_current,                // checked out in the active worktree
  worktree?,                 // { path, name, is_active, is_primary }: the worktree that has it checked out
  stream?,                   // { stream_id, stream_name }: the work stream whose branch it is
  tip,                       // CommitSummary of the branch tip
  commits: [CommitSummary]   // at most 100 reachable from the tip, newest first
}

BranchComparison {
  branch,                    // the compared branch, as named
  kind,                      // "local" | "remote"
  base,                      // the base branch's short name
  merge_base?,               // full id of the merge base; absent when same_as_base is true
  same_as_base,              // true when the branch is its own base; files is then empty
  files: [CommitFile]        // the paths changed from the merge base to the branch tip
}

BranchDeletionPlan {
  branch,
  worktree?,                 // { path, name, is_active, is_primary }; the linked worktree the deletion removes
  worktree_lock?,            // { reason? }; present when that linked worktree is locked (GTC-FR-IVPE)
  stream?,                   // { stream_id, stream_name, busy_run_id, ahead_of_base }; present for a work stream's branch
  uncommitted_paths: [path], // complete set the deletion would discard; empty when none
  remote_branch?             // short name of the associated remote-tracking branch, when one exists
}

BranchDeletionOutcome {
  branch,
  removed_worktree_path?,    // present when a linked worktree was removed
  remote: {
    requested,               // the caller's delete_remote choice
    state,                   // "not_requested" | "deleted" | "failed"
    branch?,                 // the remote branch, when one was named
    error?                   // the typed error, when state is "failed"
  }
}

PullRequestSummary {
  number, title,
  state,                     // "open" | "closed" | "merged"
  is_draft, author, head_branch, base_branch,
  head_is_fork,              // true when the head repository is not the base repository
  created_at, updated_at     // RFC 3339
}

PullRequestDetail {
  number, title, state, is_draft, author, body, url,
  head_branch, base_branch,
  created_at, updated_at,
  closed_at?, merged_at?
}

CreatedPullRequest {
  number,                    // the pull request's number
  url                        // the address of its page on the host of the remote
}

PullRequestHeadState {
  head,                      // the local branch, as named
  base,                      // the base the answer is about; the default branch when none was named
  has_remote,                // the project has a primary remote
  remote_branch_exists,      // the primary remote has a remote-tracking ref of the same name
  unpushed,                  // commits head holds that the remote-tracking ref lacks; null when
                             //   remote_branch_exists is false
  uncommitted_paths,         // [path] the checkout that holds head reports uncommitted (GTC-FR-LEBC);
                             //   empty when no checkout holds head
  ahead_of_base              // commits head holds that base lacks
}

PullRequestIssueRef {
  owner, repository,         // the repository that holds the issue
  number
}

PullRequestLinkOutcome {
  linked: [{ issue: PullRequestIssueRef, way }],  // way: "closing_keyword"
  failed: [{ issue: PullRequestIssueRef, error }],
  closes_on_merge            // true when the base is the default branch GitHub reports
}

BranchStack {
  branch,                    // the branch, as named
  available,                 // GitHub answered the stack reads (GTC-FR-JMVC)
  unavailable_cause?,        // the typed cause, when available is false
  in_stack,                  // GTC-FR-WHEO
  source?,                   // "github" | "local_record" | "pull_request_chain", when in_stack
  stack_number?,             // the GitHub stack that holds the branch, or that its record names
  parent?,                   // the branch below it, or the base branch of the stack for the bottom
  top?,                      // the branch at the top of the stack (GTC-FR-ZPUA), when in_stack
  is_top,                    // top is the branch itself
  top_has_pull_request,      // an open pull request has the top as its head (GTC-FR-ZPUA)
  pull_request?              // { number, title } of the open pull request whose head is the branch
}

StackedPullRequest {
  number, url,               // as CreatedPullRequest
  stack: {
    state,                   // "added" | "created" | "not_added"
    stack_number?,           // the GitHub stack that holds the pull request, for "added" and "created"
    error?                   // the typed cause, for "not_added" (GTC-FR-KQVA)
  }
}

BranchWriteGuard {
  branch,
  is_default,                // GTC-FR-UOUS
  protection,                // "protected" | "unprotected" | "unknown" | "not_applicable"
  protection_error?,         // the typed cause of "unknown"
  is_main,                   // GTC-FR-TTSV
  confirmed,                 // GTC-FR-YWRZ: true when the author confirmed writes to the branch in this session, also for a protected branch
  repository?                // GTC-FR-ZBAL: the project-relative root of the submodule the guard is of; absent for the main repository
}

PullRequestTimeline {
  items: [PullRequestTimelineItem],  // oldest first
  truncated                          // true when GitHub held more than this module reads
}

PullRequestTimelineItem {
  id,
  kind,                      // "comment" | "review" | "review_comment" | "commit" | "event"
  actor?, created_at,
  body?,                     // Markdown text, where the item has one
  review_state?,             // "approved" | "changes_requested" | "commented" | "dismissed" | "pending"
  event?,                    // GitHub's event name, for kind "event"
  path?,                     // the file of a review comment
  commit_id?, subject?       // for kind "commit"
}

PullOutcome {
  state,                     // "up_to_date" | "fast_forwarded" | "diverged" | "refused" | "fetch_failed"
  error?,                    // the typed cause, for "refused" and "fetch_failed"
  branch?, upstream?,        // e.g. "main" and "origin/main", once resolved
  local_tip?, remote_tip?,   // full object ids, once resolved
  ahead, behind,             // commits each side holds that the other lacks
  updated_paths,             // paths a fast-forward changed in the worktree
  refresh                    // the RefreshOutcome of WTC-worktree-context.md, always present
}

DefaultBranchUpdate {
  worktree_path,             // the worktree the read names
  branch,                    // the branch that worktree holds
  default_branch,            // e.g. "main"
  default_ref,               // e.g. "origin/main"
  local_tip, default_tip,    // full object ids
  ahead, behind,             // commits each side holds that the other lacks
  missing_commits,           // [StreamUpdateCommit] of WKS-work-streams.md, the first
                             //   fifty the branch lacks, newest first (GTC-FR-SOWR)
  has_upstream,              // the branch tracks a branch on the primary remote
  rebase_allowed             // false when a rebase would rewrite a published commit (GTC-FR-LLEC)
}

PullReconcileOutcome {
  state,                     // "merged" | "rebased" | "handed_to_run" | "refused"
  error?,                    // the typed cause, for "refused"
  commit?,                   // the new tip of the branch, for "merged" and "rebased"
  updated_paths,
  run_id?, run_title?        // the pull run, for "handed_to_run"
}
```

Typed causes of a pull, carried as `error` of a `"refused"` outcome with nothing written: `"no remote configured"`, `"no branch is checked out"`, `no_upstream`, `upstream_gone`, `upstream_not_on_primary_remote`, `pull_would_overwrite` carrying the paths, `pull_tips_moved`, `pull_in_progress`, `merge_in_progress`, `update_in_progress`, `pull_run_active` carrying the run id, `"direct graduation active"`, and `"work stream busy"`. An update from the default branch also returns `rebase_rewrites_published` as such a cause (GTC-FR-OEXU). `get_default_branch_update` and `update_from_default_branch` return the typed errors of GTC-FR-AKAP in place of a result. A `"fetch_failed"` outcome carries the typed `remote_error` of its refresh.

Typed errors returned by `rollback_paths` itself, in place of an outcome and with nothing written: `"not a git repository"` (GTC-FR-02) and `no_paths_selected` (GTC-FR-27).

Typed error returned by `commit_paths` when a commit in one repository fails after a commit in another one was made: `partial_commit`, carrying the `RepositoryCommit` of each commit made, the repository that failed, and its cause (GTC-FR-TJPJ).

Typed error returned by `get_working_tree_status` and `commit_paths` when the `expected_worktree` they were given is not the project's active worktree, having read nothing and written nothing: `worktree_identity_changed`, carrying the expected path and the active one (GTC-FR-31).

Typed errors of the history and branch operations: `"not a git repository"`, `"unknown branch"`, `unknown_commit`, `path_not_in_commit`, `no_comparison_base`, `no_merge_base`, `path_not_in_comparison`, `not_a_local_branch`, `branch_in_primary_worktree`, `branch_in_active_worktree`, `branch_belongs_to_work_stream`, `"direct graduation active"`, and `worktree_dirty` carrying the complete set of uncommitted paths. The pull request operations return `"no remote configured"`, `not_a_github_remote`, `pull_request_not_found`, the two token errors of GTC-FR-10, `github_token_rejected`, `github_host_mismatch`, `github_rate_limited: <time>` (GTC-FR-HZXW), and `github_unreachable`. `create_pull_request` also returns `pull_request_title_required`, `pull_request_exists`, and `pull_request_rejected: <reason>`, where the reason is the text GitHub gave. `get_pull_request_head_state` also returns `"unknown branch"`. `push_branch` returns `"unknown branch"`, `"no remote configured"`, the two token errors of GTC-FR-10, and the refusal of the remote in its own words. `link_pull_request_issues` returns the errors of the pull request operations. `get_branch_stack` returns `"unknown branch"` for an empty `branch` and `"not a git repository"`, and no other error. `add_branch_to_stack` returns `"unknown branch"`, `stack_unavailable`, `stack_parent_not_in_stack`, `stack_parent_has_no_pull_request`, `stack_parent_not_top`, and `store_unavailable`. `submit_pull_request_to_stack` returns the errors of `create_pull_request`, and its `stack.error` is one of `stack_record_missing`, `stack_parent_has_no_pull_request`, `stack_unavailable`, `stack_busy`, `stack_rejected: <reason>`, `github_token_rejected`, and `github_unreachable`. Every write that runs the check of GTC-FR-JWOL returns `main_branch_write_unconfirmed`, which carries the `BranchWriteGuard`.

## Functional requirements
1. **GTC-FR-01** Every operation listed in the contract surface exists as a Tauri command with a typed payload. In the walking-skeleton build, implementations may return canned working-tree state, canned branch lists, canned diff payloads, and empty PR lists; the UI Git panel must be fully renderable against these stubs.
2. **GTC-FR-02** `get_working_tree_status`, `get_diff`, `get_file_revisions`, `commit_paths`, `rollback_paths`, `get_upstream_sync_state`, `stage_paths`, `unstage_paths`, `commit`, `list_branches`, `create_branch`, `checkout_branch`, and `list_commit_history` operate on the Git repository that owns the currently open project, and specifically on that project's **active worktree** — the checkout that roots the project (per `WTC-worktree-context.md` WTC-FR-03). In standalone mode the repository is the project's own; in co-located mode it is the host code repository. Working-tree state, staging, commits, rollbacks, and checkout all target the active worktree's index and working directory, never another worktree of the same repository. When the project is not inside a Git repository, every command returns a typed "not a git repository" error.
2. **GTC-FR-HYHB** `get_diff`, `get_file_revisions`, `commit_paths`, `rollback_paths` and `get_upstream_sync_state` act over the repository set of the active worktree (per `GSM-git-submodules.md` GSM-FR-VPAS). Each path goes to the repository that owns it (GSM-FR-SIWR, GSM-FR-MUTH).
2. **GTC-FR-CHEC** `commit_paths` makes one commit in each repository that owns a named path, in the order of `GSM-git-submodules.md` GSM-FR-KWWZ. Each commit holds the named paths of its repository on the terms of GTC-FR-19, and the parent commit records the new pointer of each submodule committed (GSM-FR-MPWK).
2. **GTC-FR-GDNR** A commit records a submodule pointer as a submodule entry of the tree, with the commit id of the submodule `HEAD`. It never records a pointer as a file.
2. **GTC-FR-TJPJ** When a commit in one repository fails after a commit in another one was made, `commit_paths` returns `partial_commit` (per `GSM-git-submodules.md` GSM-FR-ZKEJ). The validation of GTC-FR-20 runs over the whole path list before the first commit.
2. **GTC-FR-DGJV** `rollback_paths` restores each path in the working tree and the index of the repository that owns it. A submodule pointer path gets the failure `submodule_pointer` and nothing is written for it (per `GSM-git-submodules.md` GSM-FR-PQZX).
2. **GTC-FR-OQJB** `get_upstream_sync_state()` reports one `RepositorySyncState` for each member of the repository set, on the terms of GTC-FR-21. The top-level fields describe the main repository.
2. **GTC-FR-ZBAL** `get_branch_write_guard` and `confirm_main_branch_write` read and record the guard of the submodule that `repository` names, on the terms of `GSM-git-submodules.md` GSM-FR-KGOP. An absent `repository` names the main repository. A `repository` that is not a member of the repository set returns `"unknown repository"`.
2. **GTC-FR-OVSD** `commit_paths` and `push_current_branch` run the main branch write check on each repository they write, before the first write (per `GSM-git-submodules.md` GSM-FR-GHFY). The refusal of a submodule carries a guard whose `repository` names it.
2. **GTC-FR-PQQV** `push_current_branch` pushes each affected member, skips members, and stops on a failure on the terms of `GSM-git-submodules.md` GSM-FR-REIT, GSM-FR-MJHC and GSM-FR-GTPI. It ends with one `"git operation finished"` event that carries a `PushSummary`.
3. **GTC-FR-PNWE** A commit that fails leaves the index of the repository as it was. No path stays staged for a commit that does not exist.
3. **GTC-FR-03** Every commit this module creates takes its authoring identity (name / email) from the user's Git configuration; this module does not own it. `commit_paths` commits the paths it is given (GTC-FR-19) and `commit` commits exactly the currently-staged set, each with the provided message.
4. **GTC-FR-04** `push_current_branch`, `push_branch` and `pull_current_branch` emit their output incrementally via Tauri events on a stable channel name (`"git output line"`) and emit a terminal `"git operation finished"` event with the final status.
5. **GTC-FR-05** PR operations (`list_pull_requests`, `create_pull_request`, `get_pull_request_detail`, `list_pull_request_timeline`, `list_pull_request_review_comments`) target the project's primary remote. In the walking skeleton they return empty lists / typed "no remote configured" errors when no remote is available; they do not crash the UI.
6. **GTC-FR-06** Force-push and the rewrite of published history are not exposed by this module (matches `../ui/GIT-git.md` GIT-FR-08). A pull by `"rebase"` rewrites only the local commits its upstream does not hold (GTC-FR-SBLF), and an update from the default branch by `"rebase"` rewrites no commit the branch's upstream holds (GTC-FR-OEXU). `delete_branch` is the only author-facing deletion of a branch or a worktree (GTC-FR-WNZH), and it refuses a work stream's branch (GTC-FR-JOWX). Dropping a stale remote-tracking ref (GTC-FR-13) and `rollback_paths` (GTC-FR-23) delete no branch and rewrite no history.
7. **GTC-FR-07** `list_branches` serves the Git panel's branches section and returns the repository's local and remote branches, except `synthesis` and `<remote>/synthesis` (`SBS-synthesis-branch-storage.md` SBS-FR-DNXA), with the active worktree's branch marked current; it carries no worktree association, which is the concern of `WTC-worktree-context.md`'s richer `list_worktrees_and_branches`. The listing is unconditional — it describes the repository, and describing a branch is not offering to check it out, so it returns the same set whichever worktree is active. A work stream's branch is described like any other (per `WKS-work-streams.md` WKS-FR-MFDW), it being a line of work the author reads, diffs and merges rather than a scratch ref. `checkout_branch` and `delete_branch` refuse the branch `synthesis` with a typed error (SBS-FR-GSIT). `checkout_branch(name)` is the single checkout primitive in the codebase: `WTC-worktree-context.md` WTC-FR-10 composes it rather than reimplementing it, so a checkout requested from the Git panel and one requested from the worktree selector take the same path and produce the same re-rooting.
8. **GTC-FR-08** `checkout_branch(name)` returns a typed error and leaves the active worktree's branch, index, and working tree untouched when the checkout cannot proceed — because the active worktree is a linked one rather than the repository's primary checkout (per `WTC-worktree-context.md` WTC-FR-21), because the branch is checked out in another worktree of the repository, or because local modifications would be overwritten. The error variants are the ones `WTC-worktree-context.md` WTC-FR-12 and WTC-FR-21 surface. This command is the single checkout primitive (GTC-FR-07), so these refusals bind every route to a checkout in the application, not only the one that happened to be wired first.

9. **GTC-FR-09** The pull request operations, the stack operations and, when the remote is a GitHub HTTPS remote, `push_current_branch`, `push_branch`, `pull_current_branch`, and `fetch_remote_branches`, authenticate with the secret `GTS-github-token-storage.md` resolves for the open project and the host of the remote (GTS-FR-13). This module obtains the secret at the moment it performs the operation, presents it to GitHub, and neither caches it nor includes it in a return payload; a remote that is not GitHub is unaffected and authenticates as it otherwise would.
    - *Why:* A remote on another provider must keep its own credentials, so only a host that is known to be GitHub receives a token.
10. **GTC-FR-10** When the project resolves no token, an authenticated operation performs no network request and returns a typed error that distinguishes the two cases the UI must respond to differently: `github_token_selection_required` when tokens are stored but the project has not been pointed at one, which the requesting surface answers by opening the token picker (`../ui/GIT-git.md` GIT-FR-10 for the Git panel, `../ui/CHG-changes.md` CHG-FR-45 for the Commits panel, `../ui/WTS-worktree-selector.md` WTS-FR-34 for the top-chrome pull control), and `github_token_missing` when none is stored at all. The distinction is the one `GTS-github-token-storage.md` GTS-FR-10 draws.
11. **GTC-FR-11** No line emitted on the `"git output line"` channel, no `"git operation finished"` payload, and no error returned by any command in this module contains a token secret. A remote URL that would carry an embedded credential is redacted before it reaches the stream, so the push output area of `../ui/GIT-git.md` is safe to read, copy, and paste into an issue.
12. **GTC-FR-12** `fetch_remote_branches()` contacts the project's primary remote and brings the repository's remote-tracking refs into agreement with what that remote publishes: a branch that has appeared gains a remote-tracking ref, a branch that has moved has its ref advanced, and a remote-tracking ref whose upstream branch no longer exists on the remote is dropped. It writes nothing else — no local branch is created, moved, or deleted, `HEAD` is unchanged, and the index and working tree of every worktree are untouched — so a fetch never changes what is checked out anywhere in the repository.
13. **GTC-FR-13** The drop of a stale remote-tracking ref is part of the fetch rather than a separate operation, because a listing that keeps offering branches the remote no longer has misrepresents what can be checked out. It is bounded to remote-tracking refs alone: a local branch whose upstream has disappeared survives the fetch and keeps its content, and nothing on the remote is touched, so the no-deletion rule of GTC-FR-06 holds.
14. **GTC-FR-14** `fetch_remote_branches()` returns a typed `"no remote configured"` error when the project has no primary remote, and the two typed token errors of GTC-FR-10 when it resolves no credential for a GitHub HTTPS remote. In each case no network request is made and no ref is written. A remote that is reachable but refuses the credential, and a remote that cannot be reached at all, return distinguishable typed errors, because the caller presents them differently.
15. **GTC-FR-15** `fetch_remote_branches()` attributes its progress through `PRG-progress-reporting.md` under `kind = "git"` (per PRG-FR-11) and emits nothing on the `"git output line"` channel. A fetch is reported by the status bar for as long as it runs and leaves no transcript in the Git panel's push/pull output area, which stays the record of the operations the author invoked there. A fetch has no destination in the Git panel, so its operation carries no `activation` and its status bar row is not actionable (per `PRG-progress-reporting.md` PRG-FR-TBZN).
16. **GTC-FR-16** `get_file_revisions(scope)` returns each side's content as the comparison defines it: the **new** side is the file as it stands in the active worktree's working directory, for the branch comparison as much as the uncommitted one, because that is the side `get_diff` compares against in both; the **old** side is the blob the comparison's base revision holds — `HEAD` for the uncommitted scope, the merge-base tree for a branch scope, resolved as `get_diff` resolves it. A side the comparison has no version for is returned as `null` rather than as an empty string, so an added file and a file that became empty are distinguishable. A renamed entry's old side is read at its pre-rename path, or the old revision would read as absent and the whole file as an addition.
17. **GTC-FR-17** The two read operations never disagree about a path. A binary file returns neither text and is flagged as binary, matching the marker `get_diff` returns for it — including when the path is binary by `.gitattributes` rather than by its bytes. Line terminators are normalised on both sides, because `get_diff` compares the *filtered* working-directory text: under `core.autocrlf` or an `eol=crlf` attribute a file whose blob is LF and whose checkout is CRLF has no diff, and returning the raw bytes would make the whole-file modes render every line of a Windows checkout as changed under a diff that showed nothing.
18. **GTC-FR-18** A path that resolves outside the project's content root is refused with a typed error rather than read, and a read that fails for any reason other than the file's absence is an error rather than a `null` side — `null` means "this revision has no such file", which the caller renders as a deletion, and a permission failure is not a deletion.
19. **GTC-FR-19** `commit_paths(message, paths)` creates one commit in each repository that owns a named path (GTC-FR-CHEC), holding exactly the named paths, against the active worktree. A named path Git does not track is added to version control and included; a named path absent from the working tree is recorded as a deletion; a named path that was renamed is recorded at both its previous and its current location; every other named path is recorded with its current working-directory content. A path that is not named is left exactly as it was and is absent from the commit — including one that happened to be staged, which stays staged and uncommitted — so the commit holds what the caller asked for and nothing it did not. A successful call returns the new commit's id together with `committed_paths`: **every path the commit recorded**, which is the named set plus the previous location of each rename, because a caller acting on what was committed — the strip closing the Diff tabs a commit has finished with (`../ui/TAB-tabs.md` TAB-FR-22) — must be told what landed rather than left to re-derive it from what it asked for. A call that returns an error of GTC-FR-20 returns no outcome, no commit having been created. The operation is **reached from inside the application as well as from the Git surface**: the commits of other modules that name only their own paths go through this same contract, so the one place a commit of named paths is built stays this one. The sync commits to `synthesis` are not among them: they are made in the hidden worktree (`SBY-synthesis-branch-sync.md` SBY-FR-ZNHC).
20. **GTC-FR-20** `commit_paths` validates before it writes anything. An `expected_worktree` that is not the active worktree returns `worktree_identity_changed` ahead of every other check (GTC-FR-31), because a commit aimed at one checkout must not be corrected into another; an empty or whitespace-only message returns `empty_commit_message`; an empty path list returns `no_paths_selected`; a path resolving outside the content root is refused exactly as GTC-FR-18 refuses one; and a set in which no named path differs from `HEAD` returns `nothing_to_commit`. Each of these leaves the index, the refs, and every working-tree file exactly as they were, and creates no commit object.
21. **GTC-FR-21** `get_upstream_sync_state()` reports the active worktree's current branch against its upstream: `has_remote` says whether the project has a primary remote at all, `has_upstream` whether the branch tracks a branch on it, and `ahead` and `behind` count the commits each side holds that the other does not. It resolves entirely from local refs, makes no network request, and writes nothing, so it describes the remote as the last fetch left it (GTC-FR-12). A branch with a remote configured but no upstream returns `has_upstream = false` with null counts, because it has never been published and a push would publish it; a detached `HEAD` returns the same, since it tracks nothing.
22. **GTC-FR-22** `push_current_branch` and `push_branch` attribute their progress through `PRG-progress-reporting.md` under `kind = "git"` (per PRG-FR-11) as well as streaming on `"git output line"` (GTC-FR-04), so a push is visible in the status bar for as long as it runs. The operation carries the activation destination `{ type: "git_push", branch }` with the name of the branch the push publishes (per `PRG-progress-reporting.md` PRG-FR-KXQW), which the Git panel selects (per `../ui/GIT-git.md` GIT-FR-FZMS). Both channels are surface-agnostic: a push invoked from the Git panel's branches section and one invoked from the Commits panel (`../ui/CHG-changes.md` CHG-FR-43) emit identically and land in the same output area, because a push is one operation however it was started.
22. **GTC-FR-QHMT** `pull_current_branch()` first runs the refresh of `WTC-worktree-context.md` WTC-FR-22 and returns its `RefreshOutcome` as the `refresh` of its `PullOutcome`. A remote leg that failed returns `fetch_failed` with that leg's `remote_error`. A skipped leg returns `refused` with `"no remote configured"`. Neither integrates anything.
22. **GTC-FR-ZWAE** After the fetch, the pull resolves the active worktree's branch and its upstream. It returns `refused` with `"no branch is checked out"` for a detached or unborn `HEAD`, `no_upstream` for a branch that tracks nothing, `upstream_gone` when the upstream's remote-tracking ref is absent, and `upstream_not_on_primary_remote` when the upstream belongs to another remote. Nothing is written.
22. **GTC-FR-KDRW** The pull compares the branch tip with the upstream tip. It returns `up_to_date` when the upstream holds no commit the branch lacks. It fast-forwards when the branch holds no commit the upstream lacks, and returns `fast_forwarded` with `updated_paths`. Otherwise it returns `diverged` with both tips and the `ahead` and `behind` counts, and writes nothing.
22. **GTC-FR-VOXB** Every write of a pull **lands** a new tip on the local branch in the worktree that holds it. The paths that differ between the old and the new tip are compared with the worktree's uncommitted paths (GTC-FR-LEBC). A shared path refuses with `pull_would_overwrite` carrying those paths, and nothing is written. Other uncommitted paths keep their content and index state.
    - *Why:* The author keeps working while a pull runs, so only a change the pull would destroy stops it.
22. **GTC-FR-YLTM** A landing writes the working tree and the index before it moves the branch. A failure of the working-tree write leaves the branch where it was. The landing never forces a checkout over a path that differs from `HEAD`.
22. **GTC-FR-NJUY** `reconcile_pull(strategy, local_tip, remote_tip)` integrates a diverged branch on the author's choice of `"merge"` or `"rebase"`. It resolves the branch and its upstream as GTC-FR-ZWAE does and makes no network request. It returns `refused` with `pull_tips_moved` when the branch tip or the upstream tip differs from the tip it was given, and writes nothing.
22. **GTC-FR-SBLF** When Git settles the integration alone, `reconcile_pull` lands it at once (GTC-FR-VOXB). A `"merge"` lands one merge commit `Merge <upstream> into <branch>` with the parents local tip, then upstream tip. A `"rebase"` replays each local commit onto the upstream tip with its own author, committer and message. It returns `merged` or `rebased` with the new tip as `commit`.
22. **GTC-FR-EGIP** When Git cannot settle the integration, `reconcile_pull` writes no branch and no worktree. It enqueues a **pull run** (per `GRD-graduation.md` GRD-FR-PLSB) through the merge run handoff of `GRB-graduation-rebase.md` and returns `handed_to_run` with the run id and the run title. The refusals of that handoff, the image preflight of GRB-FR-MSNP included, return `refused` with their typed cause.
22. **GTC-FR-TRWC** `pull_current_branch` and `reconcile_pull` return `refused` before any write while the repository update guard is held (`pull_in_progress`, `merge_in_progress`, `update_in_progress`), while a direct run is dispatched on the active worktree (`"direct graduation active"`), while a pull run is live for it (`pull_run_active`), and while its work stream is busy (`"work stream busy"`).
22. **GTC-FR-OYDA** A pull and a reconcile stream their output on `"git output line"` with the operation `pull`, and end with one `"git operation finished"` (GTC-FR-04). The lines name the branch and upstream, then the result: up to date, the fast-forwarded range and commit count, the diverged counts, the new tip, the pull run that took the integration, or the typed refusal.
22. **GTC-FR-IHCE** A pull and a reconcile attribute their progress through `PRG-progress-reporting.md` under `kind = "git"` (per PRG-FR-11) with the label `Pulling <branch>`, for as long as they run. The operation carries no `activation`. The fetch inside a pull reports as GTC-FR-15 states.
22. **GTC-FR-QXHP** `get_default_branch_update(worktree_path)` reads the branch of the named worktree against the remote-tracking ref of the default branch (per `WTC-worktree-context.md` WTC-FR-BURL). It reads local refs alone, makes no network request, and writes nothing.
22. **GTC-FR-SOWR** The read names at most the first fifty commits the branch lacks, newest first, and reports the whole number in `behind`. `ahead` counts the commits the branch holds that the default ref lacks.
22. **GTC-FR-LLEC** `rebase_allowed` is false when the upstream of the branch holds a commit that the branch holds and the default ref lacks. A branch with no upstream has `rebase_allowed` true.
    - *Why:* This module never rewrites published history (GTC-FR-06), so a rebase is offered only where it rewrites local commits alone.
22. **GTC-FR-AKAP** Both default branch operations return `unknown_worktree` for a path that is not a worktree of the repository, `worktree_missing` for one whose directory is gone, `branch_belongs_to_work_stream` for a stream's working copy, `"no branch is checked out"` for a detached `HEAD`, `branch_is_default` for the default branch, and `default_ref_missing` when its remote-tracking ref is absent.
22. **GTC-FR-USMQ** `update_from_default_branch` integrates on the terms of `reconcile_pull` (GTC-FR-NJUY, GTC-FR-SBLF, GTC-FR-TRWC), with the default ref in place of the upstream and the named worktree in place of the active one. Its merge commit reads `Merge <default ref> into <branch>`.
22. **GTC-FR-OEXU** `update_from_default_branch` with `"rebase"` returns `refused` with `rebase_rewrites_published` while `rebase_allowed` is false for the branch, and writes nothing.
22. **GTC-FR-JVJT** An update that Git cannot settle writes no branch and no worktree. It enqueues a pull run whose source is `default_branch` (per `GRD-graduation.md` GRD-FR-PLSB) and returns `handed_to_run` with the run id and the title `Update <branch> from <default branch>`.
22. **GTC-FR-ZRIS** An update streams its output and reports its progress as a reconcile does (GTC-FR-OYDA, GTC-FR-IHCE), with the label `Updating <branch> from <default branch>`. It writes no line for the fetch, because it makes none.

23. **GTC-FR-23** `rollback_paths(paths)` returns each named path to the state `HEAD` holds for it in the active worktree, discarding that path's staged and unstaged changes together rather than either alone. A modified path is rewritten with its `HEAD` content; a path deleted from the working tree is put back; a path added to the index is unstaged and its file removed, `HEAD` holding no such file; a renamed path is undone at both of its locations (GTC-FR-26); and a path Git does not track is removed from the working tree, an untracked file having no `HEAD` state to return to. A path the working tree and `HEAD` already agree on is not an error and needs nothing done to it.
24. **GTC-FR-24** Every filesystem removal this operation performs goes through `FSA-filesystem-access.md`'s `delete_path` (FSA-FR-11) with the file's own path, and no raw filesystem call stands beside it. Only the paths the caller named are removed: a parent directory the removal leaves empty stays exactly where it is, because the caller selected a file and discarding the folder around it would discard a location they did not choose. A named path that resolves to a directory rather than a file is reported as the typed `is_directory` failure and nothing beneath it is touched.
25. **GTC-FR-25** The operation is **per-path rather than atomic**. Each named path is attempted on its own and reported on its own, and a failure at one path neither aborts the run nor undoes a path that has already succeeded. `restored_paths` and `removed_paths` hold only what the operation confirmed on disk; a path that failed appears in `failures` with its typed cause and in neither list, and no path appears in both. An entry's `outcome` follows from those lists: `"failed"` when any of its paths failed, and otherwise `"removed"` when every path it acted on was removed and `"restored"` when any path was written back to `HEAD`. The result therefore never reports as successful a path the operation did not reach — which is the property the caller relies on to decide whose in-memory edits it may discard (`../ui/CHG-changes.md` CHG-FR-63).
26. **GTC-FR-26** A renamed entry is **two path identities and is reported as both**. Its `path` names the current location and its `previous_path` the pre-rename one, and the rollback restores the previous path's `HEAD` content and removes the current one, `HEAD` holding the file only under the name it was committed with. Each identity lands in the list its own result belongs to — the previous path in `restored_paths`, the current path in `removed_paths` — and an identity that failed appears in `failures` while the other keeps whichever list it earned. A caller resetting the editing sessions behind that entry therefore resets exactly the identities the operation reached (`../ui/CHG-changes.md` CHG-FR-63).
27. **GTC-FR-27** `rollback_paths` validates before it writes anything. An empty path list returns `no_paths_selected`; a path resolving outside the content root is refused exactly as GTC-FR-18 refuses one; and a project that is not a Git repository returns the typed error of GTC-FR-02. Each of these returns no outcome at all and leaves the index, the refs, and every working-tree file exactly as they were. A refusal that binds one path alone — a path outside the content root among a set of valid ones — is that path's typed `path_outside_content_root` failure rather than a refusal of the call, on the per-path terms of GTC-FR-25.
28. **GTC-FR-28** The operation's whole reach is the working tree and the index at the paths it was given. It creates no commit, moves and creates and deletes no ref, rewrites no history, stages nothing it was not asked to unstage, and touches no other worktree of the repository; a path that was not named keeps its modification and its index state exactly as they were, including one that happened to be staged. The working-tree change it makes reaches the application as the ordinary debounced `"changes updated"` event of `CHC-changes.md` CHC-FR-16, this operation emitting nothing of its own.
29. **GTC-FR-29** `get_working_tree_status` describes the active worktree resolved at the moment of the call (GTC-FR-02, GTC-FR-31) and returns that worktree's path beside its entries, so a caller that must act on the same checkout it read can compare the two rather than assume they agree. The set is **complete and unclassified**: every path Git reports is present, and the only path it drops is one the repository's ignore rules exclude. It resolves no artifact type, applies no lens, and drops no path for any other reason, which is what makes it the primitive a precondition is read from rather than a surface's change set.
30. **GTC-FR-30** Each entry preserves **what Git reports on each side of the index**. `staged_status` says what the index holds against `HEAD` and is null where it holds nothing; `unstaged_status` says what the working tree holds against the index and is null where the two agree; at least one of the two is non-null, and a path staged and then changed again carries **both**, which is the combined state Git reports as two letters and which neither status alone describes. An untracked path carries `unstaged_status = "untracked"` with no staged status, a rename carries its pre-rename path beside whichever side reports it, and no entry collapses the pair into a single overall state — a caller that needs one composes it, and one that must show the author exactly what stands where has it.
31. **GTC-FR-31** `get_working_tree_status` and `commit_paths` each take an optional **`expected_worktree`**, and where one is given the operation is bound to that identity: it compares the path against the project's active worktree (per `WTC-worktree-context.md` WTC-FR-03) **before it reads or writes anything**, and a mismatch returns `worktree_identity_changed` carrying the expected path and the active one, having read no status, created no commit, and touched no index. Where none is given both behave exactly as they otherwise do, against the active worktree at the moment of the call. The guard exists because a status read and the commit that answers it are two calls the author may switch checkouts between, and a caller carrying one identity through both is what stops a commit aimed at the checkout it was shown from landing in another. A refusal writes nothing, changes no worktree, and leaves the caller to decide what a moved checkout means for the work it was doing.
32. **GTC-FR-32** `get_working_tree_status` is the single working-tree status primitive, and every caller that needs the state of a checkout composes it rather than reading the repository itself. It is read-only under the terms of GTC-FR-06: it writes no ref, no index entry, and no working-tree file.
33. **GTC-FR-YHDU** The push is one primitive, parameterised by the checkout it pushes from and, optionally, by the branch it pushes. `push_current_branch` composes it for the active worktree, `push_branch` for a named branch (GTC-FR-RZNQ), and `GRD-graduation.md`'s run driver for a work stream's checkout (per GRD-FR-PXVJ). Each authenticates on the terms of GTC-FR-09 and reports where its own caller reports.
34. **GTC-FR-RZNQ** `push_branch(branch)` pushes from the first checkout of: a worktree that has `branch` out, the working copy of the work stream whose branch it is, the primary worktree. It pushes `branch` to the branch of the same name on the primary remote, and sets that as the upstream when `branch` has none.
35. **GTC-FR-KUVE** `push_branch(branch)` returns `"unknown branch"` when `branch` is empty or is not a local branch, and `"no remote configured"` when the project has no primary remote. Both return before any network request is made and change no ref.
36. **GTC-FR-BQNM** `list_commit_history()` returns at most the 100 latest commits reachable from the active worktree's `HEAD`, newest first by commit time, with the current branch name or `is_detached`. A branch with no commit returns an empty list. It reads local objects only, writes nothing, and returns `"not a git repository"` outside a repository.
37. **GTC-FR-RFLW** Each `CommitSummary` carries the author's name and email from the commit, the author time, the subject, the whole message, and in `refs` the short names of every local and remote-tracking branch whose tip is that commit. A symbolic `HEAD` pointer of a remote is not a ref.
38. **GTC-FR-YCEV** `list_commit_files(commit_id)` returns the paths the commit changed against its first parent, or against the empty tree for a root commit. A rename carries its previous path. A binary file is flagged. An id that names no commit returns `unknown_commit`. It writes nothing.
39. **GTC-FR-PDSK** `get_commit_file_diff(commit_id, path)` returns the `DiffPayload` of that commit's change to that path against its first parent, with the same hunk and binary-marker shape as `get_diff`. A path the commit did not change returns `path_not_in_commit`, and an unknown id returns `unknown_commit`. It writes nothing.
40. **GTC-FR-TGOI** `get_branch_information(name, kind)` returns the branch's name and kind, its upstream for a local branch, whether it is current, the worktree that has it checked out, the work stream that owns it, its tip, and at most 100 commits reachable from the tip, newest first. A name that is not a branch of that kind returns `"unknown branch"`. It writes nothing.
41. **GTC-FR-UMXA** `inspect_branch_deletion(name)` reads, and writes nothing. It returns the plan of GTC-FR-WNZH for a local branch the deletion would accept, or the typed refusal that `delete_branch` would return at that moment. The plan names the linked worktree to remove and its lock, the work stream, the complete uncommitted path set, and the associated remote branch.
42. **GTC-FR-WNZH** `delete_branch` re-reads the repository before it changes anything and refuses, in this order: `"unknown branch"`, `not_a_local_branch`, `branch_in_primary_worktree`, `branch_in_active_worktree`, `branch_belongs_to_work_stream`, `"direct graduation active"`, and `worktree_dirty` when uncommitted paths exist and `discard_uncommitted` is false. A refusal changes no branch, worktree, file, or remote.
43. **GTC-FR-AVKD** A branch checked out in another, non-active linked worktree is deleted with that worktree: the worktree directory and its registration are removed through `WTC-worktree-context.md` WTC-FR-RDVK, then the local branch. A branch checked out nowhere loses only the branch. The operation switches no branch and no worktree, and the active worktree is untouched.
44. **GTC-FR-IVPE** When the linked worktree that a deletion removes is locked, the plan of GTC-FR-UMXA carries `worktree_lock`, also when the worktree directory is missing. `worktree_lock.reason` is the lock reason that Git records, trimmed. It is absent when Git records no reason or a blank one. A plan for an unlocked worktree carries no `worktree_lock`.
45. **GTC-FR-MSXC** `delete_branch` removes a locked linked worktree with its branch, as GTC-FR-AVKD states, and the lock goes with the registration. A lock is not a refusal.
46. **GTC-FR-LEBC** The uncommitted paths of a worktree are every tracked path that differs from `HEAD` and every untracked path outside application-owned storage, read as `WKS-work-streams.md` WKS-FR-JVLM reads them. With `discard_uncommitted` true, `delete_branch` removes the worktree with those paths. A worktree whose directory is missing reports no path.
47. **GTC-FR-FSRQ** With `delete_remote` true, `delete_branch` first resolves the credential (GTC-FR-09) and refuses with the typed token error of GTC-FR-10 before any change. After the local deletion it deletes the associated remote branch and its remote-tracking ref. A remote failure reports `remote.state = "failed"` with its typed error, and local results stay. With `delete_remote` false, no remote is contacted.
48. **GTC-FR-JOWX** `inspect_branch_deletion` returns the `stream` of a work stream's branch with its working copy's uncommitted paths, its worktree, and `ahead_of_base` counted as WKS-FR-EIBC counts it, and `delete_branch` refuses that branch with `branch_belongs_to_work_stream` naming the stream id. Only `WKS-work-streams.md` WKS-FR-EIBC removes a stream, so no stream check is bypassed.
49. **GTC-FR-NPCT** A `delete_branch` that removes at least a branch emits `"branches changed"` once (per `WTC-worktree-context.md` WTC-FR-25), including when the remote part failed. It emits nothing on refusal. Every inspection, refusal, and result is logged, with counts and branch names but no path content and no secret.
50. **GTC-FR-JUZP** The inspection and deletion records carry `worktreeLocked` as a boolean. No record carries the lock reason.
51. **GTC-FR-GXUB** `list_pull_requests(state)` resolves the host, the owner, and the repository of the primary remote when it is a GitHub remote, and returns every PR of that state, newest update first, following GitHub's pages up to 1000 PRs. `"closed"` includes merged PRs, flagged `merged` in `state`. Each row carries `head_is_fork`: true when the full name of the head repository differs from the full name of the base repository (compared without regard to case), and false when either name is absent. Any other `state` returns a typed error. A remote that is not a GitHub remote returns `not_a_github_remote`.
52. **GTC-FR-ZIHE** `get_pull_request_detail(id)` returns the PR's header fields and its description as written, including an empty one. An unknown number returns `pull_request_not_found`. A token GitHub refuses returns `github_token_rejected`, and an unreachable GitHub returns `github_unreachable`. No request is made while the project resolves no token (GTC-FR-10).
53. **GTC-FR-CKTM** `list_pull_request_timeline(id)` returns, oldest first, every comment, review, review comment, commit, and other activity event GitHub reports for the PR, reading every page up to 1000 items. Each item carries its actor, time, and body when it has one. When GitHub holds more, `truncated` is true. Secrets never appear in any item.
54. **GTC-FR-DWVY** The pull request operations send the token only to the API base that `GTS-github-token-storage.md` GTS-FR-PDWB resolves from the host of the remote, bound the time of every request, never cache the token, and write no token in a log or return value (GTC-FR-11). A failed page after the first returns an error rather than a partial list reported as complete.
55. **GTC-FR-YQVD** `list_branch_compare_files(name, kind)` compares a branch with its base. The base of a work stream's branch is the stream's `base_branch` (per `WKS-work-streams.md` WKS-FR-KDXF). The base of every other local or remote branch is the repository's default branch, resolved as `CHC-changes.md` CHC-FR-13 resolves it. It reads local objects only and writes nothing.
56. **GTC-FR-MBBH** The comparison returns the base, the merge base of the base tip and the branch tip, and the paths changed from the merge base tree to the branch tip tree, with the rename and binary flags of GTC-FR-YCEV. A branch that is its own base returns `same_as_base` true and no path.
57. **GTC-FR-PYVV** `get_branch_compare_file_diff(name, kind, path)` returns the `DiffPayload` of that path from the merge base tree to the branch tip tree, with the hunk and binary-marker shape of `get_diff`. A path the comparison did not change returns `path_not_in_comparison`. It writes nothing.
58. **GTC-FR-QVDE** Both comparison operations return `"unknown branch"` for a name that is not a branch of that kind, `no_comparison_base` when the base names no branch, and `no_merge_base` when the base and the branch share no commit. Each logs its start, its file count, and every error, with branch names but no path content.

59. **GTC-FR-MMFM** `create_pull_request(title, body, base, head, draft)` first checks its arguments: a title that holds nothing but white space returns `pull_request_title_required`, and an empty `head` or `base` returns `"unknown branch"`. It then resolves the owner and repository of the primary remote on the terms of GTC-FR-GXUB and the token on the terms of GTC-FR-10, before any request is made. It sends one request that creates the pull request from `head` into `base`, with the title and the description as given and the `draft` flag, and returns the number and the page address of the pull request GitHub created. It creates no commit, pushes no branch, and changes no ref and no file. A caller that needs the branch on the remote first pushes it with `push_branch`.
60. **GTC-FR-YQAE** `create_pull_request` returns `pull_request_exists` when GitHub reports that a pull request for the same head and base is already open, and `pull_request_rejected: <reason>` for any other refusal of the content, such as a head branch GitHub does not hold or a head with no commit its base lacks. GitHub's refusal of the token returns `github_token_rejected`, and so does an answer that the repository is not found, because a repository that the project's token cannot see is answered that way (as in GTC-FR-GXUB). A failure to reach GitHub returns `github_unreachable`, and so does a redirect answer: the operation does not follow a redirect, because a redirected request is not the creation of a pull request. When GitHub refuses a head branch or a base branch it does not hold, its answer names a field and a code and carries no message text, and the reason of `pull_request_rejected` then names that field and that code, for example `head invalid`. Neither the title, the description, nor the token is written to a log or to an error (GTC-FR-DWVY). Its log records hold the owner, the repository, the branch names, the draft flag, and the number of the pull request.
61. **GTC-FR-NEIW** `get_pull_request_head_state(head, base)` reads local state alone: it makes no network request and writes nothing. `head` must be a local branch, or the call returns `"unknown branch"`. An absent or empty `base` is the repository's default branch, resolved as `CHC-changes.md` CHC-FR-13 resolves it, and a `base` that is neither a local branch nor a remote-tracking branch returns `"unknown branch"`. It reports on the remote as the last fetch left it (GTC-FR-12).
62. **GTC-FR-YWCP** `remote_branch_exists` is true when the primary remote has a remote-tracking ref for `head`, and `unpushed` counts the commits reachable from `head` and not from that ref. `uncommitted_paths` is read from the checkout that holds `head`, whether it is the primary worktree, the active worktree, another linked worktree, or the working copy of a work stream, on the terms of GTC-FR-LEBC, and is empty when no checkout holds `head`. `ahead_of_base` counts the commits reachable from `head` and not from the base, counted as `WKS-work-streams.md` WKS-FR-EIBC counts the commits of a stream.
63. **GTC-FR-FSLC** A GitHub remote is an HTTPS remote whose host is `github.com`, ends in `.ghe.com`, or is the host of a stored token. When the token the project resolves belongs to another host, an authenticated operation returns the typed error `github_host_mismatch` (`GTS-github-token-storage.md` GTS-FR-OBAS), makes no network request, and writes no ref.
64. **GTC-FR-XUAC** The pull request operations use the API base of the host of the remote for every request. `create_pull_request` accepts the page address that GitHub returns only when it is an HTTPS address on that host.
64. **GTC-FR-KDXK** The internal pull request operations accept a credential that their caller gives in place of the project's token. Only `../tools/PRT-pull-request-tools.md` and `RPR-run-pull-request.md` RPR-FR-OQWT give one, an installation token of `GAC-github-app-credential.md`. The rules of GTC-FR-DWVY and GTC-FR-XUAC hold for it. Every Tauri command of this module uses the project's token.
65. **GTC-FR-ZHVO** `link_pull_request_issues(number, issues)` reads the description of the pull request and adds one line `* Resolves <ref>` for each issue that the description does not already resolve. The lines stand together as one block after a blank line. It writes the description back with one update request.
66. **GTC-FR-QJFC** `<ref>` is `#<number>` for an issue of the pull request's repository and `<owner>/<repository>#<number>` for an issue of another repository. Each issue occurs once in the block, and the order of `issues` is the order of the lines. An owner or a repository that is not a GitHub name puts that issue in `failed` with `invalid_issue_reference`.
    - *Why:* GitHub has no public operation that links a pull request to an issue in its Development sidebar, and a closing keyword is the one link GitHub reads from a description.
67. **GTC-FR-WJUG** Each issue in `linked` carries the way `closing_keyword`. When the update request fails, every issue is in `failed` with the typed cause, and the description stays as it was. An empty `issues` makes no request and returns empty lists.
68. **GTC-FR-GNKQ** `closes_on_merge` is true when the base branch of the pull request is the default branch that GitHub reports for the repository. The operation changes no issue, closes no issue, and changes no field of the pull request other than its description. Its log records hold the number and the count of issues, and no description text.
69. **GTC-FR-UOUS** A branch is the **default branch** when it is the default branch that GitHub reports for the primary remote's repository. When that read is not possible, the default branch is the first that exists of the primary remote's `HEAD`, a local `main`, and a local `master`. When none exists, no branch is the default branch.
70. **GTC-FR-VZJR** `protection` is `protected` or `unprotected` as GitHub reports the branch, and `unprotected` when GitHub does not hold the branch. It is `not_applicable` when the primary remote is not a GitHub remote. A read that fails is `unknown`, with its typed cause in `protection_error`.
71. **GTC-FR-TTSV** A branch is a **main branch** when it is the default branch or when its protection is `protected`. The module keeps each protection read for the application session, and `get_branch_write_guard` with `refresh` true reads it again.
72. **GTC-FR-YWRZ** `confirm_main_branch_write(branch)` records a confirmation for the project and the branch, held in memory until the application restarts and never written to disk. A switch of the project does not clear it. A branch whose protection is `protected` is recorded as any other main branch, and the guard of it then reports `confirmed` true.
73. **GTC-FR-JWOL** The **main branch write check** runs before a write to a branch and writes nothing when it refuses. A main branch with no confirmation, also a branch that GitHub protects, is refused with `main_branch_write_unconfirmed`. No write is refused with `main_branch_protected`: GitHub refuses a push to a protected branch on its own, and the module returns the reason of GitHub in words. A write that names no branch, such as one on a detached `HEAD`, passes.
74. **GTC-FR-LRNB** For a branch that is not the default branch, an `unknown` protection passes the check and the module logs a warning. For the default branch, an `unknown` protection needs the confirmation of GTC-FR-YWRZ, as an unprotected one does.
75. **GTC-FR-EMLM** `commit_paths`, `push_current_branch`, and `push_branch` run the check of GTC-FR-JWOL on the branch they write before they write anything. `fetch_remote_branches`, `pull_current_branch`, `reconcile_pull`, and `update_from_default_branch` do not run it, because a pull brings in only what the remote holds. A rollback and a discard do not run it either. The commands of other modules that run the check are `save_artifact_contents`, `create_file`, `create_typed_file`, `copy_path_into_folder`, `rename_path`, `delete_path`, `restore_version` (per `HIS-history.md` HIS-FR-GWUE), and the commands named in `GRD-graduation.md` GRD-FR-WJLO. The commands of `DRS-task-storage.md` run no check (DRS-FR-TMZX), and neither does the new file of `../tools/CDT-create-document-tool.md` (CDT-FR-KVBD).
76. **GTC-FR-SKDF** A **stack** is a stack of GitHub stacked pull requests: open pull requests of one repository in order from the bottom to the top, where the base of each is the head of the one below it. The module reads and changes stacks only through GitHub's REST stacks endpoints. It reads no `gh` state and runs no `gh` program.
77. **GTC-FR-TBQW** `get_branch_stack(branch)` resolves the repository and the token on the terms of GTC-FR-GXUB and reads the open pull requests as `list_pull_requests` reads them. It then reads `GET /repos/{owner}/{repo}/stacks` with `pull_request` set to the open pull request whose head is `branch`, or with `per_page=1` when no open pull request has that head. An answer 404 of this read is the cause `stacks_not_enabled`. An answer 400 or 410 of this read is the cause `stack_unavailable`: the host does not know the stacks API or its API version.
78. **GTC-FR-JMVC** When the remote is not a GitHub remote, the project resolves no token, a read of GTC-FR-TBQW fails, or the list of open pull requests stops at the page limit of `list_pull_requests` (`stack_unavailable`), `get_branch_stack` answers `available` false and `in_stack` false, with the typed cause, and returns no error. The answer still carries `pull_request` when the complete list of open pull requests was read. The module logs the cause at `WARN`.
    - *Why:* Stacks are a GitHub feature that a repository or a token can lack, and no flow of the application stops for it.
79. **GTC-FR-WHEO** When `available` is true, a branch is in a stack by the first rule that applies: a GitHub stack holds its open pull request (`github`); the stack record holds the branch (`local_record`); its open pull request has as its base the head of another open pull request, or is the base of another one (`pull_request_chain`). Otherwise `in_stack` is false.
80. **GTC-FR-XCMQ** The `parent` of a branch in a GitHub stack is the head of the pull request below it, or the base branch of the stack for the bottom one. The `parent` of a recorded branch is the parent of its record. The `parent` of a branch in a chain is the base of its open pull request.
81. **GTC-FR-ZPUA** The `top` is the last branch reached by going up from the branch. The next branch up is the first that exists of: the head above it in its GitHub stack, the head of the lowest-numbered open pull request based on it, and the first recorded branch, by name, whose parent it is. `top_has_pull_request` is true when an open pull request has the `top` as its head, and false when `in_stack` is false or no open pull request has that head. A branch that `add_branch_to_stack` records is a top with no pull request.
    - *Why:* A top with no pull request cannot take a new layer (GTC-FR-LCYE), so a caller reads the fact before it starts a branch at the top (`../ui/WTS-worktree-selector.md` WTS-FR-XQOB).
82. **GTC-FR-RNXK** The **stack record** is the file `stacks.toml` of the repository store (`RMS-repository-machine-storage.md` RMS-FR-QPLE). Each entry holds a branch, its parent branch, and the number of a GitHub stack when one is known. An entry whose branch is not a local branch is ignored. A record that cannot be read is empty, and the module logs it at `WARN`.
83. **GTC-FR-LCYE** `add_branch_to_stack(branch, parent)` returns `"unknown branch"` when `branch` is not a local branch. It reads `get_branch_stack(parent)` and refuses with `stack_unavailable` when it is not available, `stack_parent_not_in_stack` when the parent is in no stack, `stack_parent_has_no_pull_request` when no open pull request has the parent as its head, and `stack_parent_not_top` when the parent is not the top. A refusal writes nothing.
84. **GTC-FR-OIMF** Otherwise `add_branch_to_stack` writes the entry `{ branch, parent, stack number of the parent's answer }` into the stack record, in place of an earlier entry of that branch, with one atomic whole-file write. It returns the stack of `branch`: `local_record`, with `parent`, and with `branch` as its top. A store that cannot be written returns `store_unavailable`.
    - *Why:* A GitHub stack holds only pull requests, so a branch with no pull request can be in a stack only in a record of this machine.
85. **GTC-FR-UYGD** `submit_pull_request_to_stack(title, body, base, head, draft)` creates the pull request exactly as `create_pull_request` does (GTC-FR-MMFM, GTC-FR-YQAE). When the creation fails, it returns that error and runs no stack step. When the creation succeeds, it runs the stack step of GTC-FR-HEXN, and the result of that step is in `stack` and never an error of the call.
    - *Why:* This is the order of `gh stack submit`: the pull request exists before a stack can hold it, and a stack step that fails leaves a pull request that the author can still use and stack later.
86. **GTC-FR-HEXN** When the record of `head` names `base` as its parent and a stack number, the stack step sends `POST .../stacks/{number}/add` with the new pull request and answers `added`. Else it reads the stack of `base`: a GitHub stack gets that request; a chain gets `POST .../stacks` with its pull requests up to `base` and the new one, answering `created`.
87. **GTC-FR-KQVA** The stack step answers `not_added` with `stack_record_missing` when no record of `head` names `base` as its parent, `stack_parent_has_no_pull_request` when no open pull request has `base` as its head, `stack_unavailable` when the stack read fails or when a stacks endpoint answers 400 or 410, `stack_busy` for an answer 409, `stack_rejected: <reason>` for an answer 422, and the token and reach errors of GTC-FR-YQAE otherwise.
88. **GTC-FR-AEBW** After an answer `added` or `created`, the module removes the entry of `head` from the stack record, because the GitHub stack now holds the branch. A removal that fails is logged at `WARN` and changes no answer. After `not_added`, the entry stays.
89. **GTC-FR-DPTN** The stack operations need the access to the repository's pull requests that the other pull request operations need: the `repo` scope of a classic token, or the **Pull requests** repository permission of a fine-grained token, read for `get_branch_stack` and write for the stack step. A token without it gives `available` false or `github_token_rejected`.
89. **GTC-FR-GJFM** The stack operations log each read and write with the owner, the repository, the branch names, the pull request numbers, the stack number, the source, and the typed cause. No record holds a title, a description, or a token (GTC-FR-DWVY).
90. **GTC-FR-FWYK** `branch_tip(name)` returns the commit id of the local branch `name`. When no local branch has that name, it returns the commit id of the remote-tracking branch of the primary remote with that name. When neither exists, it returns the typed error `branch_missing`.
91. **GTC-FR-SHLL** `list_files_at(commit, prefix)` returns the path and the blob id of every file in the tree of `commit` below the repository-relative folder `prefix`. It reads Git objects only. It checks out nothing, and it changes no worktree, no Git index, and no ref. An unknown commit returns the typed error `object_missing`.
92. **GTC-FR-GUSU** `read_blob(blob_id)` returns the bytes of one blob from the Git objects, with no checkout and no write. An unknown blob returns the typed error `object_missing`. A submodule entry and a symbolic link entry of a tree are not files for `list_files_at`.

### Requests to GitHub
93. **GTC-FR-YESM** Every request to the GitHub API, of each module, goes through one **request gate**. The gate keeps its state in memory for each API host and credential. It keeps no credential, only a value that cannot give the credential back. A `git` transfer does not go through the gate.
94. **GTC-FR-SQEX** An answer is a **limit answer** when it is a 429, or a 403 with `x-ratelimit-remaining: 0`, with a `Retry-After` header, or with a secondary rate limit in its body, or a GraphQL error of type `RATE_LIMITED`. A limit answer is never read as a refused token.
95. **GTC-FR-ZYFG** After a limit answer the gate **holds** the credential until the time that `Retry-After` names, else `x-ratelimit-reset` where `x-ratelimit-remaining` is 0. With neither, or with a time that is past, it holds 60 s. Each further such answer after a hold doubles that, up to 1 hour, until an answer succeeds. A `Retry-After` counts up to 24 hours.
96. **GTC-FR-MIGL** A successful answer with `x-ratelimit-remaining: 0` also holds the credential until `x-ratelimit-reset`.
97. **GTC-FR-TPOZ** A hold that `x-ratelimit-remaining: 0` causes stops only the requests that share that limit: the search requests, the GraphQL requests, or the other REST requests. Every other hold stops each request of the credential.
98. **GTC-FR-HZXW** A held request is not sent. It fails with `github_rate_limited`. The pull request operations return `github_rate_limited: <time>`, where the time is the RFC 3339 UTC end of the hold. The interface says that GitHub limits the requests, and when they can start again.
99. **GTC-FR-CHVG** A `GET` of the pull request operations with a JSON answer is **conditional**: it sends the `ETag` of the last answer to the same credential and address, and an answer 304 gives the stored body. The store is in memory and bounded.
100. **GTC-FR-GOZL** The start of each hold logs one record at `WARN` with the API host, the cause and the end of the hold. No record holds a credential, an address query or a body.

## Non-functional requirements
- Long-running operations (push, pull, network calls) must stream output rather than block the Tauri invoke; the UI Git panel relies on streaming for its push/pull output area.
- `fetch_remote_branches` is the only operation in this module that reaches a remote without the author having asked for a transfer of their own work, so it is invoked only in response to an explicit request and never on a timer, on window mount, or as a side effect of a listing. A request of the agent of a run is such a request (`RBU-run-branch-update.md` RBU-FR-GSKJ).
- The Git engine choice (gitoxide per the Notion tech-stack) is referenced but not specified here; this spec does not constrain implementation details beyond the contract surface.
