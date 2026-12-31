# Graduation loop

**Spec code:** `GRL`
**HLD:** GR-1, GR-2, FA-22

## Intent
The agent loop a graduation run is driven by. It holds two phases and no more: a **work** turn that drives an execution agent against the run's work stream until the agent reports the task finished, and a **review** turn that judges what the work turn wrote. A review that ends the loop also gives the **run summary** of the work, a title and a description that a pull request can reuse, and a **PR summary run** (per `../core/GRD-graduation.md` GRD-FR-KAKU) is one turn that writes such a title and description for a whole head branch. Both follow the repository's own pull request template, skills and agent instructions, because the shape of a pull request is the project's decision. A **pull run** (per `../core/GRD-graduation.md` GRD-FR-MRNQ) drives the same two phases under its own instructions: a **merge work** turn that resolves a merge Git could not settle in an isolated merge worktree, and a fresh **merge review** turn that judges the result against both branches and the repository's specifications. An **OpenSpec change run** (per `../core/OCR-openspec-change-runs.md`) also drives the same two phases: an **apply** run's work turn implements the OpenSpec tasks of an OpenSpec change and its review verifies the code against the OpenSpec change, and a **rework** run's work turn revises an OpenSpec change on the author's instruction and its review judges the revision. A work turn runs the project's own checks and records their results in the **check folder** of its working copy. It ends with every required check passed or it asks the author, and a **check gate** on its answer holds it to that rule. A review turn runs no check: it reads that record and judges it, so a pass runs each check once. The loop enforces no shape on the work. It tells the agent what was asked for and where to find the project's own instructions; what a change must contain is the project's rule, not this module's. A review that answers `ready` ends the run; one that asks for revision starts one further work turn while the project's pass budget holds one, and a review that still asks for revision when the budget is spent stops the run for the author. A pull run has a pass budget of its own. Each turn is bounded by the project's stage time limit, and the whole run by its total time limit, so an author can give a long run more room or stop a run that costs too much. Out of scope: the container the turn runs in, which is `../tools/EAC-execute-agent-cli.md`'s; the dispatch seam, which is `../core/GXD-graduation-execution.md`'s; and the run's states and queues, which are `../core/GRD-graduation.md`'s.

## Functional requirements
1. **GRL-FR-EKXT** This loop is composed and driven through the `rig` framework, separate from `CVL-conversation-loop.md` in prompt, tool set, state and lifecycle. One instance runs per work stream at a time (per `../core/WKS-work-streams.md` WKS-FR-NDSV).
2. **GRL-FR-GADT** Every instruction this loop uses is a file under `resources/prompts/graduation/`, compiled into the binary at build time: `work.md`, `review.md`, `rebase.md`, `refusals.md`, `merge-work.md`, `merge-review.md`, `pr-summary.md`, `openspec-propose.md`, `openspec-apply.md`, `openspec-rework.md`, `drift-scope.md`, `drift-compare.md`, `drift-confirm.md`, and `maintainer.md`. `refusals.md` holds every correction text. `openspec-propose.md`, `openspec-apply.md`, and `openspec-rework.md` each hold the two blocks of one phase (GRL-FR-FYKL, GRL-FR-APHV, GRL-FR-EUSF, GRL-FR-NWSC, GRL-FR-CWSA). `rebase.md` serves the semantic rebase turn of a stream update alone. A pull run compiles `merge-work.md` and `merge-review.md`, and compiles none of `work.md`, `review.md` and `rebase.md`. A PR summary run compiles `pr-summary.md` alone, and a drift run the three `drift-` files alone. No run reads one from disk, and no operation accepts, returns or overrides one. `work.md`, `review.md`, `merge-work.md`, and `merge-review.md` each carry the milestone block of GRL-FR-KWPT.
2. **GRL-FR-QMTV** `maintainer.md` holds a work block and a review block. The turns of an attempt of `../core/AWK-assisted-work.md` carry `work.md` or `review.md`, then the block of their part. The task input of each such turn carries `maintenance` (AWK-FR-IOWZ).
3. **GRL-FR-YIJG** A prompt file's instruction text is its content with every authoring comment removed. The files carry comments naming the requirements they satisfy; an agent never sees them.
4. **GRL-FR-VYNX** One **pass** of a task run is a work turn followed by a review turn. The loop dispatches the work turn through `../core/GXD-graduation-execution.md`'s `agent_for`, and on a completed execution dispatches the review turn over what the working copy then holds. A branch update adds work turns to a pass, and a message of the author can add a work turn and a review turn to it (`../core/RBU-run-branch-update.md` RBU-FR-CMYD, RBU-FR-LCAZ).
5. **GRL-FR-ARPX** A run that is not a pull run takes at most the project's **pass budget** of passes, which is two where the project configures none (per `../core/PSS-project-settings-storage.md` PSS-FR-QBNE). A review that answers `ready` on any pass ends the loop. A review that answers `revise` starts the next pass while the budget holds one, and rests the run in `awaiting_author` carrying the findings where it does not.
   - *Why:* A loop that revises without a bound spends the author's time and tokens re-deciding work it has already been told about.
6. **GRL-FR-DXLU** `work.md` is the instruction every work turn carries, whole and unaltered, identical for every run and every project. The work turn of an OpenSpec run carries the work block of its phase after it (GRL-FR-FYKL, GRL-FR-EUSF, GRL-FR-CWSA). It names the captured prompt as the task and directs the agent to the repository's own instructions, contributor notes and skills for how work is done there. It carries the milestone block of GRL-FR-KWPT.
7. **GRL-FR-DAIB** Outside an OpenSpec run of any phase, the loop states no required deliverable. It does not ask for a specification, an implementation, a test, or a file in a named place, and it refuses no path the agent wrote.
   - *Why:* Every project shapes its own work through its own instructions, and a loop that imposed a shape would override the rule the project already states.
7. **GRL-FR-FYKL** A propose run's work turn carries `work.md` followed by the work block of `openspec-propose.md`, with the change name filled in. The block names the folder `openspec/changes/<name>/` as the deliverable, and tells the agent to take the instructions of each artifact from `openspec instructions <artifact> --change <name> --json`.
   - *Why:* The project chose OpenSpec, so the shape of the work is its rule; the CLI gives the shape of the project's own schema.
7. **GRL-FR-GWDB** The work block of `openspec-propose.md` and the work block of `openspec-rework.md` tell the agent to change no file outside the change folder and the check folder, and to run `openspec validate <name> --strict` before it reports. The apply block scopes its writes by GRL-FR-SZQK.
7. **GRL-FR-APHV** A propose run's review turn carries `review.md` followed by the review block of `openspec-propose.md`. The block tells the agent to judge the OpenSpec change against the prompt: whether its proposal, deltas, design, and OpenSpec tasks state what the prompt asks for, and nothing that it does not ask for.
7. **GRL-FR-BFPT** The review block tells the agent that a path changed outside the change folder and the check folder is a finding, and that `input.openspec_validation` is the validation of the tree it judges.
7. **GRL-FR-CDNI** Before each review turn of a propose run, the application runs `validate_change` on the review checkout (per `../core/OSM-openspec-mode.md` OSM-FR-APVF) and carries the result as `openspec_validation` in the task input. The review turn needs no CLI command for it (GRL-FR-RTNC).
7. **GRL-FR-HSZD** A propose review that answers `ready`, or that ends the loop as `ready` under GRL-FR-UQNV, while `openspec_validation` is not valid, is replaced with a `revise` verdict. That verdict holds one finding of severity `critical` that names the OpenSpec change, and the loop treats it as any `revise` verdict.
   - *Why:* An OpenSpec change that OpenSpec cannot validate cannot be applied or archived, so no reviewer may accept it.
