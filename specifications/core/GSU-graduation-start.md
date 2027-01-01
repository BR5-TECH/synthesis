# Graduation start

**Spec code:** `GSU`
**HLD:** GR-1, GR-5

## Intent
What has to be true before a graduation run exists. `start_graduation` settles which work stream the run belongs to, takes an immutable snapshot copy of the prompt it answers, records the branch the run's pull request targets, checks that the machine can actually execute an agent — and, where the project enables Docker-in-Docker and the effective isolation is not Microsandbox, that the Docker socket it names exists — and enqueues the run — all as one operation that either produces a run or produces nothing at all. `start_direct_graduation` does the same for a run that works directly in the worktree that is active when the author confirms: it pins that worktree and its branch, and it refuses a worktree that is detached or holds uncommitted work. Both refuse rather than repair: a missing vendor image is the author's to configure, a missing Docker socket is the author's to restore, and uncommitted work is the author's to commit. What a stream run does with work standing uncommitted in its stream, and under what message, is the author's choice, taken here and applied when the run's turn comes. The same checks stand between a restarted run and existence. A later edit of the task changes no run. The starts of an OpenSpec change run, which has no task, take the image preflight of this module on the terms of `OCR-openspec-change-runs.md`. Out of scope: everything the run then does, which is `GRD-graduation.md`'s; the pull request the run ends in, which is `RPR-run-pull-request.md`'s; the stream itself, which is `WKS-work-streams.md`'s; and the factory work queue, which is `FOR-factory-orchestrator.md`'s.

