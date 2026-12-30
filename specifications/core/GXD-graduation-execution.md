# Graduation execution

**Spec code:** `GXD`
**HLD:** GR-2, GR-5, GR-6

## Intent
The single seam through which a graduation run reaches an execution agent, and the durable checkpoint that lets a stopped run be continued. Every turn a graduation run makes is one call through this seam: the `work` and `review` turns of a task run and of an OpenSpec change run, the `proof` turn that follows a `ready` review, and the `merge_work` and `merge_review` turns of a pull run. The `semantic_rebase` turn of a stream update is one call through the same seam. So there is one place where a turn is composed, bounded, logged, attributed and cancelled. It also owns the escalation path: what happens when an agent stops to ask the author something, how a turn waits for the author while it still runs, and how the answer reaches the turn that asked. Out of scope: the agent and its adapters, which are `IMA-implementation-agents.md`'s; the container, which is `../tools/EAC-execute-agent-cli.md`'s; the loop that decides which turn comes next, which is `../ai/GRL-graduation-loop.md`'s.

## Functional requirements
1. **GXD-FR-DRFF** `agent_for` is the single seam through which a graduation reaches an execution agent, in the substitution sense as well as the routing one. It is an internal Rust API, is registered as no Tauri command, and is reachable from `src/**` by no route.
2. **GXD-FR-KXXB** Every turn is one `run_turn` call on the implementation agent of its role (per `IMA-implementation-agents.md` IMA-FR-HTJC, IMA-FR-YBGL), with the turn's execution directory as its workspace directory: the stream's working copy for a work turn, the run's throwaway checkout for a review turn (per `../ai/GRL-graduation-loop.md` GRL-FR-YKRI), the run's merge worktree for a `merge_work` turn, and the run's throwaway review checkout for a `merge_review` turn (per `GRD-graduation.md` GRD-FR-KZPT). A rework run's work turn stands in the run's rework worktree, and its review turn in a review checkout derived from it (per `OCR-openspec-change-runs.md` OCR-FR-QUSP, OCR-FR-TQCW).
3. **GXD-FR-ODGX** The graduation context travels in the task's structured `input` object and nowhere else — not in the instruction, not in an argument vector, not in an environment variable, and not in a mounted file.
4. **GXD-FR-XQJR** Every dispatch names its **turn kind** — `work`, `review`, `proof`, `semantic_rebase`, `merge_work`, `merge_review`, `pr_maintenance`, or `drift_check` — and the executor uses it to resolve the vendor, model and effort for that kind (per `AIC-agentic-integrations.md` AIC-FR-19). A run of a task and an OpenSpec change run dispatch `work` and `review` turns, a pull run dispatches `merge_work` and `merge_review` turns, a PR summary run dispatches one `pr_maintenance` turn, and `semantic_rebase` serves a stream update alone.
5. **GXD-FR-GBBC** It supplies no vendor, model, effort, image, credential or container argument. It supplies the execution directory, the task, the turn kind, the sandbox scope (GXD-FR-SHNW), a cancellation token, the sinks, the steering inbox, the permission desk (GXD-FR-PQRM), the author desk (GXD-FR-NCCQ), and the exchange scope (`GBX-git-branch-exchange.md` GBX-FR-WTHN). A resume reference carries back the vendor the executor reported for that session (per `../tools/EAC-execute-agent-cli.md` EAC-FR-WLOC), unchanged.
6. **GXD-FR-LBYG** The response envelope is the agent's **report of its turn and never evidence about the filesystem**. No claimed file list and no summary is accepted as what changed; what changed is read from the working copy.
7. **GXD-FR-XEUX** **The seam ends no run.** Every process outcome and every pre-launch error maps to a run outcome, and not one of them is terminal. A run that could not start a container rests rather than fails.
8. **GXD-FR-GMDI** The run's persisted **checkpoint** carries the pass it stands at, its `PassBudgetWindow`, the phase it resumes at (`work`, `review`, `proof`, `apply` for a pull run, or `record` per `OCR-openspec-change-runs.md` OCR-FR-PBKH and `OPU-openspec-plan-updates.md` OPU-FR-BKZX), the change set held against the base commit, what the ignore rules kept out of it, the work turn's reported failure, the next turn's instruction, the escalation state, the last blocker code with its repeat count, the run's decision ledger (GXD-FR-NWSL), the run's review history (GXD-FR-WRVH), the run's findings ledger (GXD-FR-MCKO), the state of a branch update (`RBU-run-branch-update.md` RBU-FR-LVSE, RBU-FR-CZWN), and the kept answer of a turn whose container was left (per `GRD-graduation.md` GRD-FR-HWKB). It carries no secret.
8. **GXD-FR-UREF** While the check gate is open (per `../ai/GRL-graduation-loop.md` GRL-FR-BVTS), the checkpoint also carries `check_gate`: the cause of the last refusal, the next step, `correct` or `escalate`, and the session to resume. It is written durably before that step is dispatched, so a run continued after a relaunch dispatches that step.
8. **GXD-FR-HLQI** Continue from `checks_not_passed` (per `GRD-graduation.md` GRD-FR-OERK) saves the rest's cause in the checkpoint's `continue_check_correction`. The next work turn carries the check correction of that cause. The field is cleared when the answer of that turn is settled, accepted, gated, or a recorded escalation. A relaunch or a stop before that keeps it.
8. **GXD-FR-KUHG** The checkpoint also carries the check trees (per `../ai/GRL-graduation-loop.md` GRL-FR-ICGH), the digest of the check report that a gate episode started with (GRL-FR-XWOU), and, from an accepted answer to the next one, the names of its checks that ran and of its carried checks (GRL-FR-ZTQI). A record that holds none of them reads as a run with no check record to keep.
9. **GXD-FR-QGYA** The checkpoint is written durably before the run is reported as stopped, so a run continued after a relaunch continues from what the store holds rather than from what a loop remembered.
9. **GXD-FR-RMTC** For a remote run, the checkpoint also carries the machine id and the `tmux` session name of the turn (per `REX-remote-execution.md` REX-FR-CKPT).
10. **GXD-FR-PWYD** The checkpoint's pass is the authority the loop counts against its window, whose highest pass is the floor plus the run's pass budget less one and is recomputed at every dispatch. The run's pass budget is the project's graduation pass budget (PSS-FR-QBNE of `PSS-project-settings-storage.md`) for a task run and the constant of GXD-FR-BQLN for a pull run. It advances at one moment alone: a review that answers `revise` and starts another pass. A resumed run and an answered escalation each continue the pass they were in.
    - *Why:* A pass counted from the record of the passes made instead advances on every turn, so one interruption spends a pass the author never used.