7. **GRL-FR-KDYL** A validation or an apply-progress read that fails before a review, because OpenSpec mode is inactive, the CLI is not usable, or the read failed after its retry, dispatches no review turn. The run rests `blocked` with the code `openspec_validation_unavailable`, the read's code as its cause, and its diagnostics (per `../core/GRD-graduation.md` GRD-FR-UJII, `../core/OFP-openspec-failure-policy.md` OFP-FR-TBHX).
7. **GRL-FR-MXXA** Every turn of an OpenSpec run carries `openspec` in its task input, with its phase (`propose`, `apply`, or `rework`), the change name, and, for a rework run, the author's instruction as `instruction`. `graduation_input_version` stays `1`.
7. **GRL-FR-EUSF** An apply run's work turn carries `work.md` followed by the work block of `openspec-apply.md`, with the change name filled in. The block names the OpenSpec tasks of the change as the deliverable. It tells the agent to read them with `openspec instructions apply --change <name> --json`, to implement them in order, and to mark each one done in `tasks.md`.
7. **GRL-FR-SZQK** The apply work block tells the agent to change no file of the change folder other than `tasks.md`. Where the proposal, the deltas, the design, or the OpenSpec tasks are wrong, or cannot be built as they are written, it tells the agent to give a plan update (per `../core/OPU-openspec-plan-updates.md` OPU-FR-YBLE) and not to edit them.
7. **GRL-FR-OEFM** The apply work block tells the agent how to give a plan update: write each planning file it proposes, whole, at `.synthesis-plan/openspec/changes/<name>/<file>`, then answer `escalation_required` with `kind: "plan_update"`, its reason, and 0 to 8 questions. It says that a question not about the plan is an ordinary escalation.
7. **GRL-FR-NZMK** The apply review block tells the agent to give a finding `kind: "plan"` where the proposal, the deltas, the design, or the OpenSpec tasks are wrong or cannot be built as written, and `kind: "work"` otherwise (per `../core/OPU-openspec-plan-updates.md` OPU-FR-EPXL).
7. **GRL-FR-MRZL** The apply review block tells the agent that an open `plan` finding is resolved where the plan now says what its correction asked for, and where a decision of the author keeps the plan as it is. The apply work block tells the agent to give no second plan update for a finding that the author decided.
7. **GRL-FR-NWSC** An apply run's review turn carries `review.md` followed by the review block of `openspec-apply.md`. The block tells the agent to verify the work against the OpenSpec change for **completeness** (every OpenSpec task done and every delta requirement implemented), **correctness** (the code does what each requirement and scenario states), and **coherence** (the code follows the design).
7. **GRL-FR-YFGA** The apply review block maps the levels of a verification issue to finding severities: CRITICAL to `critical`, WARNING to `major`, and SUGGESTION to `minor`. It tells the agent that `input.openspec_apply_progress` and `input.openspec_validation` describe the tree it judges, and that it runs no check (GRL-FR-RTNC).
7. **GRL-FR-BHGJ** Before each review turn of an apply run, the application runs `apply_instructions` (per `../core/OSM-openspec-mode.md` OSM-FR-QLRW) and `validate_change` on the review checkout, and carries the results as `openspec_apply_progress` and `openspec_validation` in the task input. A read that cannot run rests the run by GRL-FR-KDYL.
7. **GRL-FR-EQDL** An apply review that answers `ready`, or that ends the loop as `ready` under GRL-FR-UQNV, is replaced with a `revise` verdict of one `critical` finding that names the cause where `openspec_apply_progress` holds an OpenSpec task that is not done, where `openspec_validation` is not valid, or where the change set changes a file of the change folder other than `tasks.md`.
7. **GRL-FR-CWSA** A rework run's work turn carries `work.md` followed by the work block of `openspec-rework.md`, and its review turn carries `review.md` followed by the review block of `openspec-rework.md`. The blocks state what the propose blocks state (GRL-FR-FYKL, GRL-FR-APHV, GRL-FR-BFPT), with the OpenSpec change as existing work to revise and `input.openspec.instruction` as the task.
7. **GRL-FR-HSNY** Before each review turn of a rework run, the application runs `validate_change` on the review checkout and carries the result as `openspec_validation`, on the terms of GRL-FR-CDNI. The gate of GRL-FR-HSZD and the rest of GRL-FR-KDYL apply to a rework run as to a propose run.
7. **GRL-FR-XNBQ** A rework review that answers `ready`, or that ends the loop as `ready` under GRL-FR-UQNV, is replaced with a `revise` verdict of one `critical` finding that names the cause where the change set changes a path outside the change folder and the check folder, or deletes a file of the change folder.
   - *Why:* The finish turns the change folder alone into a proposal (per `../core/OCR-openspec-change-runs.md` OCR-FR-ZNJT), so any other write would be lost and a deletion has no hunk.
8. **GRL-FR-OTRH** `review.md` is the instruction every review turn carries. The turn is dispatched into a **fresh agent session every time**, carrying no session of any earlier turn. A correction turn of GRL-FR-QKDC alone resumes the session of the review turn it corrects. `review.md` carries the milestone block of GRL-FR-KWPT.
9. **GRL-FR-YKRI** A review turn changes nothing. It stands in a **throwaway checkout** at `short_data_dir()/g/<run-id>/rv-<nonce>/`, detached at the run's base commit and holding the run's change set as uncommitted work. Git registers it as `<run-id>-rv-<nonce>` on the scratch branch `synthesis-work/review/<run-id>`. The checkout, its registration, and the scratch branch all go when the turn ends.
9. **GRL-FR-BIQX** Each review and `merge_review` turn draws a new `<nonce>` of 8 random lowercase hexadecimal digits for its checkout. A nonce whose directory or registration stands already is drawn again. So no turn stands in a path that an earlier turn of the run used.
   - *Why:* Docker Desktop can keep a deleted host path as "does not exist" for minutes after the path is made again, and every launch that mounts it fails.
9. **GRL-FR-PQLM** Before it makes a review checkout, and when the turn ends, the loop removes every review checkout of the run: each registration named `<run-id>-rv` or `<run-id>-rv-<nonce>`, and each directory `rv` or `rv-<nonce>` under the run home. A registration whose recorded path is not directly under the run home is pruned, and its directory stays.
9. **GRL-FR-LYXG** A review checkout that the loop cannot remove before a turn is logged as a warning. The loop makes the new checkout all the same.
9. **GRL-FR-XJJU** At the first read of a project's queue, the application removes the review checkouts of GRL-FR-PQLM for each run that no process drives and that is not in state `reviewing`.
9. **GRL-FR-QEUP** A correction turn of GRL-FR-QKDC within one dispatch stands in the checkout of the turn it corrects. A correction that is pending across Continue (GRL-FR-HWLD) stands in a new checkout. Where the vendor then does not honour the resume, GRL-FR-PTCE settles the first turn.
   - *Why:* A reviewer that shared the stream could change it, and that change could not be told apart from the work it judges.
10. **GRL-FR-CKBL** The review turn judges four things on every pass: whether what the prompt asked for is delivered, `hidden_paths` included; whether the check report of GRL-FR-XQMT shows that every check the project requires passed (GRL-FR-PNLQ); whether the work follows the project's conventions and test practice; and whether it introduces a security problem. The **delivery** decision is made against the work turn's own account as well as against the change set: `review.md` names the account among the material the turn is given, says it is the work turn's words rather than evidence, and requires what it claims to be checked against what the change set actually holds. An account that reports part of the prompt left undone is therefore read by the one turn whose decision it settles.
    - *Why:* Delivery is the decision that turns on what a reader knows. A turn that says it stopped early is the strongest evidence a review can have that delivery is incomplete, and it costs nothing to read — checked rather than believed, because the account is a claim and the working copy is what says whether it is true (GRL-FR-NVBZ), so an agent that under-reports its own work has no finding raised against work it actually did. A file an ignore rule hides is the same decision from the other side: it is absent from the change set, so no review reads it and no commit writes it, and only a reader tells a build directory from an authored module.
11. **GRL-FR-XNQU** The tree the review turn stands in is the tree a `ready` verdict commits. It is derived once, and both use that one derivation.
    - *Why:* Two derivations let a reviewer judge one tree while another lands, and nothing downstream can detect that.
12. **GRL-FR-VIAT** The review returns a `ReviewVerdict`: `verdict` of exactly `ready` or `revise`, a non-empty `rationale`, `findings`, which holds new findings alone, and `prior_findings` (GRL-FR-AXSN). A `ready` verdict carries no new finding. A `revise` verdict carries at least one new finding or at least one `unresolved` entry of `prior_findings`.
12. **GRL-FR-FZAB** When the loop accepts a review verdict, the application gives each new finding the ID `R<pass>.<n>`. `<pass>` is the pass of the review, and `<n>` is the next number that no finding of that pass has, in verdict order, from 1. A finding keeps its ID for the whole run, and no other finding of the run gets it.
   - *Why:* A run that continues from a plan rest is reviewed again in the same pass, so the position in one verdict is not unique.
