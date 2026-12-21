# Synthesis migration

**Spec code:** `SBM`

## Intent
Moves a project's existing `.synthesis/` content from the author's branch to the `synthesis` branch (`SBS-synthesis-branch-storage.md`), or adopts a `synthesis` branch that the remote already holds. The migration is mandatory, starts on project open, and renames existing stream branches to the `synthesis-work/` prefix. It is atomic in effect: each step is journaled, resumable, and verified, and no draft, note, or history entry is lost or made unreadable. When it cannot run, the application says why and what the author must do. Out of scope: the debounced commit and push after the move (`SBY-synthesis-branch-sync.md`).

## Contract surface
- `"start synthesis migration"` → `start_synthesis_migration(project_id)` → `SynthesisStatus` (shape defined by `SBY-synthesis-branch-sync.md`). It starts the migration or resumes it, and it runs the preflight again after a blocker.

The migration state is read through `get_synthesis_status` and `synthesis-status-changed` of `SBY-synthesis-branch-sync.md`.

### Internal (Rust API, not registered as Tauri commands)
- the **journal** — the file `short_data_dir()/sy/<h>.migration.toml`, where `<h>` is the hash of SBS-FR-TFAB. It records the last completed step.

## Functional requirements
1. **SBM-FR-DKVA** The migration starts on project open when the content root is in a repository and `synthesis` exists neither as a local branch nor on the primary remote. The check of the remote follows a best-effort fetch of the remote branch list.
2. **SBM-FR-RPHN** When the remote holds `synthesis` and no local branch exists, the application adopts it. It renames local refs (SBM-FR-PMZL) and deletes the remote-tracking refs under `synthesis/` before it fetches the remote branch, because a ref under `synthesis/` blocks the ref `synthesis`. It then creates the local branch at the remote tip and adds the hidden worktree. It moves no content. When a local branch under `synthesis/` exists and a run is active, adoption stops with the blocker `run_active`. The migration state is `adopted`.
3. **SBM-FR-GUBI** When a local `synthesis` branch exists and the journal records no unfinished migration, the application mounts the store (`SBS-synthesis-branch-storage.md` SBS-FR-ZEQL) and starts no migration. When the journal records an unfinished migration, the application resumes it (SBM-FR-XHIC) and does not mount the store. The migration state is `none`.
4. **SBM-FR-WEXC** Before the first step, a preflight reports the first blocker that holds, in this order. `no_commits`: no commit exists. `detached_head`: `HEAD` is detached. `merge_in_progress`: a merge, rebase, cherry-pick, or bisect stands. `uncommitted_changes`: a tracked change or a not-ignored untracked path stands under the moved set. A resume that the journal places after `remove_from_author_branch` skips this check, because the moved files are then untracked copies. `run_active`: a run is not terminal, or a stream merge, update, or pull runs.
5. **SBM-FR-NYTA** Each blocker has a message and a one-sentence action. Actions: `no_commits`, "Make the first commit, then try again." `detached_head`, "Check out a branch, then try again." `merge_in_progress`, "Finish or stop it, then try again." `uncommitted_changes`, "Commit or stash the changes under .synthesis, then try again." `run_active`, "Wait until runs and updates end, then try again."
6. **SBM-FR-JOSV** While the migration is blocked, running, or failed, the content root is the synthesis root (`SBS-synthesis-branch-storage.md` SBS-FR-HQEU). Every draft, note, and history entry stays at its path, stays readable, and is changed by no step before its copy is verified.
7. **SBM-FR-QTLE** The steps run in this order: `rename_refs`, `create_branch`, `add_worktree`, `copy`, `commit_store`, `remove_from_author_branch`, `local_ignore`, `cleanup`, `done`. The migration state is `running` and the status `step` names the current step until `done`.
8. **SBM-FR-XHIC** The journal records each step after the step completes. A journal write that fails stops the migration with the blocker `failed`. Each step is idempotent. The next project open, or `start_synthesis_migration`, resumes at the first step not recorded. Until `done`, the content root stays the synthesis root.
9. **SBM-FR-PMZL** The `rename_refs` step renames every local branch under `synthesis/` to the same name under `synthesis-work/`. It updates every stream record and run record that names such a branch, and each stream worktree is checked out on the renamed branch. It first renames the branch, then updates the records.
10. **SBM-FR-ABFK** The `create_branch` step creates the orphan branch of SBS-FR-KPQW. The `add_worktree` step adds the hidden worktree of SBS-FR-TFAB on it. A step whose result already exists does nothing.
11. **SBM-FR-LOUD** The `copy` step copies every file of the moved set from the content root to the store root, private and ignored files included. It compares the SHA-256 of each copied file with its source and fails the step on a difference.
12. **SBM-FR-TGYW** The `commit_store` step commits the copied files to `synthesis` in the hidden worktree, except the private draft files of `SBY-synthesis-branch-sync.md` SBY-FR-SDKU.
13. **SBM-FR-CSNE** The `remove_from_author_branch` step makes one commit on the active branch. The commit holds the deletion of the tracked paths of the moved set and nothing else. The index entries of those paths are dropped. Other staged changes and unstaged changes stay as they are.
14. **SBM-FR-IZHB** The `local_ignore` step writes the local file `.synthesis/.gitignore` as SBS-FR-WZPD says, and the marker file `.synthesis/store.toml` as SBS-FR-HDRM says.
15. **SBM-FR-HYWV** The `cleanup` step deletes a moved-set file from the content root only when its bytes equal the store copy. A file that differs is copied to the store first and is not deleted in that run.
16. **SBM-FR-FMOA** After `done`, no moved path is tracked on the author's branch, and every earlier draft, note, and history entry stands on `synthesis` with the bytes it had. The migration state is `done`.
17. **SBM-FR-UJEC** A step that fails leaves the journal at the last completed step, reports a `WARN` record, and does not delete any file. The failure never makes a draft unreadable.
18. **SBM-FR-KBRD** `start_synthesis_migration` returns the status at once. It does nothing when the state is `running`, `done`, `adopted`, or `none` with no start condition. A blocker that no longer holds is cleared by the new preflight.
19. **SBM-FR-OTGP** One migration runs for one repository on the machine. A second window of the same repository reads the same status and starts no second migration.
20. **SBM-FR-YSAD** For a co-located project the migration moves the moved set under the root offset of that project alone (`SBS-synthesis-branch-storage.md` SBS-FR-PCHW), and the removal commit names paths of that project alone.
21. **SBM-FR-VZWS** The migration renames, deletes, and pushes no remote ref. Remote branches under `synthesis/` stay as they are (per SBY-FR-JKDM).
22. **SBM-FR-ECLN** Each step writes an `INFO` record through `LGC-logging.md` under the `backend` domain at its start and its end. A record holds the step name and counts. It holds no path and no content.

## Non-functional requirements
- A project with many drafts migrates without freezing the interface, because every step runs on a background thread.
