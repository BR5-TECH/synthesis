# Graduation rebase

**Spec code:** `GRB`
**HLD:** ST-2, ST-5

## Intent
Reconciling a work stream with the branch it was created from, and settling a pull that Git cannot settle alone. Runs on one stream stack on each other and never diverge, so a stream never diverges from itself. Its base branch, however, moves outside the application, so the author brings the stream up to that branch when it has moved: an **update**. The work of a stream reaches its target branch through a pull request (per `RPR-run-pull-request.md`), never through a merge on the author's machine. **Git settles what Git can settle.** A pull that Git cannot settle is handed to a **pull run**, a Graduation Run that resolves the conflicts and reviews the whole result in repeated passes, and its result reaches the local branch only after a `ready` review. An update path Git cannot merge reaches an agent as one semantic turn over the conflicts alone. An update is slow work that runs on its own, so it reports what it is doing while it runs, stops when the author asks, and records what it settled where they can act on it. A turn that cannot choose between two contradictory requirements asks the author, and their answer reaches the turn that follows. Out of scope: the stream, which is `WKS-work-streams.md`'s; the run and its controls, which are `GRD-graduation.md`'s; the Git integration that runs before a pull run exists, which is `GTC-git.md`'s; the work and review passes of a pull run, which are `../ai/GRL-graduation-loop.md`'s; the surfaces that show and control this work, which are `../ui/WSS-work-stream-selector.md`'s and `../ui/RUN-runs.md`'s; and the turn's container, which is `../tools/EAC-execute-agent-cli.md`'s.

## Functional requirements
1. **GRB-FR-CYWM** The operations here are an internal Rust API with typed requests and results. None is a `#[tauri::command]`, none is reachable from `src/**`, and none is a tool of an agent. An agent of a run asks only for the branch update of `RBU-run-branch-update.md`, which is no operation of this module. `update_work_stream` (`WKS-work-streams.md` WKS-FR-NRQT), `reconcile_pull` and `update_from_default_branch` (`GTC-git.md` GTC-FR-NJUY, GTC-FR-USMQ) call them.
2. **GRB-FR-PADR** An update starts for **one stream, at the author's request** through `update_work_stream`. A pull run starts for the active worktree's branch through `reconcile_pull`, or for the branch of a named worktree through `update_from_default_branch`, at the author's request. Nothing else starts an update or a pull of this module. No run triggers one, and nothing polls for a pull that has become possible. The branch update that a run agent asks for (`RBU-run-branch-update.md`) is neither.
4. **GRB-FR-QIHE** Before it compares anything, an update verifies that the stream's working copy holds no uncommitted path and that the base branch's worktree is clean (path rules per `WKS-work-streams.md` WKS-FR-JVLM). A dirty side returns `stream_dirty` or `base_dirty` with the complete path set, and a base branch no worktree holds returns `base_not_checked_out`. Nothing is written. A pull checks no side for cleanness.
5. **GRB-FR-YDTX** The merge base is the revision the two branches last shared. The three sides of every path are its content at that revision, its content on the base side, and its content on the other side.
6. **GRB-FR-EPYG** **A merge Git settles is settled.** A path that merges cleanly is written and **no question is raised about it**, whatever the path is and whichever side changed it. Nothing classifies a path, and no path is treated as carrying intent a text merge cannot see.
   - *Why:* Asking an agent to re-decide a clean merge is what made reconciliation cost a container and minutes for work Git had already finished correctly.