11. **GXD-FR-HGSU** An escalation that a turn returns pauses the run durably. The agent's reason and its ordered questions are persisted on the run, the run moves to `awaiting_author`, and it keeps its queue and its project slot (per `GRD-graduation.md` GRD-FR-BNTC).
12. **GXD-FR-BJYT** `answer_graduation_escalation(run_id, answers)` accepts an ordered set covering **every** recorded question and nothing else. Each entry carries the question's position, the answer, a summary, and an optional **note**. A note that is blank once trimmed is stored as no note, and a stored note reaches the agent with its answer. A set that does not cover them all is refused and records nothing. A set against a run in a terminal state is refused with `run_state_not_permitted`. A set against a pull run whose pinned tip moved is accepted, and the merge restarts at the dispatch (per `GRD-graduation.md` GRD-FR-XHSE).
12. **GXD-FR-EKEU** `answer_graduation_escalation` against a run that is not in `awaiting_author` and holds no open tool-form escalation (GXD-FR-QPXW) is refused with `run_state_not_permitted` and records nothing.
   - *Why:* an accepted answer starts a turn, and a run that is not at rest for the author can have a turn of its own that runs.
11. **GXD-FR-NCCQ** Every dispatch of a `work`, `review`, `merge_work`, or `merge_review` turn carries an **author desk** bound to the run (per `../tools/EAC-execute-agent-cli.md` EAC-FR-HRTK). Its `question_wait_ms` is the project's question wait (per `PSS-project-settings-storage.md` PSS-FR-JFCB), read before the dispatch. A `proof`, `semantic_rebase`, and `pr_maintenance` dispatch carries none.
11. **GXD-FR-XHRB** A dispatch that carries an author desk also carries a **pull request desk** (per `../tools/PRT-pull-request-tools.md` PRT-FR-IHUX). Its access is `full` for a `work` and a `merge_work` turn, and `read` for a `review` and a `merge_review` turn, and for each turn of an attempt (`AWK-assisted-work.md` AWK-FR-VFLD).
11. **GXD-FR-WOVQ** The own branch of the desk is the branch that the run's commits go to, and never the scratch branch of a review checkout. The default base is the run's `target_branch` (per `RPR-run-pull-request.md` RPR-FR-DKQQ), else the default branch of the repository. A run whose branch cannot be read carries no pull request desk.
11. **GXD-FR-QPXW** A tool-form escalation (per `../tools/ESU-escalate-to-user-tool.md` ESU-FR-PPLP) is recorded on the run durably with `live_until`: the instant at which its wait ends. The run keeps its state, `working` or `reviewing`, with the condition `waiting` (per `GOB-graduation-observability.md` GOB-FR-PFRX). The run raises for the author's attention at once (per `../ui/GRU-graduation-runs.md` GRU-FR-YOJH).
11. **GXD-FR-XWPN** An answer set that `answer_graduation_escalation` accepts against a live escalation appends to the ledger (GXD-FR-NWSL), clears the escalation, and is delivered to the waiting call in the same step (per `../tools/ESU-escalate-to-user-tool.md` ESU-FR-CNON). The turn continues, and the run's state does not change.
11. **GXD-FR-SDJY** When the wait ends with no answer, `live_until` is cleared and the escalation stays recorded and open. An answer set that is accepted after that, while the turn still runs, appends to the ledger, clears the escalation, and is kept in the checkpoint as `pending_answers` for the phase that asked.
11. **GXD-FR-WWDL** When a turn returns `completed` while its tool-form escalation is open, the run rests `awaiting_author` with that escalation, and the loop reads no other part of the response. When it returns with `pending_answers`, the run goes into the phase that asked with them (GXD-FR-XPUR), with no rest.
    - *Why:* The agent was told to end its turn, so its response holds nothing the loop can act on, and a second set of questions would ask the author twice.