12. **GRL-FR-ADGD** Each finding of a run has one status. A new finding of a `revise` verdict is `open`. A later review makes an open finding `resolved`, or keeps it `open` and adds 1 to its unresolved count. A verdict that ends the loop as `ready` under GRL-FR-UQNV makes its new and its unresolved findings `advisory`.
12. **GRL-FR-AXSN** The **open finding set** of a run is every finding with the status `open`, by pass and then by number. The task input of each `work`, `review`, `merge_work`, and `merge_review` turn carries it as `open_findings`. A verdict's `prior_findings` holds one `PriorCheck` for each entry of `open_findings`, in that order, and no other. An absent `prior_findings` is an empty list.
12. **GRL-FR-AKGT** A verdict whose `prior_findings` lacks an ID of `open_findings`, holds an ID that is not in it, holds one twice, or holds them in another order is refused with `prior_findings_mismatch`. So is an `unresolved` entry whose `note` is absent, blank, or longer than 1000 characters.
12. **GRL-FR-VLZG** A `ready` verdict with an `unresolved` entry of `prior_findings` is refused with `prior_unresolved_ready`. The application does not change it to `revise`. A verdict that GRL-FR-AKGT also refuses gets the refusal of GRL-FR-AKGT.
12. **GRL-FR-HXQP** A refusal of GRL-FR-AKGT or GRL-FR-VLZG is corrected on the terms of GRL-FR-QKDC, once for each review turn. Where no correction turn runs, or its answer has such a refusal too, the verdict counts as one the application cannot read (GRL-FR-TVXI). Nothing is recorded from a refused verdict.
12. **GRL-FR-OFRC** The correction turn of a `prior_findings_mismatch` carries `prior_findings_refusal`: the IDs of `open_findings` that the answer lacked, repeated, or gave with no valid note, the count of IDs that are not in `open_findings`, and whether the order was wrong. It holds no text of the agent.
12. **GRL-FR-PUSL** The application records the verdict, the statuses that its `prior_findings` give, and the IDs of its new findings in one write.
12. **GRL-FR-YRJE** A verdict that the application writes in place of the agent's (GRL-FR-HSZD, GRL-FR-EQDL, GRL-FR-XNBQ, GRL-FR-NDHW, GRL-FR-ZFMZ) keeps the `prior_findings` of the agent's verdict. Its own finding is a new finding.
12. **GRL-FR-FRNJ** A verdict carries an optional `summary`, the run summary: a `title` of one non-blank line and a non-blank Markdown `description` of the run's work. `review.md` asks for it with each verdict that can end the loop, and directs the agent to the repository's pull request template, skills, and agent instructions for its shape.
12. **GRL-FR-TKOD** The verdicts that can end the loop are `ready`, and a `revise` that meets the terms of GRL-FR-UQNV. The loop keeps the summary of the verdict that ends it. It discards the summary of a verdict that starts another turn.
12. **GRL-FR-ECES** The loop reads the verdict without the summary and then reads the summary on its own. A summary that is absent, blank in a field, or of another shape is dropped, and the verdict, its correction count, and the run's next step do not change.
12. **GRL-FR-BBYM** A verdict carries an optional `behaviors`: the behaviors that the task asks for, in the words of the agent, each `confirmed` or `not_clear`, with an optional `note`. `review.md` asks for them from any task. They are read on the terms of GRL-FR-ECES. No verdict, stage, or commit depends on them. The fallback description of `../core/RPR-run-pull-request.md` RPR-FR-VIKO uses them.
13. **GRL-FR-TVXI** A verdict the application cannot read is refused whole, and a further **review** turn is asked **once**, carrying the `review_result` correction of `refusals.md`. No work turn is composed. A second consecutive unreadable verdict rests the run `blocked` with the code `review_verdict_invalid`, and the author's Continue resets the count.
13. **GRL-FR-QKDC** A work, review, `merge_work`, `merge_review`, `pr_summary`, or drift turn that ends in `invalid_structured_output` with a correctable refusal and a reported session, on a vendor that resumes, is asked **once** more in that session and execution directory, carrying the `refusals.md` correction for that refusal. This **answer correction** does not settle the first turn.
   - *Why:* The agent finished its work and only the answer failed, so the run must not stop on a fault the agent can repair.
13. **GRL-FR-MZHT** The correctable refusals, each with its `refusals.md` section, are `not_found` (`answer_missing`), `malformed` and `protocol_version` (`answer_malformed`), `multiple_documents` (`answer_several`), `summary_empty` (`answer_summary_empty`), `exclusivity` (`answer_outcome_mismatch`), `escalation_shape` (`answer_escalation_shape`), `too_large` (`answer_too_large`), `prior_findings_mismatch` (`answer_prior_findings`), and `prior_unresolved_ready` (`answer_prior_unresolved`). No other refusal is correctable.
13. **GRL-FR-XSFA** An answer correction says that the work stands and that the turn changes no file and sends its answer again; a check correction lets the turn change files. Each states its rules, names no failed value, and holds no agent text. `work.md`, `review.md`, `merge-work.md` and `merge-review.md` tell a turn to act on `correction`, and the two work files on `check_correction`.
13. **GRL-FR-JVNB** A turn's answer is corrected at most once. A second refused answer rests the run on `unreadable_answer`, and that stop commits the work of both turns in one commit.
13. **GRL-FR-PTCE** No answer correction turn is dispatched where the run is cancelled, the local branch has moved, or no total time is left: the first turn then settles as it ended. Where the vendor does not honour the resume, the first turn also settles as it ended, and the answer of the correction turn is discarded.
13. **GRL-FR-HWLD** The loop saves the pending correction in the checkpoint's `answer_correction`, and clears it only when a correction turn has ended with an answer. Otherwise it stays, also after a launch error, a stop, or no dispatch, so the next turn of that part after Continue is the correction. A work turn that runs first drops a pending review correction.
13. **GRL-FR-NSEY** A correction turn counts as one turn of its part and is charged to the time limits. It changes neither the pass nor the pass history, and it does not raise the count of GRL-FR-TVXI.
14. **GRL-FR-UQNV** A `revise` verdict whose new findings and unresolved findings are two or fewer together, all of severity `minor`, ends the loop as `ready` does. The findings are recorded as advisory remarks and no further work turn is composed. This rule does not apply to a merge review (GRL-FR-MRVK), or to a verdict that holds a `plan` finding (per `../core/OPU-openspec-plan-updates.md` OPU-FR-FDCW).
15. **GRL-FR-GQAB** A `revise` verdict that starts another pass carries the open finding set that stands after it whole into the next work turn's instruction. The findings go in the order of that set, each with its ID, and an unresolved one with the reviewer's note.
16. **GRL-FR-NVBZ** The loop never treats an agent response envelope as evidence about the filesystem. It reads from the envelope the outcome the agent reported, the account of GRL-FR-DNKA, and the check record of GRL-FR-IJTT, and it reads what changed from the working copy. The account reaches the review as a **claim**, never as a finding of fact.
17. **GRL-FR-DNKA** A work turn's own **account** of what it did and did not do, its success summary, goes to the review that judges what it wrote, on every turn the check gate accepts (GRL-FR-XWNQ). The review turn is told that the account is there and whose words it is (GRL-FR-CKBL). No work turn is given an account, in any pass.
   - *Why:* The account describes the tree as its own turn left it, so the review checks it against the change set, and a later work turn would misread it as the tree in front of it.
18. **GRL-FR-VBCL** An `escalation_required` response ends the turn without a review, and a merge turn's escalation is handled on the same terms (GRL-FR-MWPQ). The run rests in `awaiting_author` carrying the agent's reason and its ordered questions. The answers go into the phase that asked: a work turn's answers into the next work turn, and a review turn's answers into a fresh review turn, with no work turn composed. Each answer also enters the run's decision ledger (GRL-FR-BNDD).
19. **GRL-FR-ISIL** A run handed back after an interruption dispatches its next turn with `purpose = "resume"`, carrying the persisted checkpoint. Resuming is the loop's ordinary path rather than a special one.
20. **GRL-FR-ZDKP** Cancellation reaches every turn through **one path**: the token `../tools/EAC-execute-agent-cli.md` EAC-FR-25 honours. Nothing is judged, and what the turn already wrote is left in the working copy. `../core/GRD-graduation.md` GRD-FR-SWOJ commits it, except for a run that was discarded (GRD-FR-EWTN).
20. **GRL-FR-WCZE** A loop whose token is cancelled dispatches no further turn and moves its run into no agent-work state. It checks the token before each dispatch and before each move into `working` or `reviewing`.
21. **GRL-FR-BRJO** The loop writes no file of the project, of the stream or of the task, and it creates no commit. What a turn wrote is committed by `../core/GRD-graduation.md` on the host, after the turn ends.
22. **GRL-FR-REPL** The pass budget, the stage time limit and the total time limit are **validated project settings** (per `../core/PSS-project-settings-storage.md` PSS-FR-QBNE, PSS-FR-HVSM, PSS-FR-RKTW). An unset one takes the default of two passes, three hours or five hours. A pull run's pass budget is the constant of GRL-FR-CZBT. The blocker and verdict-refusal bounds are constants of this module.
    - *Why:* No phase here reaches a model, so the shared provider-call deadline bounds nothing of this loop and is the conversation loop's alone.
22. **GRL-FR-NUDC** The loop does not read the shared execution timeout or the shared retry budget (`../core/PSS-project-settings-storage.md` PSS-FR-TQMV, PSS-FR-WPKS). A value of either that the project stores changes no graduation turn and no graduation run.
23. **GRL-FR-KWNP** The three settings are read **before every dispatch**, and the turn runs under the values read. A pull run turn reads the two time limits alone (GRL-FR-CZBT). The semantic rebase turn of `../core/GRB-graduation-rebase.md` reads the stage time limit alone. A run resumed after an interruption therefore uses the values active at each resumed dispatch rather than the values its earlier turns ran under.
    - *Why:* A value cached at the start of a run makes an author's correction take effect only for the next run, which is the run they were not waiting on.