7. **GRB-FR-SRVN** A path Git **cannot** merge is an unresolved path. An update's semantic turn is asked about unresolved paths alone, each with `semantic_reason = "unresolved_conflict"`. A pull hands them to its pull run as `unresolvedPaths`. A deletion on one side of a path the other side changed is one of those.
9. **GRB-FR-NNLS** Where at least one path of a pull conflicts, the pull is handed to **one pull run** for the whole attempt (GRB-FR-FPYA) and not to a semantic turn. No turn is dispatched for a single path, and the run's work turns see every unresolved path together.
10. **GRB-FR-UHFE** The handoff is one unit. A failure at any point leaves the local branch, the source ref and the worktrees byte-identical to what they were, index entries included, and creates no run, no snapshot ref and no merge worktree.
11. **GRB-FR-MSNP** Where a path conflicts, the handoff runs the image preflight before it builds anything, with the same four refusals as `start_graduation` (per `GSU-graduation-start.md` GSU-FR-SQRC). A refusal returns the typed refusal, writes nothing and creates no run.
12. **GRB-FR-DZQE** At handoff the application builds the **merge snapshot**, a Git commit object. Its tree is the Git merge of the two pinned tips with diff3 conflict markers written into every path Git could not merge. Its parents are the pinned local tip and the pinned source tip. Neither branch moves when it is built.
13. **GRB-FR-RMQC** The application keeps the snapshot reachable under the private ref `refs/synthesis/merge/<run-id>` and removes that ref when the run ends. Until a pull is applied, no branch, no live worktree and no ref other than the private ref and the merge worktree's scratch branch is written.
14. **GRB-FR-FPYA** The handoff creates the **pull run** in the state `queued` and returns the run id, the run title and the conflicted paths to its caller (per `GTC-git.md` GTC-FR-EGIP). The run records the merge data of `GRD-graduation.md`. The guard is then released and the queue is offered a dispatch.
15. **GRB-FR-BXEJ** The **pinned tips** are the local tip and the source tip at handoff, or at the latest merge restart. Before each dispatch the application verifies that the local branch still stands at its pinned tip (per `GRD-graduation.md` GRD-FR-XHSE). A moved tip restarts the merge on the current tips and carries the work of the run (GRD-FR-KCZW, GRD-FR-BHHZ), and writes no branch and no live worktree.
16. **GRB-FR-VNKX** Continue and the answer to an escalation of a pull run are accepted where the pinned local tip moved. The dispatch that follows verifies the tip and restarts the merge. The request itself writes no branch and no worktree.
17. **GRB-FR-KOGU** The **merge worktree** is a linked worktree the run owns, at `short_data_dir()/g/<run-id>/mw/`, registered under the name `<run-id>-mw`, on the scratch branch `synthesis-work/merge-run/<run-id>`, seeded from the merge snapshot. Work turns run there. No live branch and no live worktree is written before approval.
18. **GRB-FR-LTVI** A `merge_work` turn runs in the merge worktree with `merge-work.md`. It resolves the unresolved paths and may change any other path needed to reconcile the merge. The repository is mounted read-only as for every work turn (per `../tools/EAC-execute-agent-cli.md` EAC-FR-FNFV), and no `/rebase` mount is supplied.
19. **GRB-FR-SRNW** A `merge_review` turn runs in a fresh session, a correction turn of `../ai/GRL-graduation-loop.md` GRL-FR-QKDC excepted, in a throwaway review checkout derived from the merge worktree, with the snapshot commit as base commit (per `../ai/GRL-graduation-loop.md` GRL-FR-YKRI), and with `merge-review.md`. It is read-only except build and test output.
20. **GRB-FR-YCMH** A `merge_review` checks the final result against both pinned branch versions and the repository specifications, for every path the merge changed, Git-clean paths included, and every path changed in reconciliation. It runs the project-defined build and test commands and invents none. It answers `ready` only when those checks and commands pass.
21. **GRB-FR-QPLA** One **pass** is one `merge_work` turn then one fresh `merge_review` turn. A `revise` verdict carries findings that go whole into the next `merge_work` turn. The `ReviewVerdict` rules hold (per `../ai/GRL-graduation-loop.md` GRL-FR-VIAT). The advisory-minor rule of GRL-FR-UQNV does not apply to a merge review.
22. **GRB-FR-TGAZ** A pull run has its own **pass budget of two passes**, a constant of this module and no project setting. When the budget is spent and the review still says `revise`, the run rests `awaiting_author` with the reason `pass_budget_exhausted` and keeps its queue and the project slot (per `GRD-graduation.md` GRD-FR-BNTC).
23. **GRB-FR-JQFO** Continue after `pass_budget_exhausted` adds two passes, keeps the merge worktree and the snapshot, and dispatches the run at once on the stream and the project slot it kept. A merge turn that escalates pauses the run in `awaiting_author` on the terms of GRB-FR-LADU, and the answers reach the phase that asked.
23. **GRB-FR-VTLQ** Every pull run turn is bounded by the graduation stage and total time limits (per `PSS-project-settings-storage.md` PSS-FR-HVSM, PSS-FR-RKTW). A pull run that spends its total time rests `awaiting_author` with `total_time_limit`, keeps its queue, the slot, the merge worktree and the snapshot. Its Continue resets the used total time alone. The semantic rebase turn takes the stage limit alone.
24. **GRB-FR-CWLD** The **apply step** runs only after a `ready` review. It takes the repository update guard and then performs these steps in this order: it verifies the pinned local tip, derives the result tree from the merge worktree, checks that no conflict marker stands in an unresolved path, and lands the result on the terms of `GRD-graduation.md` GRD-FR-AQNW.
25. **GRB-FR-ZEPB** A successful apply makes the run `completed` and records the merge result: `published` as `commit` or `rebased`, the commit id or the new tip, and the merged paths. It writes one `commit` record to the run log. A moved tip at apply restarts the merge (GRB-FR-BXEJ), and the apply writes nothing.
26. **GRB-FR-HUTP** An apply that would overwrite an uncommitted path, finds the guard held, or fails rests the run `blocked` with the code `merge_dirty_side`, `merge_guard_held` or `merge_apply_failed`. The run resumes at the phase `apply` and spends no new turn. Continue retries the apply.
27. **GRB-FR-NSAY** Conflict markers left in an unresolved path make the apply step handle the result as a `revise` verdict with one `critical` finding. Discard, pause, failure and a non-ready review leave the local branch, the source ref and the worktrees unchanged.
28. **GRB-FR-ASWC** The result of a pull reaches the local branch on the publication `{ kind: "commit", message }`: one commit holding it, or, for the strategy `rebase`, the replayed chain (per `GRD-graduation.md` GRD-FR-PRBZ). There is no default and no implicit commit.
29. **GRB-FR-WDHU** When a pull run ends, the application removes its merge worktree, its registration, its scratch branch and its snapshot ref. A run that rests in `awaiting_author` or `interrupted` keeps them. The first queue read after launch removes them for every run already ended.

