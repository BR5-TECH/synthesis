# Synthesis branch sync

**Spec code:** `SBY`

## Intent
Keeps the `synthesis` branch (`SBS-synthesis-branch-storage.md`) current. Changes to drafts, history, notes, and committed project configuration are committed to `synthesis` in the hidden worktree and pushed to the remote. The work runs in the background, is debounced, and is best effort. A failure never blocks or fails an action of the author. It shows a quiet status and is retried. When Git cannot merge a diverged remote branch, the conflict stays for ordinary Git handling. The application never forces a push and never picks a version. Out of scope: the status control in the top chrome (`../ui/SSC-synthesis-status-chrome.md`) and the first move of content to the branch (`SBM-synthesis-migration.md`).

## Contract surface
All operations below are Tauri commands invoked by the UI. The quoted name is the canonical operation name as it appears in `../ui/SSC-synthesis-status-chrome.md`'s "Delegated to backend (abstract)" line.

### Record shapes
```
SynthesisStatus {
  migration: {
    state,         // "none" | "running" | "blocked" | "done" | "adopted"
    step?,         // the journal step now running (SBM-FR-QTLE)
    blocker?: { code, message, action },  // present while state is "blocked"
    oldCopies?: {  // present while the base tracks old copies (SBM-FR-PVQN)
      base,        // short name of the base, for example "origin/main"
      count,       // number of old copies
      branch?      // the removal branch, when it exists
    }
  },
  sync: {
    state,         // "unavailable" | "local_only" | "synced" | "pending"
                   //   | "pushing" | "failed" | "conflict"
    pendingCommits,   // commits of synthesis that the remote does not hold
    reason?,       // typed reason code (SBY-FR-OQNH)
    lastAttemptAt? // RFC 3339 UTC of the last push attempt
  }
}
```

### Tauri commands
- `"get synthesis status"` → `get_synthesis_status(project_id)` → `SynthesisStatus`.
- `"retry synthesis sync"` → `retry_synthesis_sync(project_id)` → `SynthesisStatus`. Starts one sync attempt at once and resets the backoff.
- `"start synthesis migration"` → `start_synthesis_migration(project_id)` — defined by `SBM-synthesis-migration.md`.
- `"remove old synthesis copies"` → `remove_old_synthesis_copies(project_id)` — defined by `SBM-synthesis-migration.md`.

### Events
- `synthesis-status-changed` — emitted when the `SynthesisStatus` of a project changes. Payload: the `SynthesisStatus` with `projectId` at the top level: `{ projectId, migration, sync }`.