11. **GXD-FR-FFJU** When a turn ends `cancelled`, `timed_out`, or `failed` while its tool-form escalation is open, the escalation is withdrawn from the run and enters no ledger, and the run rests as that outcome says. `pending_answers` stay in the checkpoint for the next turn of that phase.
11. **GXD-FR-WWDJ** While a call waits, the turn's effective timeout (per `../ai/GRL-graduation-loop.md` GRL-FR-EFTM) is extended by the waited time (per `../tools/EAC-execute-agent-cli.md` EAC-FR-MSFR), and the waited time is not added to the run's used total time (per `GRD-graduation.md` GRD-FR-UTTX).
13. **GXD-FR-XPUR** An answered escalation goes into the **phase that asked**, and the pass does not advance. A work turn's answers resume the vendor's session where it can, and go into a fresh work turn where it cannot. A review turn's answers go into a fresh review turn that resumes no session, and are cleared once it returns a readable verdict. A merge restart sends them to the work turn through the decision ledger (per `GRD-graduation.md` GRD-FR-HYUN). A correction turn resumes the session of the turn it corrects, a review turn's included (per `../ai/GRL-graduation-loop.md` GRL-FR-QKDC).
14. **GXD-FR-IOZU** Every dispatch carries an activity sink bound to the run, so what the agent does reaches the run it is doing it for (per `AGV-agent-activity.md`), and a durable activity sink bound to the run, the turn's producer, and the turn's pass (per `GRS-graduation-run-log-storage.md`). The executor receives both sinks and never a run identifier.
14. **GXD-FR-XEFV** Every dispatch of a `work`, `review`, `merge_work`, or `merge_review` turn carries a milestone seed: the milestone snapshot of the newest `milestone` record of the turn's phase and pass in the run's activity stream (per `GRS-graduation-run-log-storage.md`), or none where there is no such record or it does not read as a snapshot (per `../tools/EAC-execute-agent-cli.md` EAC-FR-MGZO).
14. **GXD-FR-HAQW** Every dispatch of a `work`, `review`, `merge_work`, or `merge_review` turn gives the executor its `addressable_ids`: the IDs of the turn's `open_findings`, and, for a `merge_work` turn, the conflict IDs of the run after them (per `../ai/GRL-graduation-loop.md` GRL-FR-TDYL). Every other turn gives none.
23. **GXD-FR-MMFM** A turn whose durable sink failed returns the executor's `DurableOutputFailed` (per `../tools/EAC-execute-agent-cli.md` EAC-FR-ZVRP) and rests the run `interrupted` with the reason `log_persistence_failed`. This reason takes precedence over the `cancelled` outcome the stopped container reports (per `../ai/GLG-graduation-loop-logging.md` GLG-FR-UCRL).
15. **GXD-FR-CYIW** Every dispatch of a run that has a source task is attributed: the operation's interval and every provider-reported usage record are appended against that task when the turn ends (per `GRD-graduation.md` GRD-FR-NHRY). A pull run has no source task, so its dispatches are attributed to no task. The dispatches of an OpenSpec change run are attributed to its change (per `OCR-openspec-change-runs.md` OCR-FR-XIBE).
15. **GXD-FR-KOEX** A run to which the proof step applies dispatches one `proof` turn after the commit of a `ready` review (per `POD-proof-of-delivery.md` POD-FR-JUWC). Its execution directory is the working copy that holds the committed work. The executor resolves the vendor, the model, and the effort of a `proof` turn with the settings of the `work` kind.
15. **GXD-FR-FIUG** When a turn ends, the seam records its spend for the ledger of `SPL-spend-and-limits.md`: the run, the turn kind, the tokens of each provider-reported usage record, and the money with its currency where the backend reports a cost for the turn (per `IMA-implementation-agents.md` IMA-FR-GEXQ). A backend that reports no cost records tokens alone, and the seam estimates no money.
15. **GXD-FR-GXIA** The seam records the spend of a turn also when the turn is cancelled, times out, or fails, for each usage record and cost that the backend reported before it stopped.
16. **GXD-FR-TJRV** A continued run that stopped in a phase — on a blocker, an author pause, an application shutdown or a project change — resumes at the phase the checkpoint records, not at the start of the pass. The pass does not advance. A run that stopped in the review asks for a review turn and composes no work turn. A pull run that stopped in the phase `apply` resumes at that phase, dispatches no turn and spends no pass (per `GRD-graduation.md` GRD-FR-JSBE).
    - *Why:* The work did not change while the run was stopped, so a work turn spends a container to decide again what nobody reported a problem with.