30. **GRB-FR-YPEX** The application generates **one rebase artifact** for an update attempt that needs a semantic turn, under the run store at `short_data_dir()/m/<attempt-id>/`. It holds three mirrors — `base/`, `stream/`, `merged/` — for the **conflicting paths alone**.
31. **GRB-FR-AAVK** Beside those mirrors the artifact holds one **index document** naming every other path the update wrote and which side changed it, so the turn knows what moved around it without three renderings of each.
32. **GRB-FR-FMCU** Each artifact file is cut to one mebibyte. A path whose content passes that bound is truncated with the truncation stated in the file, and the turn is told the file is partial.
33. **GRB-FR-TOOU** The artifact is mounted by the application and never chosen by the model: it is supplied as `../tools/EAC-execute-agent-cli.md`'s typed semantic-rebase mount, read-only, at the fixed container root `/rebase`, for that one turn.
34. **GRB-FR-VZHV** The semantic turn reaches **no Git capability of any kind**, and the guarantee is enforced rather than argued from: every repository-metadata path inside its execution directory is masked, and the executor refuses to launch the turn otherwise (per `../tools/EAC-execute-agent-cli.md` EAC-FR-41).
35. **GRB-FR-LADU** A semantic turn that cannot choose between contradictory requirements escalates, carrying its reason and its questions to the author on exactly the terms an execution turn escalates (per `GXD-graduation-execution.md` GXD-FR-HGSU).
36. **GRB-FR-YRHM** An update spends at most **three semantic turns** for one request. A request whose turns ran and still settled nothing answers `conflicted`, naming the paths that are still unsettled. A request where no turn ran at all rests with the typed `update_attempts_exhausted`.
36. **GRB-FR-VMUW** An update that needs a semantic turn first asks the agent of `semantic_rebase` if it can start (per `IMA-implementation-agents.md` IMA-FR-WQCP). A refusal ends the update with its typed code (per `GSU-graduation-start.md` GSU-FR-SQRC), dispatches no turn, and moves no branch. An update that Git settles asks no agent.
    - *Why:* A failure to launch a container and a conflict an agent could not resolve ask opposite things of the author, so they are answered apart.
