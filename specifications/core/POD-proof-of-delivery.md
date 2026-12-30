# Proof of delivery

**Spec code:** `POD`
**HLD:** GR-7

## Intent
The backend step that shows the author what a run changed and how the product behaves now. After a `ready` review, an implementation run of a task makes one more agent turn: the **proof step**. The agent writes one self-contained HTML page that shows the change with pictures: screenshots, flowcharts, or sequence diagrams of the before and the after. A person who does not read code understands the page. The author reads the changed text in the diff view, so the page holds none of it. The host stores the page beside the task of the run, on the `synthesis` branch, so the proof outlives the branch of the run and reaches every checkout with the task. The author reads the page from the task tab, the OpenSpec change tab, the run region, and the merge decision of the Factory, without reading the diff first. The proof is for the author alone: no agent receives it. The proof is evidence, not a gate: the review alone decides whether work is ready, and a proof step that fails never takes committed work back. Out of scope: the viewer and the button that open the page (`../ui/GRU-graduation-runs.md`, `../ui/MGD-merge-decision.md`), proofs of earlier runs, a limit on the size of a page, and a policy that removes old proofs.

## Functional requirements
1. **POD-FR-LWJV** The proof step applies to a task run on a work stream, and to an OpenSpec apply run (per `OCR-openspec-change-runs.md`) that has a source task (POD-FR-WMGJ). It does not apply to a direct run, a pull run, a PR summary run, an OpenSpec propose run, or an OpenSpec rework run. A run that it does not apply to has the `proof.state` `off`.
1. **POD-FR-WMGJ** The **source task** of a run is the task that keeps its proof. For a task run it is the task of the run. For an apply run it is the task of the newest propose run that wrote the change of the apply run: a propose run of the same change name that committed, that is not `discarded`, and that ran on the stream of the apply run or whose commit the head of that stream holds. A send-back run that corrects an apply run (per `GRD-graduation.md` GRD-FR-JYQT) has the source task of that apply run, also through a chain of send-back runs. A run whose source task is not in the project has no source task.
2. **POD-FR-AUVH** The project setting `proofOfDelivery` is a boolean, project-public, with the default `true`, in the `factory` table (per `PSS-project-settings-storage.md` PSS-FR-MOQI, PSS-FR-GIIE). While it is `false`, no run makes a proof step, and the run's `proof.state` is `off`.
3. **POD-FR-JUWC** A run to which the proof step applies, and whose review answers `ready`, moves to `proving` after the commit of its work (per `GRD-graduation.md` GRD-FR-ARLT). It records the source task in `proof.draftId`. It moves to `completed` when the proof step ends, whether the page is saved or not.
4. **POD-FR-KCGG** The proof step is one turn of the kind `proof` through the single dispatch seam (per `GXD-graduation-execution.md` GXD-FR-KOEX). It runs in the sandbox of the run, in the working copy that holds the committed work, with the same isolation and the same time limits as a work turn.
5. **POD-FR-AGCE** The structured input of the proof turn holds the captured prompt of the run, the **task base** (POD-FR-TZAV), the change set between the task base and the **work commit** (the last commit of the run, or the head of the branch where the run made none or the branch no longer holds it), the run summary where one is recorded, the last review verdicts with the findings that stand, the decision ledger, the output path of the page, and the text of the built-in skill `proof-of-delivery`. It holds no stored proof.
6. **POD-FR-OEND** The built-in skill `proof-of-delivery` tells the agent to write one HTML page for a person who uses the product and does not read code. The page has these parts, in this order: a headline that says what is different now, a short summary, the before and after, the other effects that a person notices, and what a person must know (what is not done, what is not proven, and the result of the review). These limits are instructions of the skill alone: the host checks none of them.
   - The before and after holds one visual comparison for each important change, at most 4, and at least 1. The kind of change decides the picture: screenshots for a screen, two flowcharts for a process, two sequence diagrams for an exchange between parties, and a table of situations for a rule. A change that no user sees gets one picture of what is better, and the page says that no user sees a difference.
   - The page holds no diff, no code, no text of a specification, no requirement id, no commit id, no file name, and no name of a function or an event.
   - The page has at most 1500 words, so a person reads it in 5 to 7 minutes.
   - The page holds at most 6 screenshots, each inlined as a data URL. Where the agent can take no screenshot of a changed screen, it draws the screen, and the caption says that the picture is a drawing.
   - The page loads no script and refers to no other file and no network address.
   - The agent renders the finished page, looks at it, and corrects what is not readable.