16. **GXD-FR-ELUF** A run whose review turn could not launch (`launch_failed`), and a run that the first queue read after launch moves out of `reviewing` (per `GRD-graduation.md` GRD-FR-XVUD), resume at the review as GXD-FR-TJRV describes. A failed launch of that review records the review again as the phase to resume at.
17. **GXD-FR-MTVR** Every dispatch composes its execution controls from the project's settings read at that moment (per `../ai/GRL-graduation-loop.md` GRL-FR-KWNP): a turn of a run carries the effective timeout of `../ai/GRL-graduation-loop.md` GRL-FR-EFTM, the semantic rebase turn carries the stage time limit, and every turn carries the caller-controlled cancellation. Nothing of an earlier turn's controls is reused.
18. **GXD-FR-QLFA** The seam is **substitutable whole**. A build under test binds an implementation that records every field of each request it was given, changes the execution directory as a real turn would, and returns any `TurnOutcome` of the contract surface. No command, project setting or provider record selects between the bound implementations.
19. **GXD-FR-NRWD** A substituted seam reaches the same run outcomes as the production one. A returned `cancelled`, `timed_out` or non-retryable `failed` outcome rests the run `interrupted`, writes the checkpoint durably before the run is reported as stopped (GXD-FR-QGYA), and keeps its queue and its project slot, with no wall-clock wait of any kind.
20. **GXD-FR-UZHX** A turn that stops on its own rests the run with the reason that names its cause (per `GRD-graduation.md` GRD-FR-PUXO): `timed_out` gives `execution_timeout` or the rest of `../ai/GRL-graduation-loop.md` GRL-FR-WZTE, a non-zero exit gives `agent_exited`, a process terminated from outside gives `agent_terminated`, an answer the application cannot read and cannot correct (per `../ai/GRL-graduation-loop.md` GRL-FR-QKDC) gives `unreadable_answer`, and a pre-launch error gives `launch_failed`. A Docker socket that Docker-in-Docker needs and that is not available at launch (per `../tools/EAC-execute-agent-cli.md` EAC-FR-HWQN) is such a pre-launch error: the run rests `interrupted` with `launch_failed`, its detail names the socket path and says to restore the socket or correct the path in Project settings, and Continue is offered as it is for a missing image. A Microsandbox VM that cannot start (per `../tools/EAC-execute-agent-cli.md` EAC-FR-NCSA) is also such a pre-launch error: the run rests `interrupted` with `launch_failed`, with the detail of GXD-FR-QUCP. A stop reason already recorded on the run takes precedence.
    - *Why:* A pause that races the time limit is the author's stop, and the author must not read it as a timeout.
