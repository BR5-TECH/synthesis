# Run branch update

**Spec code:** `RBU`
**HLD:** ST-2, ST-5

## Intent
An implementation agent reads the repository, and it holds no credential and no Git write access. It cannot get new code from the target branch by itself. A **branch update** lets a work turn ask for it: the agent calls a tool, the turn ends, the application fetches the target branch of the run and merges it into the working copy of the run, and the run continues. The merge stays uncommitted until the run commits, so the review checks the conflict resolutions with the rest of the work. Out of scope: direct runs, pull runs, OpenSpec rework runs, PR summary runs, drift runs, A2A and ACP agents, a control of the author for this update, and the **Update stream** action of the author (`GRB-graduation-rebase.md`).

## Functional requirements

### Where it is offered
1. **RBU-FR-DQMK** A branch update is possible for a task run and for an OpenSpec apply run on a work stream, with their assisted work attempts. It is not possible for a direct run, a pull run, an OpenSpec rework run, a PR summary run, or a drift run.
2. **RBU-FR-HWTC** Each `work` turn of such a run on an agent CLI holds the tool `request_branch_update` (per `../tools/RBT-request-branch-update-tool.md`). No review turn and no other turn holds it.
3. **RBU-FR-ZKPA** The source of an update is the target branch that the run recorded (per `RPR-run-pull-request.md` RPR-FR-DKQQ). In an assisted work attempt it is the present base branch of the pull request. No argument, message, or setting of the agent selects it.

### The request
4. **RBU-FR-LVSE** A call of the tool records one pending update on the run, durably, before it answers. A further call while an update is pending records nothing more.
5. **RBU-FR-NBXR** Where a work turn completed with a pending update, the application takes no result from its answer: no check gate, no answer correction, and no review follows it. An escalation of that turn still rests the run.
6. **RBU-FR-TJOG** The application performs a pending update before the next work turn starts. A turn that stopped, by a pause, a stop, a failure, or a time limit, keeps the request.
7. **RBU-FR-CMYD** After an update the application dispatches a work turn of the same pass. It resumes the session of the turn that asked where the vendor reported one, and else it starts a fresh session.
8. **RBU-FR-FQHN** An update spends no pass. A run can update more than one time.
9. **RBU-FR-UAVE** After three updates in a row that changed nothing, with no accepted work turn between them, the tool refuses the next call until a work turn of the run is accepted.
   - *Why:* An agent that asks again for the same answer would spend the total time of the run.

### Fetch
10. **RBU-FR-GSKJ** The application fetches from the primary remote of the repository, `origin`, with the credential of the project (per `GTC-git.md` GTC-FR-12). The agent gets no GitHub token, no Git credential, and no Git write access.
11. **RBU-FR-PWXD** The application waits at most 120 seconds for the fetch. A pause, a stop, or a discard of the run ends the wait, and the application then writes nothing to the working copy.
12. **RBU-FR-OMEF** A fetch or a merge that fails changes no file of the working copy, no branch, and no recorded parent. The next work turn gets the failure as a typed code that holds no credential, address, or path of this computer.

### Merge
13. **RBU-FR-VNTA** Where the stream branch and the parents that the run already records hold the tip of the source, the update changes nothing: no file and no commit. The next work turn is told that nothing is new.
14. **RBU-FR-KDRL** Else the application merges the fetched tip into the working copy of the run, with its uncommitted work, and loses none of that work. It makes no commit, leaves no merge state in Git, never rebases, and never force-pushes.
15. **RBU-FR-YIZS** A path that Git cannot merge holds both sides and their common ancestor between conflict markers that name the work of the run and the target branch. A deletion on one side is marked in the same way. A binary file keeps the content of the run. A conflict is not a failure.
16. **RBU-FR-HMBQ** A conflict of a symbolic link, of a submodule, or of a file against a folder has no text to mark, and it fails the update. A merge that would write over an ignored file also fails the update.
17. **RBU-FR-CZWN** A stop of the application during the write of an update leaves no partly done merge. Before the next work turn, the next update, or a discard, and at launch, the application puts each written path back and keeps the request. Where it cannot put a path back, the run is blocked and runs no turn. To put a path back, it removes its own index lock only where no live writer of the application holds that lock.
18. **RBU-FR-BVKT** The check for a write that did not end, the merge, the write, and the record of an update are one step that no discard, pause, or Continue of the author can interrupt. Each such command sees the run before that step or after it. Where a command stopped, moved on, or ended the run before the step starts, the application writes nothing and records no update. The request stays, except where the run is discarded. The fetch is outside the step, so no command waits for the network.