1. **POD-FR-WEUD** The proof turn can start the changed product and the product at the task base, to take screenshots. It keeps the files that it makes for this outside the working copy, and it stops each process that it started.
7. **POD-FR-NJGC** The output path of the turn is `.synthesis/proofs/<run id>.html`, relative to the root of the working copy. The file at that path is a working file of the step, and not the stored proof.
1. **POD-FR-TZAV** The **task base** is the commit that the branch held before the first work on the task. The host reads the runs of the stream of the run in the order of the queue, from the run itself back to the oldest. It passes over a run that made no commit, and stops at the first run that made a commit and has another source task or none. The task base is the base commit of the oldest run with the same source task and a commit in that series. Where that commit is not an ancestor of the work commit, or where a merge commit stands between the two, the task base is the base commit of the run, which holds the merged target after a branch update (`RBU-run-branch-update.md` RBU-FR-JQXU).
   - *Why:* a stopped run or a run that was sent back made a part of the same change. A page about the last run alone shows a part of the change as the whole.
8. **POD-FR-JZRN** The step commits nothing on the branch of the run. After the host reads the page, it removes the page from the working copy and discards each other change that the proof turn made to the working copy. A restarted step keeps each path that differed from the head before the turn. Where the host cannot read these paths, the restarted step starts no turn and discards nothing, and the page is missing with `launch_failed`. The step logs the count of discarded paths, the page not included, and no path name.
   - *Why:* the review judged the committed work; a change after the review is work that no reviewer read. The pull request of the run carries no proof page.
9. **POD-FR-IRCO** The page is **saved** when the turn completes, the file exists at the output path, the file starts with an HTML document type or an `html` element, and the host wrote it as the stored proof of the source task (POD-FR-YQXC). The run then records `proof.state` `saved`, `proof.draftId`, and the size in bytes.
10. **POD-FR-VSOX** The page is **missing** when the turn fails, reaches the total time limit, is refused at launch, asks the author a question, ends with no valid file at the output path, or the host cannot write the stored proof. The run then records `proof.state` `missing` with an error code and moves to `completed`. A write that fails records `store_failed`.
1. **POD-FR-YQXC** The **stored proof** of a task is the page `proof.html` and its record `proof.toml` in the folder of the task (per `DRS-task-storage.md` DRS-FR-SIMY). The record names the run, its name, its time of creation, the OpenSpec change where the run is an apply run or a send-back run that corrects one, and the time of the write. A task holds at most one stored proof: the proof of its final successful run. A later saved page replaces it. A run that fails, is discarded, or ends with a missing page leaves it as it is. A run that is discarded while its proof turn runs stores nothing.
1. **POD-FR-SIMY** The write of the stored proof is an act of the host and no edit of the author. It is allowed while a run holds the task and while the task is `graduated`. It changes no byte of the record, the prompt, or the images of the task.
1. **POD-FR-CTEJ** The stored proof reaches the remote with its task, with no further action of the author (per `SBY-synthesis-branch-sync.md` SBY-FR-SCLF). A failure of the commit or of the push never fails a run and never delays it, and never turns `saved` into `missing`. The application logs the failure, with no text of the page.
   - *Why:* a proof that the host wrote on disk is readable on this machine whatever the remote does.