37. **GRB-FR-PBJX** The author's own retry of an update grants three more semantic turns, and nothing else does. A retry re-plans the update from the pinned revision and from what the stream holds at that moment.
38. **GRB-FR-ZQNW** An update that escalates records the reason and the questions on the stream's update record (per `WKS-work-streams.md` WKS-FR-ZKUP), as an escalation with `origin = "semantic_merge"`, on the terms `GXD-graduation-execution.md` GXD-FR-HGSU sets. It carries no resumable session, an update turn being re-planned rather than resumed.
39. **GRB-FR-KMXT** The author's answers reach the update's semantic turns as structured input alone, in `author_decisions`. Each entry carries the question asked, the answer given, its summary, the note, the turn `semantic_rebase` and the pass `1`, an update having one pass. None reaches the turn in an argument, an environment variable, or a composed instruction.
40. **GRB-FR-WCHL** An answered escalation re-plans the update from the pinned revision and from what the stream holds at that moment, under a new attempt and a new artifact. The answers stand for every turn of that update.
41. **GRB-FR-LDGQ** The answers of an update stay in the update's decision ledger (per `GXD-graduation-execution.md` GXD-FR-NWSL). A later escalation of the same update adds its answers and replaces none. The ledger ends when the update settles or its record is cleared. The instruction of every semantic turn says that the decisions are binding (per `../ai/GRL-graduation-loop.md` GRL-FR-BNDD).
41. **GRB-FR-JIRD** **One apply step of a pull run or one update runs in a repository at a time**, under the repository update guard (per `WKS-work-streams.md` WKS-FR-HLGN). A request made while the guard is held is refused with `merge_in_progress` or `update_in_progress` and changes nothing. The hold carries the update's cancellation (GRB-FR-MWTC, GRB-FR-TXVL).
   - *Why:* A pull writes the local branch and an update reads a pinned revision of its base, so two of them at once in one repository would write one worktree from two directions.
42. **GRB-FR-MWTC** An update is **cancellable at any point**, including while a semantic turn is executing. A cancelled update answers `update_cancelled`, leaves both branches and both working copies byte-identical to what they were (GRB-FR-TXVL), and reclaims its attempt exactly as an exhausted one does. The cancellation reaches the turn's container through the executor rather than by abandoning the turn.
43. **GRB-FR-XPLV** An update reports its progress as it advances: which semantic turn of the bound it has begun, the attempt that turn belongs to, and the paths that turn is reconciling. The report reaches the author through `WKS-work-streams.md`'s `"work stream update progress"` (WKS-FR-FQLS) and, as one determinate in-flight operation, through `PRG-progress-reporting.md` (PRG-FR-11).
45. **GRB-FR-KZUN** Every semantic turn of an update carries an activity sink bound to its **attempt**, so what the turn does reaches the surface watching it (per `AGV-agent-activity.md` AGV-FR-03 and `../ui/RUN-runs.md` RUN-FR-ZQWA). An update belongs to a stream and to no run, so the attempt is what its activity is keyed by.
46. **GRB-FR-OHWT** Every update attempt, handoff, dispatch, tip-check refusal, apply and cleanup emits through `LGC-logging.md` under the `backend` domain, correlated by the stream id and the attempt id or run id. A pull run's records carry the domains of `../ai/GLG-graduation-loop-logging.md` GLG-FR-QNLC. No record carries a file's content.
47. **GRB-FR-BQNF** An **update** brings one stream branch up to a pinned revision of its base branch, at the author's request and at no other moment, under the strategy the request names. It writes the stream branch and the stream working copy alone.
48. **GRB-FR-DYUA** An update stands on the pinned revision the request carries and resolves the base branch no second time (per `WKS-work-streams.md` WKS-FR-PWZC). Every comparison, merge, replay and semantic turn of that update reads that one revision.
49. **GRB-FR-HJZC** `merge_source` merges the pinned base revision into the stream branch and creates the resulting merge commit. An update takes no publication: it commits on the stream branch, and it applies nothing to the base worktree.
50. **GRB-FR-RMKD** `rebase_source` replays the stream commits onto the pinned base revision and rewrites them. The stream branch then holds that revision as an ancestor and carries the replayed commits alone.
51. **GRB-FR-WGPS** A `rebase_source` update completes the whole replay comparison first, gathers the unresolved paths of every conflicting step into one set, and dispatches **one** semantic turn over that set. It dispatches no turn for a single replayed commit.
    - *Why:* A turn for each replayed commit would spend a container and minutes for each commit, and would ask the author one question several times over.
