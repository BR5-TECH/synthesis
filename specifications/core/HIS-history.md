# History

**Spec code:** `HIS`
**HLD:** ST-4

## Intent
The backend of the History viewer (`../ui/HVW-history-viewer.md`): the versions of one artifact, the content of one version beside another, and the restore of a version as one new commit. Git is the only source. The module keeps no history of its own on disk.

## Functional requirements
1. **HIS-FR-01** The three commands of the Contract surface read local Git objects and reach no network, except the main branch write check of `restore_version` (HIS-FR-GWUE). They run off the main thread.
2. **HIS-FR-02** `entity_id` is the project-relative path of an artifact (per `ASC-artifact-scanning.md` ASC-FR-13). A path outside the content root is refused with `path escapes project root` (per `PST-project-storage.md` PST-FR-26). No other kind of entity has a history here.
8. **HIS-FR-08** Each command works on the active worktree of the open project (per `WTC-worktree-context.md` WTC-FR-03), in the repository that owns the path (per `GSM-git-submodules.md` GSM-FR-SIWR). Outside a repository, each returns `not a git repository`.
3. **HIS-FR-NQTE** A **version** is a commit reachable from `HEAD` in which the file differs from the file in each parent of the commit. A root commit that holds the file is a version. A merge that takes the file of one parent is none. A symbolic link is no file.
3. **HIS-FR-KFYR** `list_versions_for_entity` returns the versions newest first by commit time. Each names the path that the file had in it, one status (`added`, `modified`, `renamed`, or `deleted`), and whether `HEAD` holds its content now.
3. **HIS-FR-VLSO** The walk follows a rename: where a version adds the path and Git pairs it with a file that the same commit removed, the older versions are those of the earlier path.
3. **HIS-FR-BXJM** The list holds 200 versions at most and the walk reads 20,000 commits at most. A list that the first limit cut is `truncated`. Where the second limit ended the walk, the list is `unread`, because older versions can exist.
3. **HIS-FR-OAZH** A file that no reachable commit holds, and a branch with no commit, give an empty list and no error. A file of the `synthesis` branch (per `SBS-synthesis-branch-storage.md`) is such a file: the commits of that branch are not in the history of an author branch.
9. **HIS-FR-09** The module can keep a list in memory for one repository, `HEAD` commit, and path. A moved `HEAD` always gives a new walk. Nothing is stored on disk.
4. **HIS-FR-03** `load_version_detail` returns `kind` `flow` where the resolved type of the artifact is `flow`, and `text` otherwise. Both hold the two revisions of the comparison. A `flow` also holds the body of the version and its references (HIS-FR-05).
4. **HIS-FR-04** `compare_to` is `previous`, `current`, or the hash of another version, and is `previous` when it is absent. `previous` is the next older version of the list that is an ancestor of the version, or no file where none is. `current` is the file in the working tree. The older side is `old`, and `current` is always `new`.
4. **HIS-FR-EPWC** The two revisions have the shape and the rules of `get_file_revisions` (per `GTC-git.md` GTC-FR-16): whole text, an absent side as `null`, and a binary file as a marker with no text. A hash that is no version of the list is refused with `unknown_version`.
5. **HIS-FR-05** Each artifact reference of a Flow, on the plan and on its items, is returned one time with whether the commit of the version holds that file. A body that is no JSON object has no references.
6. **HIS-FR-06** `restore_version(entity_id, version_hash)` writes the bytes of the version to the present path of the artifact and makes one commit on the branch of the active worktree. The commit holds that path alone. Staged and changed files of the author stay as they are. No history is rewritten.
6. **HIS-FR-CZIK** The commit is made as `commit_exact_paths` makes it (per `GTC-git.md` GTC-FR-19), with no pairing of renames. Its message is `Restore <file name> to version <short hash>`. The result is the commit id and its short form. `"changes updated"` follows.
6. **HIS-FR-GWUE** `restore_version` runs the main branch write check of `GTC-git.md` GTC-FR-JWOL before it writes.
6. **HIS-FR-MRTD** A restore is refused, with nothing written, for: `unknown_version`; `version_has_no_file`; `uncommitted_changes`, where the file differs from `HEAD` in the index or in the working tree; `nothing_to_restore`, where `HEAD` holds the same content; `detached_head`; `in_submodule`; and an invalid Flow (per `PST-project-storage.md` PST-FR-28).
6. **HIS-FR-YHPA** Where the commit fails after the write, the file gets the content back that it had, and the reason is returned.
7. **HIS-FR-07** A restore takes a whole version. No command restores a part of one.
10. **HIS-FR-SDUX** Each operation makes one log record with its counts, its time, and its refusal code. No record holds the text of a file or of a commit message.

## Contract surface
Tauri commands. The names match `../ui/HVW-history-viewer.md` byte-for-byte:

- `"list versions for entity (commit message, hash, timestamp, author)"` → `list_versions_for_entity(entity_id)` → `{ versions: EntityVersion[], truncated, unread, branch? }`. `EntityVersion` is `{ hash, shortHash, commitMessage, author, timestamp, path, status, isCurrent }`. `commitMessage` is the first line. `timestamp` is the commit time in Unix seconds.
- `"load version detail (Markdown artifact: multi-file diff payload; Flow: full revision render including resolved artifact references at the same revision)"` → `load_version_detail(entity_id, version_hash, compare_to?)` → `{ kind, version, other?, otherIsNewer, revisions, body?, references? }`. `other` is the version on the other side, absent for `current` and where there is none. `references` is `{ id, present }[]`.
- `"restore version (writes the historical state as a new forward commit on the current branch)"` → `restore_version(entity_id, version_hash)` → `{ commitId, shortId }`.

## Non-functional requirements
- The size of a payload is the size of the two revisions. Neither side assumes a small file.