11. **POD-FR-PEOG** A proof turn that asks a question does not move the run to `awaiting_author`. The question is recorded in the log of the run, and the step ends as missing with the code `proof_asked_question`.
12. **POD-FR-HERX** A pause, a stage time limit, or an application shutdown during the proof turn moves the run to `interrupted`. Continue resumes the run at the proof step, not at the work turn (per `GRD-graduation.md` GRD-FR-XVUD).
13. **POD-FR-FBSH** `restart_proof_step(run_id)` is accepted for a `completed` run whose `proof.state` is `missing`. It makes a new proof step on the branch of the run, with the input of POD-FR-AGCE, and writes the stored proof on the terms of POD-FR-YQXC. The run's state stays `completed`.
14. **POD-FR-AKZX** `restart_proof_step` is refused with `proof_not_missing` where `proof.state` is not `missing`, with `proof_target_gone` where the branch of the run no longer exists, with `proof_no_task` where the run has no source task, with `proof_superseded` where the task holds the stored proof of a run that was created later, and with `queue_busy` where another run holds the queue of the run. A refusal changes nothing.
15. **POD-FR-DZLU** A restarted proof step holds the queue of the run while its turn runs, and records `proof.state` `running`. It ends on the terms of POD-FR-IRCO or POD-FR-VSOX, and emits `"graduation run changed"` at its start and at its end.
16. **POD-FR-PVYT** `read_proof(run_id)` returns the size and the text of the stored proof of the run's source task, where the run is the run that made it. It is refused with `proof_not_saved` where `proof.state` is not `saved` or the run records no source task, with `proof_replaced` where the task holds the proof of another run, and with `proof_not_here` where this machine holds no stored proof for the task.
1. **POD-FR-QNZY** `read_task_proof(task_id)` returns the size and the text of the stored proof of the task, with the id and the name of the run that made it. It reads the task storage alone: it needs no run record and no branch of a run. It is refused with `proof_not_saved` where the task holds no stored proof, and with `proof_not_here` on the terms of POD-FR-REEG.
1. **POD-FR-REEG** A proof is **not yet on this machine** where this machine holds no stored proof for the task and the fetched `<remote>/synthesis` holds one.
1. **POD-FR-COMT** `get_task_proof_status(task_id)` answers one state of the proof of a task, and the first rule that holds decides it: `making` while the proof step of a run with that source task runs; `saved` where the task holds a stored proof; `not_here` on the terms of POD-FR-REEG; `missing`, with the error code, where the newest run with that source task that reached the end of a proof step has a missing page; else `none`.
1. **POD-FR-JGGH** `get_change_proof_status(stream_id, change)` answers the state of the proof of one OpenSpec change on the terms of POD-FR-COMT, over the apply runs of that change, the send-back runs that correct one, and a stored proof whose record names that change. Its task is the source task of the newest such run on this machine, else the task whose stored proof names the change, so a machine with no run record finds it. Where `stream_id` is given and such runs stand on that stream, those runs alone count.
17. **POD-FR-PPPU** `publish_proof(run_id)` publishes the stored proof that `read_proof` returns for the run to the GitHub Pages site of the repository. It reads the Pages source branch and folder from GitHub, and refuses with `pages_not_configured` where the repository has no Pages site.
18. **POD-FR-DSXH** A publish commits the page at `<source folder>/proofs/<run id>.html` on the Pages source branch, and pushes that branch. It runs the main branch write check on that branch before its first write (per `GTC-git.md` GTC-FR-JWOL), and returns the URL of the page.
19. **POD-FR-FQXQ** A publish writes nothing until the author asks for it. No run, no pull request end, and no agent tool publishes a page.
1. **POD-FR-DEGH** The application puts a proof page in the context of no agent: not in the discussion of a task, not in the input of a run, not in a review, and not in a discussion or a pass of the Factory.
    - *Why:* the proof is for the author. A reviewer forms its own verdict from the work.