52. **GRB-FR-NFEB** Where the stream branch already holds the pinned revision, the outcome is `nothing_to_update` and nothing is written. Where every path reconciles cleanly, the outcome is `updated` and no agent turn is dispatched.
53. **GRB-FR-TXVL** An update is one unit. A cancellation, a conflict, an escalation, a stale-revision refusal and a failure each leave both branches and both working copies byte-identical to what they were, index entries included.
54. **GRB-FR-CLRO** An update takes the clean checks of GRB-FR-QIHE, the three-side comparison of GRB-FR-YDTX, and the rule of GRB-FR-EPYG. Its artifact, three-turn bound, escalation and cancellation stand on GRB-FR-YPEX to GRB-FR-MWTC. It reports its progress through `WKS-work-streams.md`'s `"work stream update progress"` (WKS-FR-FQLS).
55. **GRB-FR-ITCJ** Every behaviour here except the semantic turn of an update and the turns of a pull run is exercisable on a machine with no container runtime, no agentic CLI, no credential and no network: the clean checks, the three-side comparison, the deterministic merge, the snapshot build, the artifact generation, the apply step and every refusal reach none of them.

## Contract surface

### Internal (Rust API, not registered as Tauri commands)
```text
hand_off_pull(subject)                            → PullHandoff | PullHandoffFailure
verify_merge_tips(run_id)                         → () | MergeBranchMoved
restart_merge(run_id)                             → MergeRestartOutcome | MergeRestartFailure
apply_merge(run_id)                               → MergeApplyOutcome | MergeApplyFailure
release_merge_run(run_id)                         → ()

release_rebase_artifact(attempt_id)               → ()
run_update(stream_id, strategy, base_revision, decisions, dispatch)
                                                  → UpdateOutcome | UpdateFailure
spawn_update(stream_id, strategy, base_revision, decisions)
                                                  → StreamUpdateRecord | UpdateFailure
cancel_update(stream_id)                          → bool
```