## Functional requirements
1. **GSU-FR-ELZO** `start_graduation(task_id, stream_id, standing_work, standing_work_message, openspec_change?)` captures the prompt, runs every check below, and enqueues the run as **one all-or-nothing operation**. A refusal leaves no run record, no queue entry, no task lock and no dispatched turn.
2. **GSU-FR-IJEE** A task that is not a single prompt file returns `task_not_single_file` and enqueues nothing. A task a non-terminal run already holds returns `task_locked_by_graduation`.
3. **GSU-FR-TTAY** A GitHub-shadow task (per `DRS-task-storage.md` DRS-FR-XDWS) is admitted on the terms of every other task. Its `github_shadow` status refuses no start, and a refused start leaves it `github_shadow` with nothing changed on GitHub.
3. **GSU-FR-JBKZ** A `stream_id` naming no live stream of the project returns `unknown_stream`. The run is assigned to that stream for its whole life (per `GRD-graduation.md` GRD-FR-PZAK).
3. **GSU-FR-DJPH** `start_graduation` records `target_branch` on the run on the terms of `RPR-run-pull-request.md` RPR-FR-DKQQ and RPR-FR-UDHT. A start that RPR-FR-TRNZ refuses with `target_branch_required` creates no run.
3. **GSU-FR-IFFQ** `start_graduation` serves two assignment targets of `../ui/GSD-graduation-start-dialog.md`: a **running stream**, where the run joins the queue of a live stream, and a **new stream**, where the dialog first creates a stream from the active branch. The run starts in queue order when a project slot is free (per `GRD-graduation.md` GRD-FR-KKKN). The start itself creates no stream.
3. **GSU-FR-ZIXR** The factory work queue is no assignment target of this module. A task that the author sends there goes through `add_factory_adhoc_item` of `FOR-factory-orchestrator.md` FOR-FR-DQKL, which calls neither `start_graduation` nor `start_direct_graduation` and creates no run.
3. **GSU-FR-MIVF** A `start_graduation` that names an `openspec_change` makes a **propose run**: a stream run that writes the OpenSpec change of that name on the stream (per `GRD-graduation.md` GRD-FR-LKGC). A start that names none makes a task run on the terms of every other requirement here.
3. **GSU-FR-MTDA** A propose start is refused with `openspec_mode_inactive` while OpenSpec mode is not active, and with `cli_unavailable`, which carries the CLI state, while the OpenSpec CLI is not `available` (per `OSM-openspec-mode.md` OSM-FR-UILN, OSM-FR-SKUP, and `OFP-openspec-failure-policy.md` OFP-FR-GPCO). These checks come after the stream check of GSU-FR-JBKZ and before the image preflight.
3. **GSU-FR-CZEP** A propose start whose `openspec_change` is not a valid change name (per `OSM-openspec-mode.md` OSM-FR-IHUO) is refused with `invalid_change_name`.
3. **GSU-FR-UIDE** A propose start is refused with `openspec_change_exists` where `openspec/changes/<name>/` is a folder in the stream's working copy, or where a non-terminal OpenSpec run of any phase on the same stream names the same change (per `OCR-openspec-change-runs.md` OCR-FR-VHQW).
3. **GSU-FR-ZYXC** `start_direct_graduation` makes no propose run, and it takes no change name.
3. **GSU-FR-QSNE** A restart of a propose run is a propose run of the same change name. The checks of GSU-FR-MTDA and GSU-FR-CZEP apply to it afresh, and the check of GSU-FR-UIDE does not, the folder being the restarted run's own work.
4. **GSU-FR-GLVQ** The **image preflight** runs before a run exists and probes no daemon. It asks the implementation agent of each stage (per `IMA-implementation-agents.md` IMA-FR-WQCP), first for its configuration and then for its machine. The project commits an image for each CLI vendor that the run's `work` and `review` turns resolve to (per `AIC-agentic-integrations.md` AIC-FR-ZTTQ), the Docker backend must be verified, and, where Docker-in-Docker is enabled (per `PSS-project-settings-storage.md` PSS-FR-DIND) and the effective isolation is not Microsandbox, the Docker socket must exist (GSU-FR-RQDS). A dev container gets the checks of `DVC-devcontainer-environment.md` DVC-FR-HINW instead.
5. **GSU-FR-SQRC** The image preflight returns one of these typed refusals: `vendor_image_unconfigured`, `vendor_image_invalid`, `vendor_execution_unsupported`, `docker_backend_unverified`, `docker_socket_unavailable`, and, for a dev container, the five of `DVC-devcontainer-environment.md` DVC-FR-ETQN, and, for a protocol agent backend, those of GSU-FR-LWDT, GSU-FR-DWFQ, and GSU-FR-BOZQ. Each names what the author must configure or restore.
5. **GSU-FR-LWDT** A `work` or `review` stage whose stored override names a protocol agent backend (per `AIC-agentic-integrations.md` AIC-FR-HOCA) needs no vendor image. The preflight refuses it with `backend_not_verified` where the backend is not `verified` or no longer exists, and with `stage_not_served` where the backend does not serve that stage (per `PAB-protocol-agent-backends.md` PAB-FR-FUAV).
   - *Why:* The author chose a remote agent for the stage, so a silent fall-back to the project's CLI would run work on an agent the author did not choose.