24. **GRL-FR-XBUE** A run whose pass budget is spent rests in `awaiting_author` carrying the reason `pass_budget_exhausted`, the budget it spent, and the open finding set. The run keeps its queue and its project slot, the checkpoint is kept whole, and the author's Continue resets that budget alone and resumes without repeating a completed pass (per `../core/GRD-graduation.md` GRD-FR-CYIB). This requirement states the pass budget of a run that is not a pull run; GRL-FR-CZBT states a pull run's own.
24. **GRL-FR-EFTM** Each turn of a run is dispatched with an **effective timeout**: the smaller of the stage time limit and the run's **remaining total time**. The remaining total time is the total time limit less the used total time of `../core/GRD-graduation.md` GRD-FR-UTTX, and it is never below zero.
24. **GRL-FR-WZTE** A turn that reaches the stage time limit while the remaining total time is larger rests the run `interrupted` with `execution_timeout`. A turn that reaches its effective timeout while the remaining total time is not larger than the stage time limit is stopped at once. The run then rests in `awaiting_author` with the reason `total_time_limit`.
24. **GRL-FR-WOBK** A run whose remaining total time is zero before a dispatch, for example after the author lowered the total time limit, dispatches no turn and rests in `awaiting_author` with the reason `total_time_limit`.
24. **GRL-FR-JNMI** A run at rest on `total_time_limit` keeps its queue and its project slot, keeps its checkpoint whole, and carries the limit and the used total time. What its stopped turn wrote is committed as for any cancelled turn (per `../core/GRD-graduation.md` GRD-FR-SWOJ). A run stopped in its review resumes at the review.
24. **GRL-FR-SPRE** The author's Continue from `total_time_limit` resets the used total time alone and resumes without repeating a completed pass (per `../core/GRD-graduation.md` GRD-FR-SKLO). It does not reset the pass budget. Continue from `pass_budget_exhausted` does not reset the used total time.
24. **GRL-FR-NVGQ** An answer to an escalation that the backend accepts resets the used total time (per `../core/GRD-graduation.md` GRD-FR-UTTX) and clears any rest. The turn that takes the answers is dispatched under the whole total time limit. The answer does not reset the pass budget.
   - *Why:* a run that asks late in its total time would otherwise stop again almost at once after the author answers.
25. **GRL-FR-UVJP** Every phase emits through `../core/LGC-logging.md`'s internal API under the `ai` and `backend` domains together, correlated by the run id, so one run's whole loop reads back as one sequence. Neither the assembled request nor the exchange it grew into is persisted.
26. **GRL-FR-GIMN** Every requirement here is exercisable on a machine with no network, no provider credential and no container runtime, through the dispatch seam and the completion seam alone.
27. **GRL-FR-QZFB** A second consecutive blocker with the same code rests the run `awaiting_author` and keeps the blocker on the run. A blocker with a different code rests the run `blocked` and starts the count again. Continue from `blocked` keeps the count; Continue from `awaiting_author` starts it again.
    - *Why:* Continue from `blocked` is the retry the count counts, so a reset there would make the bound unreachable and leave the run continuing into the same fault for ever.

27. **GRL-FR-UNKD** A PR summary run has one turn of part `pr_summary` and turn kind `pr_maintenance`, dispatched through `../core/GXD-graduation-execution.md`'s `agent_for` with the result contract `pull_request_summary`. It has no review, no pass budget, and no escalation answer. It reads the two time limits alone, on the terms of a pull run turn (GRL-FR-KWNP).
27. **GRL-FR-ZZGO** The answer of a `pr_summary` turn is a `PullRequestSummary`: a `title` of one non-blank line and a non-blank Markdown `description`. An unreadable answer is corrected once (GRL-FR-QKDC). A second unreadable answer, a failure, or an escalation ends the turn without a result (per `../core/GRD-graduation.md` GRD-FR-SWHW).
27. **GRL-FR-TZKR** `pr-summary.md` directs the agent to the repository's pull request template, skills, and agent instructions for the title and the description, and states that the turn changes no file. In `diff` mode the task is the change from the merge base to the head tip. In `combine` mode the task is one description made from the run summaries the input holds.
27. **GRL-FR-SNHR** The task input of a `pr_summary` turn carries `pr_summary` with the mode, the head and the base, the pinned head tip and merge base, and, in `combine` mode, the captured run summaries in landing order. Its `task_name`, `prompt`, and `stream_name` are empty.
27. **GRL-FR-VCTL** A drift run (per `../core/GRD-graduation.md` GRD-FR-VVZH) has turns of the parts `drift_scope`, `drift_compare`, and `drift_confirm`, in the order of `../core/DRF-drift-checks.md`. Each one has the turn kind `drift_check`, a new session, no review, no pass budget, and no escalation. It reads the two time limits alone.
27. **GRL-FR-ZWOV** A `drift_scope` turn answers a `DriftScope`, and the other two a `DriftFindings` (per `../tools/EAC-execute-agent-cli.md` EAC-FR-FVMZ). A check of `../core/DRF-drift-checks.md` that refuses the answer gives one answer correction (GRL-FR-QKDC) with the `refusals.md` section `drift_answer`, where the turn had none and reported a session.
27. **GRL-FR-TQEM** A drift turn whose refused answer gets no correction in its session, because the agent reported none or did not honour it, is dispatched once more in a new session with its whole input and the section `drift_repeat`. The input of each such turn names each problem in `drift.problems`. A usable part of the first answer counts where the second turn gives none.
27. **GRL-FR-NJRS** The task input of a drift turn carries `drift`: the request, the features of the HLD with their file and line, the specifications with their features, the open plan items, the earlier differences, the part, the count of differences that are left, for `drift_confirm`, the differences to test, and, on a turn that answers again, the problems. Its `task_name`, `prompt`, and `stream_name` are empty.
27. **GRL-FR-CUCL** The three prompts say that the turn changes no file, that a difference needs a quote of each side that speaks, that a difference of detail alone is no difference, that a general sentence which is false for a case that exists is one, that a name which only the code knows is none, that planned work is no difference and is counted, that each difference has a side of the code or of a test, that a missing test is a suggestion and when it matters, that the request decides what the check looks for, that the agent can use sub-agents of its own, when a difference is `minor`, and that each statement and each consequence is one plain sentence for a reader who does not read code.
28. **GRL-FR-MWPQ** One **merge pass** is a `merge_work` turn followed by a fresh `merge_review` turn. The loop dispatches each through `../core/GXD-graduation-execution.md`'s `agent_for` with turn kinds `merge_work` and `merge_review`, and dispatches the review turn on a completed work turn over what the merge worktree then holds. A `ready` merge review ends the loop and hands the run to the apply of `../core/GRD-graduation.md` GRD-FR-AQNW. A `revise` merge review starts the next merge pass while the budget holds one (GRL-FR-CZBT). A merge turn that escalates ends the turn without a review, and the answers go into the phase that asked (GRL-FR-VBCL). A pull run composes no `work` turn, no `review` turn and no `semantic_rebase` turn. The rules of GRL-FR-VIAT, GRL-FR-TVXI, GRL-FR-GQAB, GRL-FR-NVBZ, GRL-FR-ZDKP and GRL-FR-BRJO hold for merge turns, with the merge review as the review turn and the merge work turn as the work turn.
29. **GRL-FR-SLQF** `merge-work.md` is the instruction every `merge_work` turn carries, whole and unaltered, identical for every pull run and every project. It names the unresolved paths and the conflicts of the task's `merge` context as the task, directs the agent to read both pinned branch versions and the repository's own instructions and specifications, and permits the agent to change any other path that the reconciliation of the merge needs. It requires that no conflict marker stand in a resolved path. It states that the review findings of the earlier pass arrive in the task's `loop_instruction`. It carries the milestone block of GRL-FR-KWPT.
29. **GRL-FR-TUOJ** `merge-work.md` tells the agent that `input.merge.restart`, where the input carries it, means that a branch moved and the merge continues on the current tips. It says that the working copy already holds the earlier work, that each path of `redo_paths` is done again, and that the agent reads the commits between the old and the new tips.
30. **GRL-FR-MRVK** `merge-review.md` is the instruction every `merge_review` turn carries. The turn is dispatched into a **fresh agent session every time**, a correction turn of GRL-FR-QKDC excepted, and stands in a throwaway review checkout (per GRL-FR-YKRI) derived from the merge worktree, with the merge snapshot commit as its base commit. The merge review judges the final result against both pinned branch versions and against the repository's specifications, for every path in `changed_paths` of the merge context, Git-clean paths included, and for every path in `reconciled_paths`. It runs no check command (GRL-FR-RTNC) and changes nothing. It answers `ready` only when its merge-intent checks and its specification checks pass and the check report of the `merge_work` turn shows that every required check passed (GRL-FR-PNLQ). It answers `revise`, with actionable findings, otherwise. The advisory-minor rule of GRL-FR-UQNV does not apply to it: every `revise` verdict of a merge review starts another merge pass or rests the run for the author. It carries the milestone block of GRL-FR-KWPT.
31. **GRL-FR-CZBT** A pull run has its own pass budget of **2** passes. The budget is a constant of this module and is not read from the project's settings. A merge review that answers `revise` when the budget is spent rests the run in `awaiting_author` carrying the reason `pass_budget_exhausted`, the budget it spent, and the open finding set, and keeps its queue and the project slot (per `../core/GRD-graduation.md` GRD-FR-BNTC). `continue_graduation_run` adds 2 passes, keeps the merge worktree and the merge snapshot, and resumes without repeating a completed pass (per `../core/GRD-graduation.md` GRD-FR-CYIB and `../core/GXD-graduation-execution.md` GXD-FR-BQLN). Each turn of a pull run is bounded by the project's stage time limit and total time limit, read before every dispatch (GRL-FR-KWNP, GRL-FR-EFTM), and a pull run rests on `total_time_limit` on the terms of every run (GRL-FR-WZTE). A merge restart opens a new window of 2 passes (per `../core/GRD-graduation.md` GRD-FR-VVFL).
32. **GRL-FR-NDHW** A `ready` merge review whose merge worktree still holds a conflict marker in a path Git could not merge is not applied. The application replaces the verdict with a `revise` verdict that holds one finding of severity `critical`, which names that path, and the loop treats it as any `revise` verdict of a merge review (GRL-FR-MRVK).
32. **GRL-FR-ZDNL** Before each `merge_review` turn of a pull run whose merge data holds `openspecGate: true` (per `../core/OFP-openspec-failure-policy.md` OFP-FR-AQDH), the application runs `validate_project` with the scope `specs` on the review checkout (per `../core/OSM-openspec-mode.md` OSM-FR-BXIF) and carries the result as `openspec_specs_validation` in the task input. Another pull run carries none.
32. **GRL-FR-ZXOE** `merge-review.md` tells the agent that `input.openspec_specs_validation`, where the input carries it, is the strict validation of the OpenSpec specifications of the tree it judges, and that a specification that is not valid is a finding.
32. **GRL-FR-ZFMZ** A `ready` merge review while `openspec_specs_validation` is not valid is not applied. The application replaces the verdict with a `revise` verdict of one `critical` finding that names the first capability that is not valid, and the loop treats it as any `revise` verdict of a merge review (GRL-FR-MRVK).
    - *Why:* A pull can join two edits of one capability into a specification that OpenSpec refuses.