21. **GXD-FR-WJOW** The detail of a turn that stopped on its own states the executor's facts: for `execution_timeout`, how long the turn ran and the stage time limit it reached; for `agent_exited`, the exit code; for `unreadable_answer`, in fixed words, why the answer was refused. Both end with `The agent CLI reported: <vendor_failure>` where the result carries one (per `../tools/EAC-execute-agent-cli.md` EAC-FR-KBVA). It says whether the turn's work was committed. A `launch_failed` detail is one short sentence for the error kind, and the full error goes to the application log alone, except for the runtime's message of GXD-FR-QUCP.
21. **GXD-FR-QUCP** A Microsandbox VM that cannot start (per `../tools/EAC-execute-agent-cli.md` EAC-FR-NCSA) is a pre-launch error: the run rests `interrupted` with `launch_failed`, and Continue is offered. Its detail is one sentence that says the VM could not start and names the cause in words, for example that this machine has no hardware virtualisation or that the sandbox runtime could not load the image. The detail then gives the sandbox runtime's own message, on one line and cut to at most 300 characters. For the cause `docker_daemon_unavailable` (per `../tools/EAC-execute-agent-cli.md` EAC-FR-ZPTA), the detail says that the Docker daemon in the VM is not available, and tells the author to add `dockerd` to the project's image, or to select **No isolation** for Docker-in-Docker in Settings → Machines → Docker, and then to use Continue. Continue launches a new turn that reads the project's settings and resolves the image again at that time.
21. **GXD-FR-RRXB** For the cause `docker_backend_unavailable` (per `../tools/EAC-execute-agent-cli.md` EAC-FR-FNMI), the detail of GXD-FR-QUCP says that Docker did not answer, so the project's image could not be read. It tells the author to start Docker and then to use Continue.
21. **GXD-FR-WTPM** A `launch_failed` detail for `CredentialUnavailable` names its cause (per `AIC-agentic-integrations.md` AIC-FR-30) and the correction. `token_missing` says that the integration has no stored token and to add one in Global settings. `keychain_unavailable` says that the system keychain is not available. `registry_unavailable` says that the integration settings cannot be read. `codex_config_missing` says to run `codex login`.
21. **GXD-FR-ZPYN** A dev container that cannot start (per `DVC-devcontainer-environment.md` DVC-FR-ATEO) or lacks the agent CLI (DVC-FR-ODWK) is a pre-launch error: the run rests `interrupted` with `launch_failed`, and Continue is offered. The detail names the cause in words, tells the author to add a missing CLI in Settings → Machines → Docker, and gives the CLI's line, cut to 300 characters.
    - *Why:* One cause covers several faults, and the runtime's message is what tells the author which fault to correct.
