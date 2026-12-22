# Intent

User experience should be simplified and improved.

## Change 1.

Everything’s specific to .synthesis should be handled in a separate empty git branch called `synthesis` instead of committing drafts/changes/whatever to the branch where the user is working.

**What moves.** Drafts, draft history, notes and the committed project config move to `synthesis`. Machine-local data (cache, `local.toml`, logs) stays local and ignored. OpenSpec changes and live specs stay on the code branch.

**Storage.** `synthesis` is an orphan branch, used like `gh-pages`. The application reads and writes it through one hidden, app-owned linked worktree. The author never sees or enters it: it is absent from the worktree selector and from every list of branches that can be checked out, and `.synthesis/` is ignored on the author’s branch. There is one draft hierarchy for the whole project, the same from every worktree and stream. This replaces the per-worktree draft rules (`DRS-FR-04`, `DRS-FR-05`, `PST-FR-DQZT`).

**Commit and push.** Draft and note changes are committed to `synthesis` and pushed automatically. Commit and push are debounced, background and best-effort: a failure never blocks or fails the author’s action, shows a quiet status, and is retried. When Git cannot merge a diverged remote `synthesis`, the conflict stays for ordinary Git handling; the application never force-pushes and never picks a version. No remote, no commits, a bare repository and a project outside Git stay a silent no-op, as `PST-FR-KGRW` says.

**Branch names.** The ref `synthesis` cannot coexist with refs under `synthesis/`. Stream and run branches move to a namespace that does not collide with it, and existing streams are renamed during migration.

**Migration.** It is mandatory. It starts on project open when `synthesis` exists neither locally nor on the remote. When the remote already holds `synthesis`, the application adopts it. Migration moves the existing `.synthesis` content to `synthesis` with no data loss, removes it from the author’s branch in one commit, and renames existing streams. It is atomic and can resume after an interruption. When it cannot run (for example uncommitted changes, detached HEAD, a merge in progress, or no commits), the application says why and what the author must do, and no draft is lost or made unreadable.

## Change 2.

User should be working from the main branch, without jumping around worktrees.

User should be able to plan changes, they get committed/pusted to `synthesis` branch, and if user wants to implement this change - he should be able to implement it in a stream, ending up with a PR towards the branch user is working on, which will typically be the default branch of the repo, i.e. `main`.

**Start of implementation.** When the author starts the implementation of a change, the run gets a snapshot copy of the prompt. Later draft edits do not change the run. The branch checked out at that moment is recorded on the run as the stream’s base and as the PR target. A later checkout does not change it. Runs stay alive and visible whatever branch or worktree is active, as terminals do across project branches and worktrees. No run blocks the author from switching branches or worktrees.

**End of implementation.** A completed run ends in a pull request from the stream branch to the recorded target. The PR replaces the local merge of a stream into its base: the **Merge stream** action and merge runs are removed, and **Update stream** stays. In OpenSpec mode the change is archived on the stream before the PR, so the PR carries it. The PR is created once, even after a retry. The row and the run show the PR state (open, merged, closed). A stream is removed after its PR merges. A PR that is closed without a merge keeps the stream.

**Assignment.** The author assigns a change to one of three targets: the stream that is running now (the run joins its queue), a queue that starts the run after the current work is done, or the factory work queue.

**Factory ad-hoc work.** The factory work queue gets a new item kind for ad-hoc work with no plan item. The author’s assignment is its approval. The approval and autonomy rules of planned items do not change. An agent cannot create or approve an ad-hoc item. Pause and concurrency limits apply to it, and it shows in the work queue and the factory floor.

**Edits of code-branch files on a protected branch.** Drafts and notes live on `synthesis` and are not affected. The author may edit any other file (specs, OpenSpec changes, source) while the active branch is protected or is a main branch. On the first such edit, the application asks the author to choose: a **new stream** created for the edit, an **in-flight stream**, or a direct write to the branch (the existing confirmation of `MBW-main-branch-write.md`). The choice holds for the later edits of that edit session, until the author picks again or the chosen stream is removed. A redirected edit is written in the working copy of the chosen stream. The author stays on the active branch and worktree, and the editor opens the file from the stream’s working copy. The editor tab says in words which stream holds the edit. A new stream takes the active branch as its base and PR target, as for implementation. The redirected edits are committed on the stream branch and reach that stream’s PR. Edits in a stream that a run holds do not stop or change the run.

# User journey

## Journey for Change 1: drafts live on `synthesis`

- The author opens a project that has no `synthesis` branch. The application migrates it and shows progress.
- When migration cannot run (uncommitted changes, detached HEAD, a merge in progress, no commits), the application says why and what the author must do. All drafts stay readable.
- When the remote already holds `synthesis`, the application adopts it and no migration of content is needed.
- The author stays on `main` in the primary worktree, writes drafts and notes, and they are committed and pushed to `synthesis` without any worktree switch. The author’s working tree and index do not change.
- The author sees the same drafts from every worktree and stream. The `synthesis` worktree is never shown in the worktree selector or in the branch lists.
- When a push fails or is pending, the author sees a quiet status in words. Work continues, and the push is retried.

## Journey for Change 2: implement in a stream, end in a PR

- The author finishes a draft on `main` and starts its implementation. The author picks a target: the running stream, the queue after current work, or the factory work queue.
- The run takes a snapshot of the prompt. The author may edit the draft again without changing the run.
- The author switches branches or worktrees. The run keeps going, stays visible in Runs, and its PR target does not change.
- The run completes and the application creates one PR from the stream branch to the recorded branch. The row and the run show the PR state: open, merged or closed.
- When the PR merges, the stream is removed. When the PR is closed without a merge, the stream stays.
- For ad-hoc work in the factory work queue, the author’s assignment is the approval. The item shows in the work queue and the factory floor.
- The author is on a protected `main` and edits a spec or source file. The application asks where the edit goes: a new stream, an in-flight stream, or a direct write. After the choice, the author keeps working on `main`, the editor shows the file from the stream and names the stream, and the edit ends in that stream’s PR.

# Requirements

- Every item in Change 1 and Change 2 is a requirement.
- No draft, note or history is lost at migration, at a failed push, or at a conflict. The author’s working tree and index are untouched by `synthesis` commits and pushes.
- Reads of drafts are not slowed by the state of the author’s branch.
- The top chrome and Runs surfaces show: the migration state, an unpushed or failed push status for `synthesis`, the run’s target branch, and the PR state. Each state is stated in words and can be reached by keyboard.
- The change updates the specifications it overrides, including the draft, project storage, draft history, work stream, stream selector, graduation and factory queue specifications.

# Expected deliverables

- A project with no `synthesis` branch migrates on open. Afterwards no `.synthesis` path that moved is tracked on the author’s branch, and every earlier draft, note and history entry is on `synthesis`.
- A draft edit made on `main` appears on `synthesis` and on the remote, with no change to the author’s checkout.
- A change started on `main` ends in a PR to `main`, even when the author switched branch during the run.
- No local stream merge path remains. An ad-hoc factory item runs without a plan item.
- An edit of a code-branch file made on a protected branch is written in a stream chosen by the author, never in the protected branch, and the author’s active branch and worktree do not change.
- The changed specifications agree with this prompt.