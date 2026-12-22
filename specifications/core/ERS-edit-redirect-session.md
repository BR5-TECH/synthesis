# Edit redirect session

**Spec code:** `ERS`
**HLD:** ST-6

## Intent
The backend of the protected-branch edit redirect. The author may edit a file of the code branch (a spec, an OpenSpec change, a source file) while the active branch is protected or is a main branch. The application then sends the edit to a work stream instead of the branch. This module keeps the author's choice for the open project in memory, resolves the stream the choice names, and writes a redirected save into the stream's working copy and onto the stream branch. The active branch and the active worktree never change. Drafts and notes live on the `synthesis` branch and are never redirected. Out of scope: the choice dialog and the tab (`../ui/EDR-edit-redirect.md`), the confirmation of a direct write (`../ui/MBW-main-branch-write.md`), and the storage of a stream (`WKS-work-streams.md`).

## Functional requirements
1. **ERS-FR-IABE** `get_edit_redirect()` returns the **edit redirect** of the open project: `{ kind: "stream", stream_id, stream_name, stream_branch }`, `{ kind: "direct" }`, or null when the author has not chosen. It reads memory alone and writes nothing.
2. **ERS-FR-UTOZ** The edit redirect is kept in memory for the open project. It is not saved to disk. It is lost when the application quits or the project closes, and it holds for every later edit of the session until the author chooses again, clears it, or the chosen stream is removed.
3. **ERS-FR-QPLG** `set_edit_redirect(choice)` takes `{ kind: "new_stream", name }`, `{ kind: "stream", streamId }` or `{ kind: "direct" }`. It replaces any earlier choice, emits `"edit redirect changed"`, and returns the new edit redirect.
4. **ERS-FR-IWPO** A `new_stream` choice creates a stream through `create_work_stream` (per `WKS-work-streams.md` WKS-FR-KDXF) with the branch checked out in the active worktree as `base_branch`. A detached active head returns the typed `base_branch_required` (per `WKS-work-streams.md` WKS-FR-PWNR). The stream's own refusals return unchanged and record no choice. The new stream is the recorded redirect.
5. **ERS-FR-QYPZ** A `stream` choice names a live stream of the project. An unknown id returns `unknown_stream`. A stream whose working copy is gone returns `stream_missing`. A stream that a run holds is accepted.
6. **ERS-FR-NRVB** `clear_edit_redirect()` removes the choice, emits `"edit redirect changed"`, and returns nothing. A project with no choice answers without error.
7. **ERS-FR-JKOZ** When a stream that the redirect names is removed, the redirect is cleared and `"edit redirect changed"` is emitted. The removal is not refused because of the redirect.
8. **ERS-FR-DOWW** `save_artifact_contents` and `load_artifact_contents_by_id` take an optional `streamId`. With it, the path resolves under the content root of the working copy of that stream, which is the working copy plus the root offset of the project (per `WKS-work-streams.md` WKS-FR-IPCE and `WTC-worktree-context.md` WTC-FR-ZXRF). Without it, they act as `PST-project-storage.md` defines.
9. **ERS-FR-ZQIO** A redirected save writes the file in the stream's working copy and never in the active worktree. It returns the checksum of the bytes written. It runs no main branch write guard (per `GTC-git.md` GTC-FR-JWOL), because it writes no main branch.
10. **ERS-FR-FNXP** A redirected save that changes the file commits that path alone, with the root offset in front of it, on the stream branch, through `commit_exact_paths` of `GTC-git.md`. The commit stages no other path. A commit that fails is logged and does not fail the save. The next redirected save of the file commits it again.
11. **ERS-FR-CUIP** A redirected load returns the content and the checksum of the file as the stream's working copy holds it, including an edit not yet committed. A path that the working copy does not hold returns the typed error of a missing file that `PST-project-storage.md` defines.
12. **ERS-FR-LDGX** A redirected save into a stream that a run holds neither stops, pauses, nor changes the run. The run's state, its recorded base commit and its queue stay as they were.
13. **ERS-FR-NEOA** A `streamId` with a path inside the `.synthesis/` folder of the project returns the typed `edit_redirect_not_applicable` and writes nothing. Drafts and notes are never redirected.
14. **ERS-FR-CAOS** A redirected save into a stream that is not live returns `unknown_stream`, and one into a stream with no working copy returns `stream_missing`. Each writes nothing.
15. **ERS-FR-RCTZ** The commits of redirected saves stand on the stream branch. They reach the pull request of that stream: the pull request that a run of the stream ends in (per `RPR-run-pull-request.md` RPR-FR-MILL) and the pull request that the author creates from the stream row (per `../ui/CPR-create-pull-request.md` CPR-FR-FDVO).
16. **ERS-FR-DKRJ** No operation of this module checks out a branch, activates a worktree, or writes the active worktree. The active branch and the active worktree are the same after every operation as before it.
17. **ERS-FR-HMVT** Each operation logs through `LGC-logging.md` under the `backend` domain: its start, its end and each failure, with the stream id and the typed error. No record holds file content.

## Contract surface

### Tauri commands
Names match `../ui/EDR-edit-redirect.md` byte-for-byte:

- `"get edit redirect"` → `get_edit_redirect()` → `EditRedirect?`. No side effect.
- `"set edit redirect (choice)"` → `set_edit_redirect(choice)` → `EditRedirect`. Side effects: the choice is kept in memory, one `"edit redirect changed"`; a `new_stream` choice also creates a stream, a branch, a working copy and one `"branches changed"` (per `WKS-work-streams.md` WKS-FR-SPVK).
- `"clear edit redirect"` → `clear_edit_redirect()` → `()`. Side effect: the choice is dropped, one `"edit redirect changed"`.
- `load_artifact_contents_by_id` and `save_artifact_contents` take the optional `streamId` of ERS-FR-DOWW. `PST-project-storage.md` owns their other terms.

### Events
- `"edit redirect changed"` — payload `{ project_key }`. A reader asks `get_edit_redirect` again.

### Payload shapes
```
EditRedirect =                      // camelCase on the wire
  | { kind: "stream", streamId, streamName, streamBranch }
  | { kind: "direct" }

EditRedirectChoice =
  | { kind: "new_stream", name }
  | { kind: "stream", streamId }
  | { kind: "direct" }
```

Typed errors: `unknown_stream`, `stream_missing`, `edit_redirect_not_applicable`, `base_branch_required`, and the typed errors of `create_work_stream`.

## Non-functional requirements
- The edit redirect is held per open project and is never shared with another window.
- A redirected save costs one file write and one commit of one path. It holds no repository guard of `WKS-work-streams.md`.