21. **GXD-FR-SHNW** Every dispatch of a graduation run names the run's queue as its sandbox scope (per `../tools/EAC-execute-agent-cli.md` EAC-FR-QYBJ): the stream for a stream run and for a direct run or a pull run on a stream's working copy, and the pinned worktree for a direct run or a pull run outside a stream (per `GRD-graduation.md` GRD-FR-ZVNO, GRD-FR-PQKY). The `semantic_rebase` dispatch of a stream update names none.

20. **GXD-FR-MKTZ** A pull run's turns are `merge_work` and `merge_review`. A `merge_work` turn's execution directory is the run's merge worktree. A `merge_review` turn's execution directory is the run's throwaway review checkout, a fresh session every time. Neither turn carries a supplementary mount. Both turns use the author's own selections of vendor, model and effort that the executor resolves for `work` and for `review` respectively (per `../tools/EAC-execute-agent-cli.md` EAC-FR-IRRD); the author sets no model or effort for the merge turns apart from those two selections. The task of each carries the merge context of `../ai/GRL-graduation-loop.md` GRL-FR-TXEB.
21. **GXD-FR-BQLN** A pull run's pass budget is **2** passes, a constant of this module and not a project setting. The run's `PassBudgetWindow` starts with a floor of 1 and a limit of 2 at its first dispatch. A pull run's Continue after the budget is spent moves the floor to the next pass and sets the limit to the floor plus 1, so that the window again holds 2 passes and no completed pass is repeated. A change of the project's pass budget does not change a pull run's window.
22. **GXD-FR-HSQV** An escalation of a `merge_work` or `merge_review` turn pauses the run on the terms of GXD-FR-HGSU and is answered through `answer_graduation_escalation` on the terms of GXD-FR-BJYT and GXD-FR-XPUR: the answers go into the phase that asked, and the pass does not advance. The escalation records the origin `work` for a `merge_work` turn and `review` for a `merge_review` turn.
23. **GXD-FR-TBOW** The seam also has `review_verdict_recorded`. The loop calls it on its own thread once a `review verdict` record is durable, before the verdict has any effect, and waits for it to return. The production implementation does nothing and reaches no execution agent. A build under test uses it per `../infra/GTE-graduation-end-to-end-tests.md` GTE-FR-KVYE.
24. **GXD-FR-NWSL** Each run has one **decision ledger**: the ordered, append-only list of the author's answers to its escalations. An accepted answer set appends one entry for each question, in position order, in the same write. An entry holds the question, answer, summary, note, turn that asked and pass. The turn is `work`, `review`, `merge_work`, `merge_review`, or `semantic_rebase`.
24. **GXD-FR-OEPX** A plan update of an apply run holds no escalation (per `OPU-openspec-plan-updates.md` OPU-FR-QUST). Its answers and its hunk decisions enter the ledger at Continue (OPU-FR-CAGI, OPU-FR-ZNRR), and they go into a work turn of the pass the plan update was given in (OPU-FR-WPSR). The pass does not advance.
25. **GXD-FR-HRDM** No entry of the ledger is replaced, edited, merged or removed, and the ledger is never truncated, summarised or reordered. A question that the author answered before and answers again adds a new entry beside the old one. Only the author's own answers enter the ledger: an answer of the clarification judgement (`../tools/ESU-escalate-to-user-tool.md` ESU-FR-18) does not.
26. **GXD-FR-BTIN** Every turn of every kind carries the whole ledger as `decisions` in its structured input (`author_decisions` for `semantic_rebase`): `work`, `review`, `merge_work`, `merge_review` and `semantic_rebase`, in every pass and after every resume, Continue and answered escalation. The ledger is empty before the first answer. The application does not refuse an escalation that repeats a recorded question.
27. **GXD-FR-WRVH** Each task run and each pull run keeps one **review history**: the findings of every review verdict, in order, each with the pass of its review. A `ready` verdict adds nothing. The history is append-only and is never truncated, summarised or reordered. A `work` turn and a `merge_work` turn carry it as `review_history`, in every pass and after every resume.
28. **GXD-FR-QPFT** The `review_history` of a work turn holds the entries whose finding is not open, because the open findings travel as the turn's `open_findings` and `loop_instruction` (per `../ai/GRL-graduation-loop.md` GRL-FR-AXSN, GRL-FR-GQAB). A `review` turn, a `merge_review` turn and a `semantic_rebase` turn carry no review history.
28. **GXD-FR-MCKO** Each run keeps one **findings ledger** in its checkpoint: one `FindingRecord` for each finding of an accepted review verdict, in the order of their IDs, with the status of `../ai/GRL-graduation-loop.md` GRL-FR-ADGD. An entry is never removed, and only a later verdict changes its status, its unresolved count, and its note.
28. **GXD-FR-HAAE** A checkpoint with no findings ledger reads as one with an empty ledger. Its run has no open finding, and the application gives no ID to a finding that it recorded without one.
29. **GXD-FR-ZLBK** The ledger and the review history end when the run ends, whether it completes or is discarded. They add no size limit, and the bound of the turn input stays as `../tools/EAC-execute-agent-cli.md` EAC-FR-08 sets it. The ledger of a stream update is on the update record (per `WKS-work-streams.md` WKS-FR-ZKUP).
30. **GXD-FR-LTVQ** While a turn of a run is dispatched, the run record holds `live_turn`: the turn kind and the backend the turn runs on, which is the identity of the implementation agent (a CLI vendor or a protocol agent backend), with `steerable` and `delivery` (GXD-FR-IOWL). The field is cleared, durably, when the turn returns.
30. **GXD-FR-CFSM** The run record holds `work_backend`: the backend of the latest `work` or `merge_work` turn that the run dispatched, a CLI vendor or a protocol agent backend as in `live_turn`. It is written, durably, at the dispatch, and it stays after the turn returns.
    - *Why:* **Open terminal** of a run opens the CLI that did its work (per `../ui/GRU-graduation-runs.md` GRU-FR-PWJY).