```
PullHandoff {                    // GRB-FR-FPYA
  run_id, run_title,
  conflicted_paths
}

PullHandoffFailure =
    ImagePreflightRefused { refusal }
  | SnapshotBuildFailed { reason }
  | MergeInProgress              | UpdateInProgress

MergeSnapshot {                  // GRB-FR-DZQE, GRB-FR-RMQC
  commit,                        // the snapshot commit id
  ref_name,                      // refs/synthesis/merge/<run-id>
  base_tip, stream_tip,          // the two parents: the local tip and the source tip
  unresolved_paths               // paths carrying diff3 markers
}

MergeApplyOutcome =
    { kind: "applied", published, commit?, merged_paths }

MergeApplyFailure =
    MergeBranchMoved { branch, expected, actual }   // the merge restarts
  | MergeDirtySide { paths }     // run rests blocked, merge_dirty_side
  | MergeGuardHeld               // run rests blocked, merge_guard_held
  | MergeApplyFailed { paths }   // run rests blocked, merge_apply_failed
  | MarkersRemain { paths }      // handled as a revise verdict (GRB-FR-NSAY)

MergeRestartOutcome =
    { kind: "restarted", snapshot, carried_commit, redo_paths }
  | { kind: "already_merged" }

MergeRestartFailure =
    BranchUnreadable { branch }    // run ends failed, merge_branch_moved
  | UnsupportedConflict            // run ends failed, unsupported_conflict
  | RestartFailed { reason }       // run rests blocked, merge_restart_failed

UpdateRequest {
  stream_id,
  stream_branch, stream_worktree_path,
  base_branch,  base_worktree_path,
  base_revision,               // pinned by the author's confirmation; the single
                               //   source every step reads (GRB-FR-DYUA)
  strategy,                    // "merge_source" | "rebase_source"
  decisions                    // [StreamMergeDecision] the author has already given
}

UpdateOutcome =
    { kind: "nothing_to_update" }
  | { kind: "updated", attempt_id, updated_paths, semantic_turns }
  | { kind: "conflicted", attempt_id, conflicted_paths }
  | { kind: "escalated", attempt_id, reason, questions }

UpdateFailure =
    StreamDirty { paths }        | BaseDirty { paths }
  | BaseNotCheckedOut
  | StaleBaseRevision { base_branch, expected, actual }
  | UpdateAttemptsExhausted     | UpdateInProgress | MergeInProgress
  | UpdateCancelled
  | ArtifactGenerationFailed { reason }
  | UpdateApplicationFailed { paths }

MergeConflict {                  // what one update semantic turn is asked about
  path,                          // project-relative
  base_change,                   // "created" | "updated" | "deleted" | "unchanged"
  stream_change,                 // the same four
  merged_file                    // container path of the conflicted merge, under /rebase/merged/
}
```

The pull run's own record, `GraduationMergeData`, and the merge turn input,
`MergeTaskContext`, are owned by `GRD-graduation.md` and
`GXD-graduation-execution.md`. The pass budget of two is a constant of this
module (GRB-FR-TGAZ).

`merged_file` names a path inside the attempt's mount, so it does not outlive the
attempt. The update record keeps `StreamMergeConflict` instead, which holds the
path and the two side changes and no container path (per `WKS-work-streams.md`
WKS-FR-ZKUP).

Typed errors surfaced to the author by `WKS-work-streams.md`, which holds the whole list: `unsupported_conflict`, `stream_dirty`, `base_dirty`, `base_not_checked_out`, `merge_in_progress`, `stale_base_revision`, `update_attempts_exhausted`, `update_in_progress`, `update_cancelled`, and the start refusals of GRB-FR-VMUW.

Block codes of a pull run at the apply step: `merge_dirty_side`, `merge_guard_held`, `merge_apply_failed` (GRB-FR-HUTP). Block code of a merge restart: `merge_restart_failed` (per `GRD-graduation.md` GRD-FR-LXXH). Rest reason after the pass budget: `pass_budget_exhausted` (GRB-FR-TGAZ). Rest reason after the total time limit: `total_time_limit` (GRB-FR-VTLQ).

## Non-functional requirements
- The comparison reads path names and object ids rather than file contents, and reads a blob only for a path both sides changed.
- The apply step holds the repository update guard for the time of one landing. Nothing waits on it to answer a read of the project's streams.
- The artifact of an update is removed when its attempt completes, whatever the attempt decided, a cancelled attempt included. An escalated update keeps its questions on the update record rather than in the artifact.
- A `rebase_source` update costs one semantic turn at most for the whole replay, whatever number of stream commits it rewrites.
- A pull run costs two passes at most before it asks the author. An update takes as long as its turns take, and one turn is minutes. A cancellation is answered without waiting for a container to exit.
- The merge snapshot and the merge worktree are the only copies of a pull run's work. They live in application storage and are never inside the author's worktrees.