5. **GSU-FR-DWFQ** A stage whose backend uses the `git_branch` code exchange is refused with `exchange_no_remote` where the project has no GitHub `origin` remote, and with `exchange_no_token` where no GitHub token resolves for its host (per `GBX-git-branch-exchange.md` GBX-FR-QOAP, GBX-FR-LXZE). The preflight reads the presence of the token and never its value.
5. **GSU-FR-BOZQ** A stage whose backend is an `acp_stdio` backend with an empty `image` is refused with `image_empty`. Each refusal of GSU-FR-LWDT, GSU-FR-DWFQ, and this requirement names the stage and the backend.
6. **GSU-FR-MLEJ** The start records the author's `standing_work` choice on the run, one of `keep`, `commit` or `commit_and_push`, with the `standing_work_message` that commit takes (per `GRD-graduation.md` GRD-FR-RJFC). The run applies both when it is dispatched. The start reads no working copy, and work standing in the stream refuses no start. It writes there only the accepted edits that wait for the task (per `EDN-edit-destination.md` EDN-FR-XHOI), after the run is recorded and before it is dispatched.
7. **GSU-FR-RWYQ** The prompt is read through `DRS-task-storage.md`'s `read_task_prompt` and is captured whole, with the checksum of the captured bytes. It is captured once and never re-read for that run.
7. **GSU-FR-MVCA** Where the plan item of the task links HLD parts (per `HLI-hld-index.md` HLI-FR-ICDR), the captured prompt ends with a section `## Linked HLD parts`, which holds the name, the file, and the text of each one. The section holds at most 60,000 bytes of text of parts. A part whose text does not fit in the rest of this limit has its name, its file, and a sentence that tells the agent to read it in that file, and the parts after it follow. A log record gives the count of these parts. A plan or an HLD that cannot be read adds nothing and stops no start.
8. **GSU-FR-NCJN** A run is enqueued with `auto_start` enabled and at the latest end of the project's run order (per `GRD-graduation.md` GRD-FR-VLFO). Enqueuing does not dispatch: the stream's queue decides when the run starts.
8. **GSU-FR-RNOM** A start or a restart that enqueues a run with a task shares that task (per `SBY-synthesis-branch-sync.md` SBY-FR-XOMT). It asks after the enqueue, so a refused start commits nothing. The start does not wait for the commit and does not fail with it.
9. **GSU-FR-RJRF** The queue, every run record and every captured prompt live under `FSA-filesystem-access.md`'s `short_data_dir()` and nowhere else. Nothing of it is written into a project's `.synthesis/`, and none of it is committed.
10. **GSU-FR-IRAC** A restart takes these same checks afresh, at the moment it is taken, against the stream the restart names, and it records its own `standing_work` choice and message. It reads the discarded run's captured input and reads the task's current prompt at no point.
11. **GSU-FR-DPSY** A failure after the capture but before the enqueue reclaims whatever it created before it reports, and returns the typed failure rather than a half-made run.
12. **GSU-FR-HIPF** Every check here is exercisable with no container runtime and no network: the image preflight reads configuration and verification state and, where Docker-in-Docker is enabled and the effective isolation is `none`, one filesystem entry, the socket path, rather than contacting a daemon or a registry.
13. **GSU-FR-PVFP** `start_direct_graduation(task_id, expected_worktree, expected_branch)` captures the prompt, runs the checks named here, and enqueues a **direct run** as one all-or-nothing operation. The run pins the worktree path and branch the author confirmed. A refusal leaves no run record, no queue entry, no task lock and no dispatched turn.
14. **GSU-FR-MZGD** `preflight_direct_graduation()` is a read-only answer about the active worktree: its path, its name, its branch or its detached state, the work stream it is the working copy of, and the complete set of its uncommitted paths. It creates nothing, and the start uses the same reading.
15. **GSU-FR-SZTZ** A direct start checks, in this order and before the image preflight: the task checks of GSU-FR-IJEE; `expected_worktree` is the active worktree, else `worktree_identity_changed` (per `GTC-git.md` GTC-FR-31); the worktree has a branch, else `direct_worktree_detached`; that branch is `expected_branch`, else `direct_branch_changed`; the worktree is clean, else `direct_worktree_dirty` with the complete path set.
16. **GSU-FR-ZTTS** A direct run records `standing_work` as `keep` and no commit message, and asks the author no standing-work choice. The clean check is made at the start and at no other moment: dispatch repeats nothing of it, so work the author adds afterwards is not refused.
17. **GSU-FR-GTRO** A refused start deletes no work stream. A stream that the author created before the start was refused remains a live stream of the project, whichever start refused.
18. **GSU-FR-NPFB** A restart of a discarded direct run takes the image preflight afresh and pins the worktree and branch the discarded run pinned. It makes no clean check and no active-worktree check, because the discarded run's work stays uncommitted in that worktree. A worktree whose directory is gone returns `direct_worktree_missing`.
19. **GSU-FR-RQDS** Where the project enables Docker-in-Docker and the effective isolation is `none`, the image preflight reads the settings of the active worktree (per `PSS-project-settings-storage.md` PSS-FR-DIND) and checks that the socket path names a Unix socket. The socket path is the stored path, or the platform default when the stored path is empty. A path that does not exist, a path that is not a Unix socket, and a platform that has no Unix sockets each refuse the start with `docker_socket_unavailable`. The refusal names the path. It is refused before a run, a queue entry or a task lock exists, for `start_graduation`, `start_direct_graduation`, a restart (GSU-FR-IRAC, GSU-FR-NPFB) and the creation of a pull run (per `GTC-git.md` GTC-FR-EGIP). The effective isolation is the one a launch finds (per `../tools/EAC-execute-agent-cli.md` EAC-FR-SNMS): it is `none` where the isolation resolves to `none` (per `GSS-global-settings-storage.md` GSS-FR-NCAQ), and also where it resolves to `microsandbox` and the project's `under_microsandbox` is `host_socket`. Where Docker-in-Docker is disabled, or the effective isolation is `microsandbox`, the preflight reads no socket path and the refusal cannot occur.
20. **GSU-FR-LMPW** The preflight checks the socket and never opens a connection to it. Whether the host daemon behind the socket answers is no part of the check, and the check does not read the socket group. A socket that disappears after the check is the launch's to report (per `../tools/EAC-execute-agent-cli.md` EAC-FR-HWQN).