32. **GRL-FR-AGOA** A specs validation of GRL-FR-ZDNL that fails, because OpenSpec mode is inactive, the CLI is not usable, or the read failed after its retry, dispatches no review turn. The run rests `blocked` with the code `openspec_validation_unavailable` and the read's code as its cause (per `../core/GRD-graduation.md` GRD-FR-UJII).
33. **GRL-FR-TXEB** Every turn of a pull run carries the `merge` context of `MergeTaskContext` in its task input, and its `part` is `merge_work` or `merge_review`. The context holds the source ref as `stream_branch`, the local branch as `base_branch`, the pinned tips, the merge base, the snapshot commit, the changed paths, the unresolved paths and the conflicts of the run's merge data, each conflict with its ID (GRL-FR-TDYL), and, after a merge restart, `restart` with the old tips and the redo paths of the latest restart (per `../core/GRD-graduation.md` GRD-FR-SQXC). A `merge_review` turn's context also holds `reconciled_paths`, the paths that the work turns changed beyond the unresolved paths. `graduation_input_version` stays `1`. The `task_name` of a pull run's task is empty, and its `prompt` is the one-sentence statement of the pull.
33. **GRL-FR-TDYL** The conflict at position `<n>` of a pull run's `conflicts`, from 1, has the **conflict ID** `C<n>`. The conflicts change at a merge restart alone, so the ID stands for the same path in every turn between two restarts.
33. **GRL-FR-UNRG** `merge-work.md` tells the agent that every conflict of `input.merge.conflicts` is in the `addresses` of at least one item of its milestones, by its conflict ID.
35. **GRL-FR-BNDD** Every turn of every kind carries the run's decision ledger as `decisions` (per `../core/GXD-graduation-execution.md` GXD-FR-NWSL). The instruction of each kind (`work.md`, `review.md`, `merge-work.md`, `merge-review.md` and `rebase.md`) says that these decisions are binding. The agent must not contradict a recorded decision and must not ask the author again about one. The application does not refuse an escalation that repeats a question.
36. **GRL-FR-VHIS** The instruction of a work turn (`work.md`, `merge-work.md`) says that the findings in `input.review_history` come from earlier passes and are settled. They are context: the agent must not redo a fix and must not undo it. A review turn gets no review history. It gets the open findings, and it judges the working copy as it is.
36. **GRL-FR-OXDW** `review.md` and `merge-review.md` tell the agent to look at each finding of `input.open_findings` in the working copy and to answer it in `prior_findings`. An open finding that is still wrong is `unresolved` with a note, and never a new finding. A problem of a new kind is a new finding. They say that a new finding carries no ID.
37. **GRL-FR-RHST** The loop appends the new findings of every `revise` verdict to the run's review history (per `../core/GXD-graduation-execution.md` GXD-FR-WRVH), in the order the review returned them, each with its ID and the pass of its review. A merge review adds its findings on the same terms, and so does the `revise` verdict of GRL-FR-NDHW.
38. **GRL-FR-RTNC** A `review` or `merge_review` turn runs no check command: no test, build, lint, type check, specification check, or dependency install. `review.md` and `merge-review.md` say this. It is an instruction only, and the application does not inspect or refuse the commands the agent runs.
   - *Why:* The work turn already ran every check, and a review checkout has no build cache, so each check in a review costs a cold build and repeats a result the report holds.
39. **GRL-FR-NTFD** A check report that is `missing`, lacks a check the project requires, records a failed, timed-out, or skipped check that no author decision permits (GRL-FR-HLNB), or disagrees with its logs is a finding of a `review` or `merge_review` turn. A test that is absent is not a finding by itself: the review judges test coverage by reading the change set.
40. **GRL-FR-XQMT** The **check folder** is `.synthesis-checks/` at the root of the working copy a `work` or `merge_work` turn stands in. It holds the **check report** `report.md` and the directory `logs/`. The check folder is not a file of the project.
41. **GRL-FR-LXWU** Before the first turn of a run, the application makes sure that the repository's `info/exclude` file holds the line `/.synthesis-checks/`. It adds the line where the file does not hold it, and it adds no second copy. It writes no `.gitignore` and no tracked file.
   - *Why:* `info/exclude` is never committed or pushed, so no step has to remove it before a push.
42. **GRL-FR-DCKG** The change set, `hidden_paths`, and every commit a run makes leave out the check folder, also where the line of GRL-FR-LXWU is absent.
43. **GRL-FR-KYYW** Before it dispatches a `work` or `merge_work` turn that starts a gate episode, the application keeps the check folder where the checkpoint holds check trees (GRL-FR-ICGH), the folder holds a check report, and each check tree can be compared with the working copy. In every other case it removes the check folder and the check trees, so the folder holds no result of an unknown state. It keeps the folder before a turn that carries `correction` or `check_correction`, which continues the record of the turn before it.
   - *Why:* A full run of the checks is most of the time of a turn. A turn that takes an answer of the author, or one that corrects only a document, repeats checks whose result cannot change.
43. **GRL-FR-ICGH** The **check trees** say on which Git tree of the working copy each check last ran. When a `work` or `merge_work` turn completes, the application sets the check tree of each finished check that the answer reports and does not mark as carried (GRL-FR-NWIV) to the working copy as the turn left it. The trees of all other checks stay. Where the checkpoint holds no check trees and the turn ends in a recorded escalation, one check tree stands for every check of the record. Every other answer that reports no check, a failure and an answer with no valid record included, an answer of a plan correction turn, and a turn that does not complete change no check tree.
   - *Why:* One tree for the whole record would present a check that ran before an edit as one that ran on the newer files.
43. **GRL-FR-DWRG** A `work` or `merge_work` turn whose check folder is kept carries `earlier_checks`, where the checkpoint holds check trees. It is a list: one entry for each check tree, with the names of its checks, the paths that differ between that tree and the working copy, at most 200, and how many more there are. An entry with no name stands for every check that no other entry names. An escalate correction turn, a plan update correction turn and a plan correction turn do not carry it.
43. **GRL-FR-NWIV** `work.md` and `merge-work.md` tell the agent when an entry of a kept check report counts for its turn, as a **carried check**: the check finished with exit status 0, or a decision of `input.decisions` lets it fail; and either no file changed since it ran, or the project's own instructions do not require that check for the files that changed. The files that changed are those that `earlier_checks` gives for the check and those the turn edits. Where `earlier_checks` leaves paths out, the entry does not count. The agent runs every other required check again. It marks a carried check in the check report and sets `carried` in its `CheckRecord`, also where the turn before a check correction ran the check.
43. **GRL-FR-XWOU** Where a gate episode started with a check folder that the application kept, the turn after Continue from `checks_not_passed` included, and an accepted answer of that episode reports a check that is not carried while the check report is the same as before the episode, the application removes the check folder before the review.
   - *Why:* The turn says that it ran a check and recorded nothing, so the report holds only results of an earlier turn, and the review must not read them as the results of this one.