20. **POD-FR-SMGR** Each proof turn counts as each other turn of its run does (per `GXD-graduation-execution.md` GXD-FR-CYIW, `OCR-openspec-change-runs.md` OCR-FR-XIBE), and its spend reaches the ledger of `SPL-spend-and-limits.md`.
21. **POD-FR-JFLC** The step logs its start, its outcome, the error code of a missing page, the size of a saved page, and each publish with its outcome. No record holds the text of the page, a path inside the change set, or a token.

## Contract surface
### Tauri commands
- `"restart proof step (run_id)"` → `restart_proof_step(run_id)` → `GraduationRun`. Errors `proof_not_missing`, `proof_target_gone`, `proof_no_task`, `proof_superseded`, `queue_busy`, `run_not_found`. Invoked by `../ui/GRU-graduation-runs.md` (GRU-FR-UZRE) and `../ui/MGD-merge-decision.md`.
- `"read proof (run_id)"` → `read_proof(run_id)` → `{ html, size, runId, runName }`. Errors `proof_not_saved`, `proof_replaced`, `proof_not_here`, `run_not_found`. Invoked by `../ui/GRU-graduation-runs.md` (GRU-FR-GEAT) and `../ui/MGD-merge-decision.md`.
- `"read task proof (task_id)"` → `read_task_proof(task_id)` → `{ html, size, runId, runName }`. Errors `proof_not_saved`, `proof_not_here`, the "not found" of `DRS-task-storage.md`. Invoked by `../ui/GRU-graduation-runs.md` (GRU-FR-RVPW).
- `"get task proof status (task_id)"` → `get_task_proof_status(task_id)` → `ProofStatus`. Invoked by `../ui/NAW-new-artifact.md` and `../ui/GRU-graduation-runs.md` (GRU-FR-GEAT).
- `"get change proof status (stream_id, change)"` → `get_change_proof_status(stream_id, change)` → `ProofStatus`. `stream_id` is null for a change that the tab reads from no stream. Invoked by `../ui/OCW-openspec-change-workspace.md`.
- `"publish proof (run_id)"` → `publish_proof(run_id)` → `{ url }`. Errors `proof_not_saved`, `proof_replaced`, `proof_not_here`, `pages_not_configured`, `main_branch_write_unconfirmed`, the GitHub request errors of `GTC-git.md`. Invoked by `../ui/MGD-merge-decision.md`.

### Record shapes
```
ProofRecord {                 // GraduationRun.proof (GRD-graduation.md)
  state,                      // "off" | "pending" | "running" | "saved" | "missing"
  draftId?,                   // the source task; every state but "off"
  size?,                      // bytes; saved alone
  error?                      // missing alone: "turn_failed" | "timed_out" | "launch_failed"
                              //   | "proof_asked_question" | "file_missing" | "not_html"
                              //   | "store_failed"
}

StoredProofRecord {           // proof.toml beside proof.html in the task folder
  run_id,
  run_name,
  run_created_at,             // RFC 3339 UTC
  change?,                    // the OpenSpec change; an apply run alone
  saved_at                    // RFC 3339 UTC
}

ProofStatus {
  state,                      // "none" | "making" | "saved" | "missing" | "not_here"
  draftId?,                   // every state but "none"
  runId?,                     // the run of the stored proof, in each state where one is stored
  error?                      // "missing" alone
}
```

### Events
- `"graduation run changed"` of `GRD-graduation.md`, at each change of `proof.state`. The stored proof is written before the event that reports `saved`.

### Built-in skill
- `proof-of-delivery`: one `SKILL.md` in the built-in skill set (per `DSL-dynamic-skills-loading.md`). The proof turn receives its text in its structured input, so the step does not depend on how an agent CLI finds skills.

## Non-functional requirements
- The page is agent output. The application never runs a script from it, and every viewer of the page shows it in a restricted frame with scripts, storage, and network loads off.
- The proof step adds one turn to a run and no pass. It never changes the verdict of the review and never reverts a commit.
- A stored proof lives on the `synthesis` branch with its task, so the author opens it on each machine that has that branch, also after the branch of the run is deleted. The growth of that branch by stored pages is accepted.