### Base and commit
19. **RBU-FR-JQXU** After a merge the run is measured from a merge of its earlier base and the merged target commit. The review, the changed paths, and the proof of delivery count no change that came from the target as work of the run. A conflict resolution is work of the run.
20. **RBU-FR-EBOR** A later update merges what the target got after the earlier merge. It keeps the earlier conflict resolutions.
21. **RBU-FR-SFLC** The next commit that the application makes on the stream for the run, a commit of an abandoned turn included, records each merged target commit as a parent after the head of the stream. It is made also where it holds no other change.
22. **RBU-FR-ATKY** The application makes no commit of the stream while a changed file holds a conflict marker of an update. After a `ready` review such a file is handled as a `revise` verdict. A stopped turn then commits nothing, and its work stays in the working copy.
23. **RBU-FR-WNDI** Where assisted work restores the working copy of an attempt to the head of the stream, the application drops the target parents that the attempt recorded.
24. **RBU-FR-IXGU** The revert of a run commit that holds a target parent removes the work of the run and keeps the changes of the target. Where the parents of that commit do not merge cleanly, the revert is refused with `revert_conflict`.

### Turns and messages
25. **RBU-FR-PYHM** Each `work` and `review` turn of a run with an update carries `input.branch_updates`: each update in order, with its source branch, its target commit, its result, its failure code, and its conflicting paths.
26. **RBU-FR-TRVF** A message of the author that was submitted during a review turn of a run that can update reaches a work turn. A message that the review turn did not read is delivered when that turn ends.
27. **RBU-FR-LCAZ** Where a review of such a run would end the loop, and a message of the author from a review turn reached no work turn, the application dispatches a work turn of the same pass and then a new review, before it commits.
28. **RBU-FR-OGDS** The instruction of a work turn tells the agent when to ask for an update and to resolve each conflict with the applicable skills of the repository, or without one. The review instruction tells the review to check each resolution and to leave an update request to a work turn.

### Report
29. **RBU-FR-MZEC** Each performed update adds one entry to `branch_updates` of the run record, emits `"graduation run changed"`, and writes one record to the run log.
30. **RBU-FR-QDLB** The request, the fetch, the merge, the result, and the recovery of an update emit `LGC-logging.md` records with the run id and typed codes. No record holds a credential or the content of a file.
31. **RBU-FR-HFYP** An update runs on this computer, in the working copy of the run, for local and for remote execution. A remote turn receives the merged files with the snapshot of that working copy (per `GBX-git-branch-exchange.md` GBX-FR-MRUE).

## Contract surface

### The run record
Names match `../ui/RTL-run-timeline.md`:

```
GraduationRun {
  branchUpdates: BranchUpdate[],   // oldest first; absent reads empty
}

BranchUpdate {
  pass:              number,
  requestedAt:       timestamp,
  completedAt:       timestamp,
  sourceBranch:      string,
  targetCommit:      string | null,   // null where the fetch gave none
  result:            "updated" | "up_to_date" | "failed",
  failure:           string | null,   // a typed code, for "failed"
  conflictingPaths:  string[],        // at most 200
  updatedPaths:      number,          // the files the merge wrote
}
```

Failure codes: `no_source_branch`, `no_remote`, `fetch_failed`, `fetch_timed_out`, `remote_branch_missing`, `unsupported_conflict`, `would_overwrite`, `merge_failed`, and the typed causes of `GTC-git.md` GTC-FR-10.

### The turn input
```
input.branch_updates: [{
  source_branch, target_commit?, result, failure?,
  conflicting_paths: [string], updated_paths: number
}]
```

### Storage
`refs/synthesis/update/<run-id>` keeps the merged base of the run reachable. It is never pushed to a branch of the project.

## Non-functional requirements
- An update costs no agent turn of its own. It takes the time of one fetch and one merge.
- The merge reads path names and object ids, and reads a blob only for a path that both sides changed.