43. **GRL-FR-SQWB** `work.md` and `merge-work.md` tell the agent that, where it edits a file after a check ran, it runs that check again or removes its entry, also before an escalation.
44. **GRL-FR-AMQE** Before it dispatches a `review` or `merge_review` turn, the application copies the check folder of the working copy into the same path of the review checkout (GRL-FR-YKRI). Where the working copy has no check folder, the review checkout has none.
45. **GRL-FR-FESZ** The task input of a `review` or `merge_review` turn carries `checks`: the path `.synthesis-checks/report.md` where the review checkout holds that file, and the value `missing` where it does not. No other turn carries `checks`.
46. **GRL-FR-VDCP** `work.md` and `merge-work.md` tell the agent to run narrow checks while it works, and the project's full checks once after its last edit, each as a command of its own. They name the kinds: the build, the tests, the type check, the linter and the specification check. The output of each goes to `.synthesis-checks/logs/<name>.log`.
46. **GRL-FR-GLWY** Both files tell the agent to run a full check with `set -o pipefail`, with no other command after it in the same call, and with no pipe to a command that stops its input early, such as `head`. The exit status that the tool reports is then the exit status of the check.
    - *Why:* A pipe otherwise reports the status of its last command, so a failed check shows as a success.
46. **GRL-FR-TYCS** Both files tell the agent to give each shell command a short description, where its tool takes one.
46. **GRL-FR-CNMP** As soon as a full check ends, the agent adds its entry to `.synthesis-checks/report.md`: command, exit status, start and end time, and summary line. The entry of a check that did not end records it as not finished, with its start time.
   - *Why:* a turn that stops before its last check still leaves the entry of every check that ended, so the review can name the one check that is missing.
47. **GRL-FR-MQFB** `work.md` and `merge-work.md` tell the agent to run a long command in the foreground with the longest timeout its tool allows, and never to wait for a background job with a sleep or poll loop. They say that the turn ends at the answer, and that nothing reports the end of a background job after it.
   - *Why:* a job that still runs at the answer stops with the turn, so its result is lost and the review finds no record of it.
47. **GRL-FR-ZHHX** The agent does not wait for a command that its tool moved to the background. It stops that command, records its check as not finished (GRL-FR-CNMP), and names that check in its account.
48. **GRL-FR-PNLQ** `review.md` and `merge-review.md` tell the agent to read the check report named by `input.checks` and its logs, and to verify that the report names every check the project's own instructions require for the change set, that each exit status is zero or is waived by the author decision its entry names, and that each summary line agrees with its log.
48. **GRL-FR-OAXY** `review.md` and `merge-review.md` tell the agent that a check run with a change to the environment that the project does not define, such as a compiler or linker flag, a library path or a library from outside the image, is not a run of that check. The review judges the report as one that lacks that check (GRL-FR-NTFD).
49. **GRL-FR-LKLE** No instruction file names a command of one project, such as a task name or a test runner. Each turn finds the project's checks in the project's own instructions.
50. **GRL-FR-QEOT** `review.md` and `merge-review.md` tell the agent that a correction about a check asks for that check to run in the foreground, and never asks the work turn to wait for a background job.
50. **GRL-FR-IJTT** Every `work` and `merge_work` turn is dispatched with the result contract `work_result`. Its success answer carries a `WorkResult`: `checks`, one `CheckRecord` for each full check the turn ran, with `name`, `command`, `finished`, `exit_status`, an optional `waived_by` and an optional `carried`; and `no_checks_reason`, the reason where the project requires no check.
50. **GRL-FR-JGBX** `work.md` and `merge-work.md` tell the agent that a turn ends with every check the project requires passed, or with an escalation to the author, and that a cause outside the change, such as the environment, is no exception. A turn that cannot finish answers `escalation_required`. A success lists each full check in `result.checks` as the check report records it.
50. **GRL-FR-SBWE** `work.md` and `merge-work.md` tell the agent that its environment holds every tool, library and service that the work needs. Where a required build or check cannot run because one of them is missing, broken or of the wrong version, the turn answers `escalation_required`. It names the check, the error that its log reports, and what is missing.
   - *Why:* A check that passes on a patched toolchain is not a check of the project, and the author corrects the environment faster than an agent works around it.
50. **GRL-FR-JRHK** `work.md` and `merge-work.md` tell the agent never to change its environment to get past such a fault. The agent installs, downloads, unpacks or compiles no tool, library or package outside the project's own dependency manager. It sets no compiler, linker or loader flag or variable that the project does not define, and edits no build configuration for that purpose.
50. **GRL-FR-DTIX** `work.md` and `merge-work.md` tell the agent that each turn uses the environment as it is. The agent uses no change to the environment that an earlier turn or session made, and ignores such a step in its earlier conversation. A turn that takes an answer about the environment first runs the failed check again as the project defines it.
   - *Why:* A turn that takes answers resumes the session that asked, so the agent remembers its earlier workaround after the author has corrected the environment.
50. **GRL-FR-BKOX** The `checks_not_passing` text of `refusals.md` tells the turn that it changes its environment for no check (GRL-FR-JRHK), and that a check it cannot make pass in its environment as it is goes to the author.
50. **GRL-FR-CPXI** The **check gate** refuses the success answer of a `work` or `merge_work` turn with the first cause that applies: `record_missing` where `result` is not a valid `WorkResult`, or holds no check and no non-blank `no_checks_reason`; `checks_unfinished` where a check is not finished; `checks_red` where a check has an exit status other than 0 and no valid `waived_by`.
   - *Why:* Only the author can accept work whose checks did not pass, so no fault outside the change, such as the environment, lets a turn report success over a red check.
50. **GRL-FR-TYRV** The check gate refuses a `failure` answer of a `work` or `merge_work` turn with the cause `work_failed`. Such a turn goes to no review.
   - *Why:* A work turn that cannot finish asks the author through an escalation, and a failure that went to review would end a pass on work that nobody can accept.
50. **GRL-FR-XWNQ** The check gate reads the answer of every completed `work` and `merge_work` turn, on every vendor. It never refuses an `escalation_required` answer whose escalation is recorded, and it refuses one whose escalation is not recorded with the cause `record_missing`. It reads the record as the agent's claim and runs no check. An accepted success goes to the review turn.
50. **GRL-FR-HLNB** `waived_by` is the 1-based position of an entry in the turn's input `decisions`. The check gate accepts a red check that carries `waived_by` only where that entry exists. The review judges whether the author's answer in that entry permits the check to fail (GRL-FR-NTFD).
50. **GRL-FR-MBQB** The check gate reads a check with `carried` true as not finished where the checkpoint held no check trees when the answer came. Every other rule of the gate applies to a carried check as to a check that ran, so a red check without a valid `waived_by` is never carried.
50. **GRL-FR-ZTQI** A `review` or `merge_review` turn carries `reported_checks`, the checks of the accepted answer: `ran`, the names of the checks that the turn ran, and `carried`, for each carried check its name and the paths that differ between its check tree and the working copy, in the bounds of GRL-FR-DWRG. The paths are read when the review is dispatched, so an edit made while the run rested is among them. A carried check that has no check tree of its own gets the paths of the tree that stands for every check, or of all check trees together where there is none.
50. **GRL-FR-SMZQ** `review.md` and `merge-review.md` say that a carried check with no changed path is a check that ran on this change. Where a carried check has changed paths, and the project requires that check for one of them, it is a finding. An entry of the check report for a check that `reported_checks` does not name is from an earlier turn, and the review judges the report as one that lacks that check (GRL-FR-NTFD).
50. **GRL-FR-WRHT** `work.md` and `merge-work.md` tell the agent to set `waived_by` only to cite a decision of `input.decisions` in which the author lets that check fail, and to name the same position in the entry of that check in the check report.
50. **GRL-FR-CHDT** Where the check gate refuses an answer, the loop dispatches one **check correction** turn of the same part. It carries `check_correction`, the fixed `refusals.md` text of the cause: `checks_not_passing` for `checks_unfinished` and `checks_red`, `checks_record_missing` for `record_missing`, and `work_failed` for `work_failed`. The turn may change files.
50. **GRL-FR-SMQK** A check correction turn resumes the session that the refused turn reported, in the same working copy. Where no session was reported, or the vendor does not resume, it runs as a fresh turn in that working copy. Its effective timeout is read before its dispatch (GRL-FR-EFTM).
50. **GRL-FR-ZOBN** A resumed `work` turn that reports `resume_unavailable` runs once more as a fresh turn only when the executor created no container for it (per `../tools/EAC-execute-agent-cli.md` EAC-FR-IGXZ). A turn that the vendor ran as a fresh session (EAC-FR-30) is settled on its own answer, and the loop dispatches no second turn for it.
    - *Why:* The fresh session got the same input as a second turn would, and a second turn charges the limits again on top of the edits of the first.