30. **GXD-FR-IOWL** `steerable` is true for a protocol agent backend and for a CLI turn whose launch attached the author tools (per `RST-run-steering.md` RST-FR-PPUU). A desk reads and counts messages only while the live turn is of its dispatch. `delivery` is `prompt` for a protocol agent backend and `on_read` for a CLI.
31. **GXD-FR-PQRM** An ACP permission request under the `ask_author` policy (per `../tools/EAP-execute-acp-agent.md` EAP-FR-CBQE) adds a **pending permission** to the run record, durably: its id, the tool call's title, kind, paths, and command, and its options. The run's condition is `waiting` until the request is answered (per `GOB-graduation-observability.md`).
32. **GXD-FR-DMEX** `answer_graduation_permission(run_id, request_id, option_id)` answers one pending permission with the chosen option, removes it from the run record, and returns the run. A request that is not pending returns `permission_not_pending`, an option the request does not offer returns `unknown_option`, and neither records anything.
33. **GXD-FR-HWRK** When a turn returns, every pending permission of the run is removed. A pause cancels the turn, so the executor answers each pending request `cancelled` (per `../tools/EAP-execute-acp-agent.md` EAP-FR-CBQE).
34. **GXD-FR-FAIZ** A turn on a protocol agent backend that fails before its first prompt rests the run `interrupted` with `launch_failed`, and Continue is offered. The detail names the cause and its correction: the agent is unreachable, refused the credential, has an untrusted certificate, speaks an unsupported protocol version, or has an image that cannot start, or the exchange branch failed.

## Contract surface