## Contract surface

### The commands
```text
start_graduation(task_id, stream_id, standing_work, standing_work_message, openspec_change?) → GraduationRun
start_direct_graduation(task_id, expected_worktree, expected_branch) → GraduationRun
preflight_direct_graduation() → DirectGraduationPreflight
```

`start_graduation` is registered and shaped by `GRD-graduation.md`; the checks it makes before it creates anything are this module's. `start_direct_graduation` and `preflight_direct_graduation` are registered by this module.

### The typed refusals
```text
task_not_single_file        task_locked_by_graduation
openspec_mode_inactive       cli_unavailable
invalid_change_name          openspec_change_exists
unknown_stream               target_branch_required
vendor_image_unconfigured
vendor_image_invalid         vendor_execution_unsupported
backend_not_verified         stage_not_served
exchange_no_remote           exchange_no_token
image_empty
docker_backend_unverified    docker_socket_unavailable
worktree_identity_changed
direct_worktree_detached     direct_branch_changed
direct_worktree_dirty        direct_worktree_missing
not_a_git_repository
```

`docker_socket_unavailable` carries the socket path after a colon: `docker_socket_unavailable: <path>`. `openspec_mode_inactive` and `cli_unavailable` reject as an `OpenSpecFailure` of `OFP-openspec-failure-policy.md`, with the CLI state as `detail`.

### Payload shapes
```text
DirectGraduationPreflight {
  worktree_path,        // absolute path of the active worktree
  worktree_name,        // the directory's basename
  branch?,              // absent when the worktree is detached
  is_detached,
  stream?,              // { stream_id, stream_name, busy_run_id? } where the worktree is a stream's
  dirty_paths           // every uncommitted path, complete
}
```

### Internal (Rust API, not registered as Tauri commands)
- The image preflight, which `AIC-agentic-integrations.md` and `PSS-project-settings-storage.md` are read through.
- The capture of `CapturedGraduationInput`, whose shape `GRD-graduation.md` holds.

## Non-functional requirements
- The preflight opens no container, boots no VM, contacts no daemon, registry, or remote agent, and resolves no credential. It reads whether a GitHub token is present for an exchange remote (GSU-FR-DWFQ). Where Docker-in-Docker is enabled and the effective isolation is not Microsandbox, it reads the metadata of one path and no content. It does not inspect the image for a Docker daemon or for the OpenSpec CLI: the image probe of `OFP-openspec-failure-policy.md` OFP-FR-BZDP checks the CLI at the first dispatch of the run.
- A refusal costs no branch, no working copy and no task lock.
- `preflight_direct_graduation` opens one repository and reads its status once. It contacts no remote.
