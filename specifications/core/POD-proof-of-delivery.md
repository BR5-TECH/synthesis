# Proof of delivery

**Spec code:** `POD`
**HLD:** GR-7

## Intent
The backend step that gives the author evidence of what a run delivered. After a `ready` review, an implementation run makes one more agent turn: the **proof step**. The agent writes one self-contained HTML page, a brief of the change with the before and the after of the diff, and the host commits the page with the work, so the pull request that the run ends in carries it (per `RPR-run-pull-request.md` RPR-FR-SOHA). The author reads the page in the run region, in the merge decision of the Factory, and in a pull request, without reading the diff first. The proof is evidence, not a gate: the review alone decides whether work is ready, and a proof step that fails never takes committed work back. Out of scope: the viewer that shows the page (`../ui/MGD-merge-decision.md`, `../ui/GRU-graduation-runs.md`), the size of a page, and a policy that removes old proofs.

## Functional requirements
1. **POD-FR-LWJV** The proof step applies to a draft run, a direct run, and an OpenSpec apply run (per `OCR-openspec-change-runs.md`). It does not apply to a pull run, a PR summary run, an OpenSpec propose run, or an OpenSpec rework run.
2. **POD-FR-AUVH** The project setting `proofOfDelivery` is a boolean, project-public, with the default `true`, in the `factory` table (per `PSS-project-settings-storage.md` PSS-FR-MOQI, PSS-FR-GIIE). While it is `false`, no run makes a proof step, and the run's `proof.state` is `off`.
3. **POD-FR-JUWC** A run to which the proof step applies, and whose review answers `ready`, moves to `proving` after the commit of its work (per `GRD-graduation.md` GRD-FR-ARLT). It moves to `completed` when the proof step ends, whether the page is saved or not.
4. **POD-FR-KCGG** The proof step is one turn of the kind `proof` through the single dispatch seam (per `GXD-graduation-execution.md` GXD-FR-KOEX). It runs in the sandbox of the run, in the working copy that holds the committed work, with the same isolation and the same time limits as a work turn.
5. **POD-FR-AGCE** The structured input of the proof turn holds the captured prompt of the run, the change set of the run against its base commit, the run summary where one is recorded, the last review verdicts with the findings that stand, the decision ledger, the output path of the page, and the text of the built-in skill `proof-of-delivery`.
6. **POD-FR-OEND** The built-in skill `proof-of-delivery` tells the agent to write one HTML page that states what the work did, shows the before and the after of the changed text, inlines each image it shows as a data URL, loads no script, and refers to no other file and no network address.
7. **POD-FR-NJGC** The output path of the page is `.synthesis/proofs/<run id>.html`, relative to the root of the working copy.
8. **POD-FR-JZRN** The host commits the page alone, on the branch of the run, in one commit with the message `Proof of delivery: <run name>`. A change that the proof turn makes to any other path is discarded before the commit and is logged with its count of paths, and no path name.
   - *Why:* the review judged the committed work; a change after the review is work that no reviewer read.