50. **GRL-FR-IPNO** A task input carries `check_correction` only on the part `work` or `merge_work`, and never beside `correction`. An input that breaks this rule is invalid before dispatch.
50. **GRL-FR-LAVF** The loop dispatches at most one check correction in each **gate episode**. An episode starts with each `work` or `merge_work` turn that the gate did not ask for: the first work turn of a pass, the turn that takes escalation answers or the decisions of a plan update, and the turn that Continue from `checks_not_passed` dispatches (GRL-FR-FGWT).
50. **GRL-FR-SUBP** Where the check gate refuses the answer of the check correction, the loop dispatches one **escalate correction** turn of the same part, on the session terms of GRL-FR-SMQK. It carries the `checks_escalate` text of `refusals.md` as `correction`: the turn changes no file, may not report success, and answers `escalation_required` with its questions for the author.
50. **GRL-FR-BOHV** A check correction turn and an escalate correction turn each add one to `work_turns` and are charged to the time limits. Neither changes the pass or the pass history, and neither counts against the bound of GRL-FR-JVNB.
50. **GRL-FR-FGWT** An escalate correction turn whose answer is not a recorded escalation, a green success included, rests the run in `awaiting_author` with the reason `checks_not_passed`, the cause of the last refusal, and each check of the last record that did not pass (per `../core/GRD-graduation.md` GRD-FR-PYJN). No review runs, and nothing is committed.
50. **GRL-FR-RXJF** An apply run's plan update and plan findings follow `../core/OPU-openspec-plan-updates.md`. A plan update rests the run by OPU-FR-RMZN in place of GRL-FR-VBCL, and the check gate does not read it (OPU-FR-MBIY). A verdict that holds a `plan` finding is routed by OPU-FR-FDCW in place of GRL-FR-ARPX and GRL-FR-GQAB.
50. **GRL-FR-QSMY** `refusals.md` holds the `plan_update_invalid` and `plan_correction` texts (per `../core/OPU-openspec-plan-updates.md` OPU-FR-XSRD, OPU-FR-DTYE). Each tells the turn to change no file outside `.synthesis-plan/` and to answer a plan update. `plan_correction` names `loop_instruction` as the plan findings; `plan_update_invalid` states the rules of OPU-FR-XLVF.
50. **GRL-FR-BVTS** The loop saves `check_gate` in the checkpoint, with the cause, the next step (`correct` or `escalate`) and the session to resume, before it dispatches that step. Continue after a pause, a shutdown or an interruption dispatches the saved step. Where no total time is left, the run rests on `total_time_limit` and keeps `check_gate`.
50. **GRL-FR-LNIZ** The loop clears `check_gate` when the check gate accepts an answer, when the backend accepts the answers to an escalation, and when Continue from `checks_not_passed` dispatches its turn. An escalation raised while the checkpoint holds `check_gate` goes to the author whole (per `../tools/ESU-escalate-to-user-tool.md` ESU-FR-18).
34. **GRL-FR-OPRK** A model downgrade is checked only on a call of this loop to an AI API provider through the completion seam. Such a call compares the two ids as `../core/AGC-agent-conversations.md` AGC-FR-BXOS says, and the run emits `"model downgrade detected"` once for each pair, with `source` `graduation` and the run id. A turn of an agentic CLI is not checked.
50. **GRL-FR-KWPT** `work.md`, `review.md`, `merge-work.md`, and `merge-review.md` each carry one **milestone block**. It tells the agent to call `update_milestones` (per `../tools/MLT-milestone-tool.md`) as soon as a first short look at the task gives it a plan, and to give the whole list with the status of each milestone in every call.
50. **GRL-FR-LCBJ** The milestone block tells the agent to call `update_milestones` each time a milestone starts or ends and each time the plan changes, with a `now` line that says what it does at that moment. The list that the author sees must be true at every moment, and it is never written at the end for work done before.
50. **GRL-FR-PCRD** The milestone block tells the agent that, in a call that continues a turn, it calls `read_milestones` first and continues that list. Work that is already done stays done.
50. **GRL-FR-BZMH** The milestone block asks for high-level milestones that name the parts of this task, not generic steps, as many as the task needs. It says that the agent can add, remove, rename, split, or skip milestones at any time, and that a skipped milestone has the status `skipped`.
50. **GRL-FR-KKOU** The milestone block tells the agent to give a milestone items where it has steps that it can name, and never one item that repeats the milestone. It tells the agent to say why in `plan_change` when it changes the outline.
50. **GRL-FR-PNNV** The milestone block of `work.md` and `merge-work.md` tells the agent that every finding of `input.open_findings` is in the `addresses` of at least one item, and that one item can address several findings. The tool does not check this.
50. **GRL-FR-VVOS** The milestone block of `review.md` and `merge-review.md` tells the agent that, where `input.open_findings` is not empty, its first milestone is `Re-check the open findings`. It has one item for each open finding, in order, whose `addresses` holds that one ID, and which is `done` when the agent has decided on it. More than 12 open findings take more milestones of that name.
50. **GRL-FR-DJPE** The milestone block names the two tools of `../tools/MLT-milestone-tool.md`, their statuses, and the limits of MLT-FR-VJPU and MLT-FR-MHVS. Its one example is an `update_milestones` call with three milestones, one of them with three items, one item with `addresses`, a `now` line, and a `plan_change`.
51. **GRL-FR-NDRY** The milestone block names no deliverable (GRL-FR-DAIB). It says that the author depends on the list to see progress. It says that the list is for display only, and that it changes no state, no stage, and no verdict. A refused call is corrected and made again.
51. **GRL-FR-MRYO** The milestone block tells the agent that only it calls the milestone tools, and that its subagents do not. It says that the milestone reminder comes from the Synthesis application (per `../tools/EAC-execute-agent-cli.md` EAC-FR-WBIF) and that the agent follows it.
51. **GRL-FR-KRTI** The milestone block tells the agent that, where the milestone tools are not in its tool set, it does its work without them and reports no milestones in its text.
51. **GRL-FR-QQRS** `work.md`, `review.md`, `merge-work.md`, and `merge-review.md` each carry one **author block** after the milestone block. It tells the agent that, where the tool `escalate_to_user` of the server `synthesis` is in its tool set, it asks the author through that tool and not through `escalation_required`, and that it asks once, with every question it is stuck on.
51. **GRL-FR-SCQQ** The author block tells the agent to continue its work with the answers of an `answered: true` call, and to end its turn at once as the `next` text says after an `answered: false` call (per `../tools/ESU-escalate-to-user-tool.md` ESU-FR-HWKC). It says to ask only what the task, the repository, and the decisions do not settle.
51. **GRL-FR-APTJ** The author block tells the agent that `read_decisions` (per `../tools/RDC-read-decisions-tool.md`) returns the author's answers of this run, and that it reads them before it asks a question that an earlier answer can settle. Where the author tools are not in its tool set, the block says to escalate as the response contract says.
51. **GRL-FR-HNBX** The author block tells the agent that `notify_author` (per `../tools/NAT-notify-author-tool.md`) tells the author what they must know and is no question, and that `propose_follow_up` (per `../tools/PFU-propose-follow-up-tool.md`) proposes work out of the scope of the task, which the agent does not do in its turn. It says that neither call waits, and that progress goes into the milestones.
51. **GRL-FR-BTOY** The author block tells the agent that each answer of a `synthesis` tool carries `author_messages_waiting`, and that where it is more than 0 the agent calls `read_author_messages` (per `../tools/RAM-read-author-messages-tool.md`) before it continues. It says that a message from the author can change the task. In `work.md` and `merge-work.md` it also says that a message from the Maintainer is advice, changes no scope, and is no decision of the author (per `../core/RST-run-steering.md` RST-FR-GQSE).
51. **GRL-FR-NBEC** The author block tells the agent that, where the pull request tools of `../tools/PRT-pull-request-tools.md` are in its tool set, it reads and answers a pull request through them. It says that the application opens the pull request when the run is complete, and that the agent creates one only where the task or the author asks for it.
52. **GRL-FR-LCSB** An answer correction turn (GRL-FR-QKDC), an escalate correction turn (GRL-FR-SUBP), a plan update correction turn, and a plan correction turn (per `../core/OPU-openspec-plan-updates.md` OPU-FR-XSRD, OPU-FR-DTYE) carry their instruction without the milestone block and the author block, and `refusals.md` carries neither. A check correction turn carries the block. `rebase.md` and `pr-summary.md` carry no block, so a `semantic_rebase` turn and a `pr_maintenance` turn announce no milestones.

## Contract surface

### The phases
```text
1  work     execution agent   work.md     → WorkResult | escalation (GRL-FR-IJTT)
2  review   execution agent   review.md   → ReviewVerdict | escalation
```

A pull run holds two further phases in its own pass (GRL-FR-MWPQ):

```text
1  merge_work     execution agent   merge-work.md     → a resolved merge worktree; WorkResult | escalation
2  merge_review   execution agent   merge-review.md   → ReviewVerdict | escalation
```

A PR summary run holds one phase and no pass (GRL-FR-UNKD):