## Functional requirements
1. **SBY-FR-ZNHC** A change under the moved set of the store root (`SBS-synthesis-branch-storage.md` SBS-FR-NDTZ) is committed to `synthesis` in the hidden worktree, whoever wrote it. The commit changes no index, no working tree, no `HEAD`, and no branch of the author's worktrees.
2. **SBY-FR-QWBE** The commit runs 1.5 seconds after the last change under the store root. A further change inside that time moves the commit later. One commit holds every change of the window: additions, modifications, and deletions.
3. **SBY-FR-TKMA** The push runs 5 seconds after the last commit to `synthesis`. A new commit inside that time moves the push later.
4. **SBY-FR-CVJD** Commit, fetch, merge, and push run on a background thread of the application. No command waits for them, and none fails because of them. A failure never refuses or delays an author action, an agent turn, or a run.
5. **SBY-FR-LRXU** A failed push is retried with a backoff. The first retry runs after 30 seconds, each next wait doubles, and the wait never exceeds 10 minutes. A success resets the wait. `retry_synthesis_sync` starts an attempt at once and resets the wait.
6. **SBY-FR-GMPS** The push goes to the primary remote with the credential chain of `GTC-git.md` (GTC-FR-09). It never forces. It sends no ref other than `synthesis`.
7. **SBY-FR-EAIK** When the remote rejects a push because it holds commits that `synthesis` does not hold, the application fetches `<remote>/synthesis` and merges it into the hidden worktree with libgit2. Before the merge, the application commits every change in the hidden worktree. A fast-forward uses a safe checkout and never overwrites a changed file: when a file is dirty and the remote changes it, the step fails and the next tick tries again. A clean merge is committed, and the push runs again.
8. **SBY-FR-OBYW** When the merge of SBY-FR-EAIK has a conflict, the merge state stays in the hidden worktree and the sync state is `conflict`. The application picks no version, overwrites no file, and deletes no side. Commit and push stay off while the merge state stands.
9. **SBY-FR-NDLS** Sync resumes at once when the merge state ends. A conflicted draft file is read and reported as `DRS-draft-storage.md` DRS-FR-GWNI says.
10. **SBY-FR-HUFX** A project outside Git, a bare repository, and a repository with no commit mount no store. The sync state is `unavailable`, and no commit, no push, and no error happen.
11. **SBY-FR-YPCA** A repository with no remote still commits to `synthesis`. The sync state is `local_only`, no push is tried, and no error is shown.
12. **SBY-FR-IVZR** A repository with no configured authoring identity commits nothing. The sync state is `unavailable` with the reason `no_identity`. Every file stays on disk for a later commit.
13. **SBY-FR-AWTG** A sync step that cannot start because another process holds the index of the hidden worktree is skipped without an error. The next change or the next backoff attempt carries the files.
14. **SBY-FR-OQNH** The `reason` is one of these codes. For `unavailable`: `not_git`, `bare_repository`, `no_commits`, `no_identity`, `migration_pending`, `migration_blocked`. For `local_only`: `no_remote`. For `failed`: `auth`, `network`, `remote_rejected`, `remote_ref_conflict`, `other`.
15. **SBY-FR-JKDM** When the remote holds a ref under `synthesis/`, the push of `synthesis` fails with the reason `remote_ref_conflict`. The application renames, deletes, and pushes no such remote ref.
16. **SBY-FR-FBSE** The sync state `pending` holds while commits wait for a push and no attempt runs. `pushing` holds while an attempt runs. `synced` holds when the remote tip of `synthesis` equals the local tip. `failed` holds after a failed attempt until a success. `pendingCommits` counts the local commits that the remote does not hold.
17. **SBY-FR-PXOZ** The commit message is `synthesis: update <n> files`, where `<n>` is the count of paths in the commit. It holds no path, no draft name, and no content.
18. **SBY-FR-SDKU** The private draft files `proposals/`, `publication.toml`, and `conversation.jsonl`, and the transient files of `DHS-draft-history.md` DHS-FR-03, stay untracked in the hidden worktree. No commit of this module names them.
19. **SBY-FR-VCTH** A draft's `history/` folder, other than its transient files, is committed with the draft.
20. **SBY-FR-MLQN** When the project closes and when the application quits, a pending commit is made at once without waiting for the debounce. The push runs once and does not delay the close. A push that does not finish is tried again at the next open.
21. **SBY-FR-BGEY** When a project opens and the local `synthesis` holds commits that the remote does not hold, the application starts a push attempt. After the open it fetches `<remote>/synthesis` once, and a fast-forward of the hidden worktree is applied when it holds no local change.
22. **SBY-FR-KWZT** One worker serves one repository on the machine. Several windows of the same repository share it and commit one change set once.
23. **SBY-FR-RCNA** `get_synthesis_status` returns the current status and starts no work. `synthesis-status-changed` is emitted after each change of the status value and at no other time.
24. **SBY-FR-EQRB** A merge or a fast-forward that changes a file of the moved set is reported like any other change of it: `"drafts changed"` (per `DRS-draft-storage.md` DRS-FR-22), `"draft prompt changed"` for a changed prompt (DRS-FR-42), the internal channels of DRS-FR-28 and `NTC-notes-storage.md` NTC-FR-24, and the attribution notice of `ASC-artifact-scanning.md` for a changed `library.toml`.
25. **SBY-FR-UMJO** Every sync step writes one record through `LGC-logging.md` under the `backend` domain: `INFO` for a commit and for a push, `WARN` for each failure. A record carries a count and a reason code. It carries no path, no draft identity, no remote URL, and no file content.

## Non-functional requirements
- A burst of edits costs one commit and one push, so typing in a draft does not fill the history with commits.
- The sync thread never holds the lock of a command, so the interface stays responsive during a slow network.