9. **POD-FR-IRCO** The page is **saved** when the turn completes, the file exists at the output path, and the file starts with an HTML document type or an `html` element. The run then records `proof.state` `saved`, the path, the commit, and the size in bytes.
10. **POD-FR-VSOX** The page is **missing** when the turn fails, reaches the total time limit, is refused at launch, asks the author a question, ends with no valid file at the output path, or its commit fails. The run then records `proof.state` `missing` with an error code, commits nothing more, and moves to `completed`. A failed commit records `turn_failed`.
11. **POD-FR-PEOG** A proof turn that asks a question does not move the run to `awaiting_author`. The question is recorded in the log of the run, and the step ends as missing with the code `proof_asked_question`.
12. **POD-FR-HERX** A pause, a stage time limit, or an application shutdown during the proof turn moves the run to `interrupted`. Continue resumes the run at the proof step, not at the work turn (per `GRD-graduation.md` GRD-FR-XVUD).
13. **POD-FR-FBSH** `restart_proof_step(run_id)` is accepted for a `completed` run whose `proof.state` is `missing`. It makes a new proof step on the branch of the run, with the input of POD-FR-AGCE, and the run's state stays `completed`.
14. **POD-FR-AKZX** `restart_proof_step` is refused with `proof_not_missing` where `proof.state` is not `missing`, with `proof_target_gone` where the branch of the run no longer exists, and with `queue_busy` where another run holds the queue of the run. A refusal changes nothing.
15. **POD-FR-DZLU** A restarted proof step holds the queue of the run while its turn runs, and records `proof.state` `running`. It ends on the terms of POD-FR-IRCO or POD-FR-VSOX, and emits `"graduation run changed"` at its start and at its end.
16. **POD-FR-PVYT** `read_proof(run_id)` returns the path, the size, and the text of the saved page, read from the commit that `proof.commit` names. It is refused with `proof_not_saved` where `proof.state` is not `saved`.
17. **POD-FR-PPPU** `publish_proof(run_id)` publishes a saved page to the GitHub Pages site of the repository. It reads the Pages source branch and folder from GitHub, and refuses with `pages_not_configured` where the repository has no Pages site.
18. **POD-FR-DSXH** A publish commits the page at `<source folder>/proofs/<run id>.html` on the Pages source branch, and pushes that branch. It runs the main branch write check on that branch before its first write (per `GTC-git.md` GTC-FR-JWOL), and returns the URL of the page.
19. **POD-FR-FQXQ** A publish writes nothing until the author asks for it. No run, no pull request end, and no agent tool publishes a page.
20. **POD-FR-SMGR** Each proof turn counts against the source draft of its run as each other turn does (per `GXD-graduation-execution.md` GXD-FR-CYIW), and its spend reaches the ledger of `SPL-spend-and-limits.md`.
21. **POD-FR-JFLC** The step logs its start, its outcome, the error code of a missing page, the size of a saved page, and each publish with its outcome. No record holds the text of the page, a path inside the change set, or a token.

## Contract surface
### Tauri commands
- `"restart proof step (run_id)"` → `restart_proof_step(run_id)` → `GraduationRun`. Errors `proof_not_missing`, `proof_target_gone`, `queue_busy`, `run_not_found`. Invoked by `../ui/GRU-graduation-runs.md` (GRU-FR-UZRE) and `../ui/MGD-merge-decision.md`.
- `"read proof (run_id)"` → `read_proof(run_id)` → `{ path, html, size }`. Errors `proof_not_saved`, `run_not_found`. Invoked by `../ui/GRU-graduation-runs.md` (GRU-FR-GEAT) and `../ui/MGD-merge-decision.md`.
- `"publish proof (run_id)"` → `publish_proof(run_id)` → `{ url }`. Errors `proof_not_saved`, `pages_not_configured`, `main_branch_write_unconfirmed`, the GitHub request errors of `GTC-git.md`. Invoked by `../ui/MGD-merge-decision.md`.

### Record shapes
```
ProofRecord {                 // GraduationRun.proof (GRD-graduation.md)
  state,                      // "off" | "pending" | "running" | "saved" | "missing"
  path?,                      // ".synthesis/proofs/<run id>.html"; saved alone
  commit?,                    // the commit that holds the page; saved alone
  size?,                      // bytes; saved alone
  error?                      // missing alone: "turn_failed" | "timed_out" | "launch_failed"
                              //   | "proof_asked_question" | "file_missing" | "not_html"
}
```

### Events
- `"graduation run changed"` of `GRD-graduation.md`, at each change of `proof.state`.

### Built-in skill
- `proof-of-delivery`: one `SKILL.md` in the built-in skill set (per `DSL-dynamic-skills-loading.md`). The proof turn receives its text in its structured input, so the step does not depend on how an agent CLI finds skills.

## Non-functional requirements
- The page is agent output. The application never runs a script from it, and the viewers of the page show it with scripts and network loads off.
- The proof step adds one turn to a run and no pass. It never changes the verdict of the review and never reverts a commit.
- A page lives in Git with the work, so a teammate opens it after a normal checkout with no application.