```text
1  pr_summary     execution agent   pr-summary.md     → PullRequestSummary
```

A drift run holds one scope phase, and then two phases for each part (GRL-FR-VCTL):

```text
1  drift_scope     execution agent   drift-scope.md     → DriftScope
2  drift_compare   execution agent   drift-compare.md   → DriftFindings
3  drift_confirm   execution agent   drift-confirm.md   → DriftFindings, where the compare turn gave one
```

The answer of a `work` or `merge_work` turn passes the check gate before any review (GRL-FR-CPXI):

```text
answer ─ accepted, or escalation ──────────────────────→ review, or awaiting_author
       └ refused → check correction ─ accepted ─────────→ review
                                     └ refused → escalate correction ─ escalation → awaiting_author
                                                                      └ other ─────→ awaiting_author, checks_not_passed
```

A turn exists outside both passes, at stream update alone: the **semantic rebase** turn under `rebase.md`, dispatched by `../core/GRB-graduation-rebase.md` for a conflict Git cannot settle.

### The task input
Every turn carries a `GraduationTaskInput`, strictly composed here and strictly validated before dispatch:

```
GraduationTaskInput {
  graduation_input_version,   // the integer 1
  run_id,
  purpose,                    // "generate" | "revise" | "resume" | "escalation_answer"
  task_name,
  prompt, prompt_checksum,    // the captured prompt, whole
  stream_name,
  pass,                       // 1 .. the pass limit of the run's budget window
  part,                       // "work" | "review" | "semantic_merge"
                              //   | "merge_work" | "merge_review" | "pr_summary"
                              //   | "drift_scope" | "drift_compare" | "drift_confirm"
  loop_instruction?,          // the review findings a revise pass carries; the plan findings of a
                              //   plan correction turn (OPU-FR-DTYE)
  open_findings,              // work, review, merge_work and merge_review turns (GRL-FR-AXSN): the open
                              //   finding set, [OpenFinding], in its order; empty where none is open
  prior_findings_refusal?,    // GRL-FR-OFRC: the correction turn of a prior_findings_mismatch alone;
                              //   { missing, repeated, without_note, unknown_count, out_of_order }
  review_history?,            // work and merge_work turns alone (GRL-FR-VHIS): the findings of
                              //   earlier reviews that are not open, [{ id, pass, ...finding }]
  decisions,                  // every turn kind (GRL-FR-BNDD): the run's whole decision ledger,
                              //   [{ question, answer, summary, note?, turn, pass }], in order
  changed_paths?,             // what the working copy holds against the base commit
  branch_updates?,            // work and review turns of a run that updated its branch (RBU-FR-PYHM)
  hidden_paths,               // what the ignore rules kept out of those paths; an
                              //   ignored directory is one entry with a trailing
                              //   separator, and at most 200 are named
  hidden_paths_omitted,       // how many more there were than the input names
  correction?,                // GRL-FR-TVXI, GRL-FR-QKDC, GRL-FR-SUBP: what a turn asked again is to send
  check_correction?,          // GRL-FR-CHDT: work and merge_work alone, never beside correction;
                              //   the refusals.md text of the check gate's cause
  merge?,                     // MergeTaskContext; on every turn of a pull run (GRL-FR-TXEB)
  pr_summary?,                // PrSummaryTaskContext; on the turn of a PR summary run (GRL-FR-SNHR)
  drift?,                     // DriftTaskContext; on each turn of a drift run (GRL-FR-NJRS)
  openspec?,                  // { phase: "propose" | "apply" | "rework", change, instruction? }; on every
                              //   turn of an OpenSpec run; instruction on a rework run alone (GRL-FR-MXXA)
  openspec_validation?,       // ChangeValidation of OSM; review turns of an OpenSpec run, and the turn that
                              //   Continue from a plan rest dispatches (GRL-FR-CDNI, GRL-FR-BHGJ,
                              //   GRL-FR-HSNY, OPU-FR-SKTV)
  openspec_apply_progress?,   // ApplyInstructions of OSM; review turns of an apply run, and the turn that
                              //   Continue from a plan rest dispatches (GRL-FR-BHGJ, OPU-FR-SKTV)
  openspec_specs_validation?, // ProjectValidation of OSM; merge_review turns in OpenSpec mode alone
                              //   (GRL-FR-ZDNL)
  plan_update?,               // PlanUpdateTaskContext of OPU; the turn that takes the decisions of a
                              //   plan update alone (OPU-FR-SKTV)
  checks?,                    // GRL-FR-FESZ: review and merge_review alone; the path
                              //   ".synthesis-checks/report.md", or "missing"
  earlier_checks?,            // GRL-FR-DWRG: work and merge_work alone, where the check folder is kept;
                              //   [{ checks, changed_paths, changed_paths_omitted }]
  reported_checks?,           // GRL-FR-ZTQI: review and merge_review alone; { ran: [name],
                              //   carried: [{ name, changed_paths, changed_paths_omitted }] }
  agent_account?,             // GRL-FR-DNKA: the work turn's own account of
                              //   what it did and did not do, carried to the
                              //   review that judges what it wrote. A claim
                              //   the review checks, never a finding of fact
  escalation_context?,
  escalation_answers?
}
```

```
MergeTaskContext {
  stream_branch, base_branch,
  base_tip, stream_tip, merge_base, snapshot_commit,
  changed_paths,              // every path the Git merge changes against base_tip,
                              //   Git-clean paths and unresolved paths included
  unresolved_paths,           // the paths Git could not merge
  conflicts,                  // [{ id, path, base_change, stream_change }], id GRL-FR-TDYL, each change one of
                              //   created | updated | deleted | unchanged
  reconciled_paths?,          // merge_review only: paths the work changed beyond the unresolved ones
  restart?                    // { previous_base_tip, previous_stream_tip, redo_paths }; after a merge
                              //   restart alone (GRL-FR-TUOJ)
}
```

```
PrSummaryTaskContext {
  mode,                       // "diff" | "combine"
  head, base,
  head_tip, merge_base,
  inputs                      // [{ title, description }]; combine mode only
}
```

### Result shapes
```
ReviewVerdict {
  verdict,                    // "ready" | "revise"
  rationale,                  // never blank
  findings: [ReviewFinding],  // new findings alone
  prior_findings: [PriorCheck], // one for each entry of input.open_findings, in its order (GRL-FR-AXSN)
  summary?,                   // RunSummary { title, description }; kept from the verdict that ends the loop (GRL-FR-FRNJ, GRL-FR-TKOD)
  behaviors?: [BehaviorCheck] // at most 100 (GRL-FR-BBYM)
}

BehaviorCheck {
  behavior,                   // non-blank; the application keeps its first 300 characters
  state,                      // "confirmed" | "not_clear"
  note?                       // what shows it, or what is not clear; the first 1000 characters
}

PriorCheck {
  id,                         // an ID of input.open_findings
  status,                     // "resolved" | "unresolved"
  note?                       // what is still wrong; non-blank and at most 1000 characters where unresolved
}

OpenFinding {                 // an entry of GraduationTaskInput.open_findings
  id, pass,                   // "R2.3", 2
  severity, description, affected_files, correction, kind?,   // as ReviewFinding
  unresolved_count,           // how many reviews answered unresolved; 0 for a finding no later review read
  note?                       // the note of the latest unresolved answer
}

WorkResult {                  // GRL-FR-IJTT; the success answer of work and merge_work
  checks: [CheckRecord],      // at most 64
  no_checks_reason?           // non-blank, at most 1024; where the project requires no check
}

CheckRecord {
  name,                       // non-blank, at most 128
  command,                    // non-blank, at most 1024
  finished,                   // false where the check did not end
  exit_status,                // integer, or null where the check did not end
  waived_by?,                 // GRL-FR-HLNB: 1-based position in input.decisions
  carried?                    // GRL-FR-NWIV: true where an earlier turn ran the check
}

PullRequestSummary {
  title,                      // one line, never blank
  description                 // Markdown, never blank
}

ReviewFinding {
  id?,                        // GRL-FR-FZAB: given by the application; an agent's own value is dropped
  severity,                   // "critical" | "major" | "minor"
  description,                // one problem, once
  affected_files,             // project-relative; may name a path that does not exist yet
  correction,                 // directly actionable by the next work turn
  kind?                       // "work" | "plan"; "work" where absent; "plan" from an apply review alone (OPU-FR-EPXL)
}
```

### Seams
- `agent_for` (`../core/GXD-graduation-execution.md` GXD-FR-DRFF) — the only route to an execution agent.
- `complete(exchange, endpoint)` — the only route to a model, used by no phase of this loop directly.

## Non-functional requirements
- A pass costs at most two containers, so a run costs at most twice its pass budget.
- A review turn runs no check, so its cost is the reading of the change set, the specifications, and the check report.
- The review's checkout is created from a commit, and the change set is materialized into it from the repository's own object database. It costs no tree copy, and Git settles file modes, symbolic links and the ignore rules.
- No instruction text is composed in Rust: everything that varies per run travels in the structured task input.