### Internal (Rust API, not registered as Tauri commands)
```text
agent_for(project_key, role, overrides) → ImplementationAgent | TurnFailure
```

The loop hands the agent an `AgentTurn` of `IMA-implementation-agents.md`, filled for a graduation as follows:

```
AgentTurn {
  kind,                      // "work" | "review" | "proof" | "semantic_rebase"
                             //   | "merge_work" | "merge_review" | "pr_maintenance" | "drift_check"
  task,                      // AgentTaskRequest carrying GraduationTaskInput
  cancellation,
  workspace.directory,       // the stream's working copy, the review checkout, or,
                             //   for merge_work, the run's merge worktree, or, for the
                             //   work turn of a rework run, the run's rework worktree
  workspace.read_only_bundle?, // the rebase bundle, for semantic_rebase alone; a merge turn has none
  workspace.queue_key?,      // the run's queue (GXD-FR-SHNW); absent for semantic_rebase
  author.milestone_seed?,    // the newest milestone state of the turn's phase and pass (GXD-FR-XEFV)
  author.author_desk?,       // AuthorDesk of EAC, bound to the run; work, review, merge_work, merge_review (GXD-FR-NCCQ)
  observers.activity,
  observers.durable_output   // the run's durable activity sink (GXD-FR-IOZU)
}

PassBudgetWindow {
  pass_floor,                // the pass this budget window starts from; 1 for a new run
  pass_limit                 // pass_floor + the run's pass budget - 1 (the project's graduation
                             //   pass budget, or 2 for a pull run); 0 before the first dispatch. Continue after exhaustion moves the floor
                             //   to the next pass, so no completed pass is repeated.
}

GraduationDecision {         // one entry of the decision ledger (GXD-FR-NWSL)
  question, answer, summary, // a hunk decision of a plan update: "<path> edit <n>",
                             //   "accepted" | "edited" | "rejected" (OPU-FR-ZNRR)
  note?,                     // the author's note, where there is one
  turn,                      // "work" | "review" | "merge_work" | "merge_review"
                             //   | "semantic_rebase"
  pass                       // the pass the turn asked in
}

ReviewHistoryEntry {         // one entry of the review history (GXD-FR-WRVH)
  pass,                      // the pass of the review that found it
  finding                    // ReviewFinding of `../ai/GRL-graduation-loop.md`, with its id
}

FindingRecord {              // one entry of the findings ledger (GXD-FR-MCKO)
  pass,                      // the pass of the review that found it
  finding,                   // ReviewFinding of `../ai/GRL-graduation-loop.md`, with its id
  status,                    // "open" | "resolved" | "advisory"
  unresolved_count,          // how many later reviews answered unresolved
  note?                      // the note of the latest unresolved answer
}

TurnOutcome =
    { kind: "completed", response }        // the agent answered
  | { kind: "escalation", reason, questions }
  | { kind: "cancelled" }
  | { kind: "timed_out" }
  | { kind: "failed", code, message, retryable }
```

### Tauri commands
- `answer_graduation_escalation(run_id, answers)` → `GraduationRun`, registered by `GRD-graduation.md`.
- `"answer graduation permission"` → `answer_graduation_permission(run_id, request_id, option_id)` → `GraduationRun`, or `permission_not_pending`, `unknown_option`, `run_not_found` (GXD-FR-DMEX).

```
PendingPermission {
  id:        string,
  title:     string,
  kind:      "read" | "edit" | "delete" | "move" | "search" | "execute"
           | "think" | "fetch" | "switch_mode" | "other",
  paths:     string[],         // relative to the workspace root
  command:   string | null,
  options:   { option_id: string, name: string,
               kind: "allow_once" | "allow_always" | "reject_once" | "reject_always" }[],
  requested_at: timestamp,
}
```

## Non-functional requirements
- Every behaviour here is exercisable with the dispatch seam bound to a recording double (GXD-FR-QLFA), on a machine with no container runtime, no credential and no network.
- The seam holds no mutable state between turns: everything a turn needs it is given, and everything a turn produced goes to the run record.
