# Drift checks

**Spec code:** `DRF`
**HLD:** FA-22

## Intent
The HLD holds the vision of the author. It becomes features with requirements and scenarios. An implementation agent then writes the specifications, the code, and the tests. With time these move apart. A **drift check** finds where they do not agree, in one of two **areas**. The area `design` compares the HLD and the features with the specifications, and the default agent does it itself. The area `built` compares the HLD and the specifications with the code and the tests, and it is a job for a coding agent. In both areas a request in natural language goes in, and structured **differences** come out. The application sorts the differences by what they need from the author, so that the author can decide them in a few short steps (per `../ui/DRV-drift-review.md`). One check gives a limited set of differences, and a follow-up check continues where it stopped. A check changes nothing and blocks nothing. Out of scope: the comparison of a merged item with the HLD, which `RCN-reconcile.md` owns, and a check that starts on a schedule.

## Functional requirements
### The two areas
0. **DRF-FR-HOOL** Each check has one **area**. A difference of the area `design` has a side of the level `hld` or `feature`, and a side of the level `specification`. A difference of the area `built` has at least one side of the level `code` or `test`. A side of the level `feature` belongs to the area `design` alone. A difference that does not fit its area is handled as a quote that does not match (DRF-FR-ZHQV).
0. **DRF-FR-SIKR** One wish of the author can need both areas. The checks stay two, one for each area. The input of each one names the known differences of both (DRF-FR-WIDF), so no difference comes twice.
0. **DRF-FR-KMJK** The request of the author decides what a check looks for. "Only what is really wrong" leaves out missing work of a feature and missing tests, "are the tests complete?" makes missing tests the subject, and "what is still open?" makes missing work the subject, also the work that an open task holds. Where the request says nothing, the agent judges, and reports what the author would be surprised by or would act on. The agent of each area is told this. The application checks no judgement.

### Start of a check of the area `built`
1. **DRF-FR-KYLE** `start_drift_check(request, continues, cause)` makes one check and enqueues one **drift run** (per `GRD-graduation.md` GRD-FR-VVZH). `request` is free text of 1 to 4000 characters that says what to compare and what to leave out. It names HLD parts, specifications, or paths only where the caller knows them.
1. **DRF-FR-RBJE** `cause` is `author` or `agent`. It is stored with the check and logged. It changes nothing in the work of the check.
1. **DRF-FR-IPTN** `continues` names an earlier check. The new check takes the parts that the earlier one did not finish (DRF-FR-LMSC), in their order, and has no scope step. A part whose files all are gone is left out. Its `request` is that of the earlier check where the caller gives none. An earlier check that still waits or runs has no part to continue.
1. **DRF-FR-VGRB** The start refuses with `no_project_open`, `request_invalid`, `unknown_check`, `nothing_left` where the earlier check has no part to continue, and `agent_unavailable` where the agent of the `drift_check` stage cannot start (per `AIC-agentic-integrations.md` AIC-FR-HOCA). The error holds the cause: the refusal code of the start check of that agent (per `IMA-implementation-agents.md` IMA-FR-WQCP), or `hld_ignored`.
1. **DRF-FR-WQHM** `hld_ignored` refuses an agent that reads a pushed branch (per `IMA-implementation-agents.md` IMA-FR-JZOB) where Git ignores an HLD file and does not track it. An HLD file that is only not committed is in the snapshot of `GBX-git-branch-exchange.md` GBX-FR-MRUE.
   - *Why:* the agent would compare against a file that it does not have, and an ignored file must not go to the remote.
1. **DRF-FR-PLCW** Each agent that serves the `drift_check` stage does a check on the same terms: a CLI, and a protocol agent backend. No rule of a check depends on which one it is.
1. **DRF-FR-TYFD** A drift run reads a disposable checkout at the commit that the active worktree has checked out when the run is first dispatched. The HLD files of the project (per `HLI-hld-index.md` HLI-FR-MNWL) are then copied into it from the active worktree, also where the run makes a new checkout (per `GRD-graduation.md` GRD-FR-PFSB).
   - *Why:* the corrections of the HLD from the last check are often not committed when the next check starts.

### The steps of a check of the area `built`
2. **DRF-FR-XQZZ** The **scope** step is one turn. The agent answers the request with an ordered list of 1 to 200 **parts**. A part has a title, names of HLD parts, at most 8 specification paths, and code paths. The parts where a difference can do the most harm stand first.
2. **DRF-FR-EUAP** The application refuses an answer that names a feature or a path that does not exist, or a part with more than 8 specifications. The refusal names each problem, and the answer is asked for once more (DRF-FR-VQTA). Without a usable answer the run ends `failed`.
2. **DRF-FR-VQTA** The application checks the shape and the content of each answer itself, so an agent whose runtime checks nothing gives the same result. A refused answer is asked for once more, in the session of the turn or as the same turn in a new session (per `../ai/GRL-graduation-loop.md` GRL-FR-TQEM). Only then the turn counts as failed.
2. **DRF-FR-GHUJ** The **compare** step is one turn with a new session for each part, one after the other. The agent compares the HLD and the specifications of the part with its code and its tests, and answers with its differences, the paths that it read, what it could not check, and if the part has more. The check keeps what was not checked with the part.
2. **DRF-FR-YBOV** A test is a statement about the behavior, as a specification is. A test that asserts something that a specification or the HLD denies is a difference. A behavior with no test is no drift, and it can be a suggestion (DRF-FR-OBXQ).
2. **DRF-FR-OBXQ** A **missing test** is a suggestion: one difference of the kind `missing_test` for a part, with a statement and 1 to 20 `behaviors`. The agent names a behavior only after it looked for a test of it. It is told that a missing test matters where a fault of the behavior costs money, data, or access, or breaks a promise that a user relies on, and that a behavior with no test alone is no reason. The answer `design` has the work that adds the tests, and no edit. The answer `built` says that no test is needed: it has no effect, and `decide_drift` stores it as `keep` (DRF-FR-JFGW).
   - *Why:* one entry for each part keeps the page for the differences.
2. **DRF-FR-ELTI** A behavior has a text, the id of its requirement or feature where it has one, a path, and a quote that stands in a specification or in the HLD, on the terms of DRF-FR-ZHQV. A `missing_test` has no side. A second one for the same part, and one in a check of the area `design`, is handled as a quote that does not match.
2. **DRF-FR-TRMT** The agent of a turn decides itself if it gives parts of the comparison to sub-agents of its own. Its one answer holds the result of all of them.
2. **DRF-FR-YGBV** The **confirm** step is one turn with a new session after each compare step that gave a difference. The agent tries to disprove each difference, and answers which ones stay, each with its id and with corrected text. A difference that it does not name is dropped, and a new one is refused.
2. **DRF-FR-CDVO** The check is saved after each part, with the differences of the part. They are visible to the author from then on.
2. **DRF-FR-WIDF** The input of each step holds the open items of the plan, and the question and the state of each earlier difference that is open, kept, or to plan, and of each planned one while a plan proposal waits for the author. A kept one whose quote no longer stands in its file is left out. The agent answers `same_as` with the id of an earlier difference in place of a second one.
2. **DRF-FR-BVEA** The check stores the ids that its agent answered with `same_as` as `known`. `known_open` counts the ones that are still open or **to plan**. `known_in` is the newest other check that holds one of them. A check with no new difference and with a `known_open` above zero did not find that the design is true, and each text about its end says so.
2. **DRF-FR-VTMV** A promise that is not built and that an open item of the plan holds is planned work, and no difference unless the request asks for it (DRF-FR-KMJK). The agent answers how many of them it saw, and the check adds them up as `planned`.

### A check of the area `design`
2. **DRF-FR-JDDW** The default agent does a check of this area in a turn of the Dashboard conversation. It has no run, takes no project slot, and needs no coding agent. The agent divides a large comparison itself (per `../tools/DLT-delegate-tasks-tool.md`), and it checks the results of its sub-agents before it reports them.
2. **DRF-FR-CKDX** `report_drift_check(check_id, request, parts, differences, ended)` stores what the agent compared. The first call of a turn with no `check_id` makes the check, except in a turn of DRF-FR-SZBL, whose check exists. Each later call adds to it, also one that names no check, so that a large comparison is saved step by step. A part names its features, its specifications, its state, and why it was not compared in full. `ended` closes the check.
2. **DRF-FR-AUSK** Each difference is validated alone, on the terms of a check of the area `built`, against the files of the active worktree. The answer names each one that was refused, with its problems. The others are stored. The agent can send a refused one again with the next call. One call takes at most 20 differences. One with the statement of a difference that is not settled is that difference. A name in a part that the project does not have is left out, and the answer names it.
2. **DRF-FR-EDXA** A call for a check of this area that ended opens it again, until the call or the turn ends it. So the agent goes on with its own check when the author asks for it in the conversation.
2. **DRF-FR-JSID** A side of the level `feature` names a plan item of the kind feature, epic, task, or defect. Its quote stands in the text of that item, which the application reads from the delivery source (per `DSR-delivery-source.md`). Where the plan cannot be read, such a difference is refused with `plan_unavailable`.
2. **DRF-FR-UVGJ** A requirement or a scenario of a feature is a promise. One that no specification holds is a difference of the kind `missing_work`, except where an open item of the plan holds it (DRF-FR-VTMV). So the author hears of it when nobody is going to do it. The agent is told that a dropped or shelved feature promises nothing.
2. **DRF-FR-GPXI** The application sets the `gap` of each `missing_work` with a quote of a feature from the delivery source. `closed`: the plan says that the feature is done, because its ticket is closed, or because each of its tasks is closed or merged. `no_task`: the feature is open, and the difference quotes no open task. Each other one has none: the promise stands in the HLD alone, or an open task holds it, or the feature is dropped or shelved. No agent gives a `gap`. A `closed` one stands first in its kind.
   - *Why:* a ticket can be closed by hand, with no pull request that delivered all of it, and the author then believes that it is done.
2. **DRF-FR-QEZN** A check of this area whose turn ends without `ended` is closed as `ended`, with the reason `turn_end`, and its parts with no result stay `waiting`. A restart of the application ends each such turn. A call with `ended` closes the check with `all_checked`, with `page_full` where it has 100 differences and a part is left, and with `turn_end` where a part still waits.
2. **DRF-FR-SZBL** `start_drift_check` with a check of this area in `continues` starts one turn of the default agent in place of a run. It gets the parts that are left and the differences of DRF-FR-WIDF. This turn counts as started by the author. Where it does not start, the new check is gone, and the operation answers with its error. An agent does not continue such a check with this operation: it is refused, because the agent reports to that check itself (DRF-FR-EDXA).

2. **DRF-FR-SZKJ** A check of the area `built` that a restart of the application stopped goes on by itself with its first part that is not finished, and one that the author paused waits for Continue (per `GRD-graduation.md` GRD-FR-DWAQ). A stopped or paused check blocks no other run and no other check.

### Limits
3. **DRF-FR-QDRM** One check gives at most 100 differences. The input of a compare step names how many are left. A part that has more says so, and it is then **partly checked**.
3. **DRF-FR-NYEK** The run ends when each part had its turn, when the check has 100 differences, or when the run reaches its total time limit (per `PSS-project-settings-storage.md` PSS-FR-RKTW). Each of these ends is `completed` where at least one part was checked, and `failed` otherwise. A part that the end interrupts stays `waiting`. The check stores the reason: `all_checked`, `page_full`, or `time_limit`.
3. **DRF-FR-LMSC** Each part has the state `waiting`, `checked`, `partly_checked`, or `not_checked`, the last one with a cause. The parts that are not `checked` are what a follow-up check continues.
3. **DRF-FR-SNGH** A compare or confirm turn that fails, also after DRF-FR-VQTA, sets its part to `not_checked`, and the check goes on with the next part. Three failed parts one after the other end the run `failed`. The differences that it found stay.

### A difference
4. **DRF-FR-OCRO** A **difference** has a question of one sentence, a statement of one sentence, 2 to 6 **sides**, a kind, two **answers**, and a recommendation. It can have a **decision** (DRF-FR-KUOZ). The statement says what is true now. For `missing_work` it is the promise, as one plain sentence that is true after the work, and the reason of the recommendation says that it is not there.
   - *Why:* the author chooses to build or to drop beside this sentence, so it must say what is built.
4. **DRF-FR-NZVF** A question has at most 300 characters, a statement and a consequence 600, a label 80, a reason 400, and a text for work 4000. A longer one is handled as a quote that does not match.
4. **DRF-FR-OOVH** A **side** names its level (`hld`, `feature`, `specification`, `code`, or `test`), its path, or its plan item for a `feature`, its line, its requirement or feature id where it has one, and a quote. A level that says nothing about the subject is a side with no path and no quote.
4. **DRF-FR-ZHQV** The application compares each quote with its file, with white space normalized and no word cut, and finds its line itself. The file is the one of the pinned commit, or the copied HLD file, and never the one that an agent can have changed in the checkout. A difference with a quote that the file does not hold is refused, and the answer is asked for once more (DRF-FR-VQTA). A difference that is then still wrong is dropped, and its part counts it in `dropped`.
4. **DRF-FR-LZMS** The two answers of each difference are `design` (the HLD, or the feature, is right) and `built` (what is built is right). Each one has a label, one or two sentences that say what follows for the author, and its **effect**: edits of HLD files, a text for new work, or both. A change of the text of a feature is a text for work. An answer with no effect is handled as a quote that does not match.
4. **DRF-FR-YBXV** An edit of an HLD file has a path, the old text, and the new text. The old text stands exactly once in the file. The empty old text adds the new text after a named heading. The edits of one answer apply one after the other. An edit that does not match is handled as a quote that does not match (DRF-FR-ZHQV).
4. **DRF-FR-MHQC** The edits of one answer leave each diagram that they change or add in a state that draws (per `../tools/PDM-propose-diagram-changes-tool.md` PDM-FR-HOQI and PDM-FR-KLQK). Edits that do not are handled as an edit that does not match, and the agent gets the reason. Where the file changed since then, so that the edits of an answer would break a diagram, `decide_drift` refuses the entry with `text_changed`.
4. **DRF-FR-XTBT** The kind of a difference is what it needs from the author. `old_text`: the author decided something newer than the text of the HLD. `missing_work`: the HLD or a feature promises something that is not built. `missing_test`: a suggestion on the terms of DRF-FR-OBXQ. `small`: a small difference on the terms of DRF-FR-TESQ. `your_call`: no decision explains the difference. The author gets them in the order `old_text`, `missing_work`, `missing_test`, `your_call`, `small`.
4. **DRF-FR-TESQ** A difference is `small` where the agent marks it as `minor`, it has a recommendation, neither answer edits the HLD, no side of the level `hld` or `feature` speaks, and the recommendation gives up no missing work. The agent marks a difference as `minor` only where a wrong choice costs nobody money, data, access, or a promise. The kind that the agent gives stays where one of these does not hold, and no agent gives `small` itself.
   - *Why:* the author confirms these together, with a short look at each one.
4. **DRF-FR-KUOZ** A difference is `old_text` only with a **decision** that the application proves: a commit that is the last change of a quoted text of the level `specification` or `code`, and that is newer than the last change of each quoted HLD text. The application reads both from the Git history of the pinned commit. The last change of a text is the commit from which on its file holds it; other white space and a move to another file are no change. An HLD text that is not committed is newer than each commit. The answer `built` also changes a quoted HLD text: with its edits, a file no longer holds the quote. Without this proof and this edit the kind becomes `your_call`.
   - *Why:* the author confirms this kind in one act, so a wrong one would change the design with no decision.
4. **DRF-FR-CRRV** In the area `design` the agent has no Git tool. The application then finds the last change of the quoted specification text itself, and proves it on the terms of DRF-FR-KUOZ.
4. **DRF-FR-FDKW** The decision has the name of the task whose run made the commit or whose pull request the commit merged, and the subject of the commit otherwise.
4. **DRF-FR-QBZE** Open differences of one check with the same decision and the same statement are one difference with the edits of all of them.

### The answers of the author
5. **DRF-FR-OKNP** `decide_drift(check_id, answers)` applies one answer to each named difference: `design`, `built`, `keep`, or `later`. Each entry holds the `basis` that the author saw. The answer of the operation names for each one `applied`, or `refused` with the error. A refusal stops no other entry.
5. **DRF-FR-ODFD** The `basis` is a hash of the statement, the answers, and their effects. An entry with an old basis, and one for a difference that is not open any more, is refused with `difference_changed`. One whose work is planned is refused with `already_planned`.
5. **DRF-FR-FGMR** An effect with edits writes them into the HLD files of the active worktree. The edits of one call to one file are one accepted proposal of `PCP-prompt-change-proposals.md` (PCP-FR-TFQW), on the terms of the main branch check. A proposal that waits on the file refuses the entry with `proposal_pending`, and an old text that is gone with `text_changed`. An entry whose edits do not all fit writes none of them.
5. **DRF-FR-BXQE** The error `text_changed` of an entry holds `by`: `answer` where the edits fit without the edits of other decided differences, and `other` in each other case.
5. **DRF-FR-KVRJ** `rewrite_drift(check_id, id)` asks for a new text of an open difference. It writes one comment for the agent alone into the Dashboard conversation, with the difference and the answers that changed the same HLD file, and it starts one turn of the default agent. In this turn `revise_drift` works for this difference, although no message of the author started it. The difference has `rewriting` until the turn ends, and a second call then starts no other turn. The new text gets a new `basis`, and it decides nothing.
   - *Why:* two answers of one check can edit the same sentence. After the first one, the second one would be refused for ever.
5. **DRF-FR-CXFU** A turn of DRF-FR-KVRJ that ends with no revision, one that a restart of the application lost, and one that does not start leave the difference as it was.
5. **DRF-FR-WKPN** An edit is **applied already** where its file holds the new text in exactly one place, and holds the old text nowhere outside it. The new text of an edit with an empty old text stands there as whole lines. Such an edit counts as written, and the file is not written again for it. An edit whose new text is empty is never applied already. An undo takes the edit back, except where another decided difference wrote it.
   - *Why:* the application can stop after it wrote the HLD file and before it stored the answer. The author then answers again.
5. **DRF-FR-JMAO** An effect with a text for work marks the difference as **to plan**. Nothing starts.
5. **DRF-FR-JFGW** `keep` says that the difference is wanted, with an optional reason. A later check gives it again only when the text of a side changed since then.
5. **DRF-FR-JBVR** `later` leaves the difference open.
5. **DRF-FR-AQZK** `question_drift(check_id, id)` changes an open `old_text`, `missing_work`, or `small` difference to `your_call`, for the case that the author does not agree with the proposed answer.
5. **DRF-FR-KNXC** `undo_drift(check_id, ids)` opens decided differences again. It takes back their HLD edits where the new text still stands in the file, the last one first, and refuses with `text_changed` otherwise. A text that stands in the file only as a part of a later answer does not stand there. A difference whose work is planned is refused with `already_planned`.
5. **DRF-FR-TASY** `plan_drift_work(check_id)` gives each difference that is **to plan** to the agent of the Dashboard conversation. It writes one comment for the agent alone, which starts one turn. The agent makes as few tasks as the work allows, puts the missing tests of one area of the product into one task or into the task that changes the same behavior, changes the text of a feature where the work says so, and proposes all of it in one plan proposal (per `MPR-map-plan-proposals.md` MPR-FR-SDHR). The differences are then `planned`. A turn that does not start leaves them **to plan**, and the operation answers with its error.
5. **DRF-FR-CWCD** Where that turn ends with no plan proposal and with no new row in one, the differences are **to plan** again. A turn that a restart of the application lost has ended.
5. **DRF-FR-ULOI** Only the surface of the author calls `decide_drift`, `undo_drift`, `question_drift`, `rewrite_drift`, and `plan_drift_work`. No tool of an agent reaches them.

### The end of a check
6. **DRF-FR-HAVS** When the run of a check of the area `built` that an agent started ends, the application writes one comment for the agent alone into the Dashboard conversation. It holds the id of the check, the request, the counts of each kind, `known_open`, `planned`, the reason of the end, and the count of the parts that are left. It starts one turn, in which the agent answers the author. A check that the author started or discarded starts no turn.
6. **DRF-FR-AOBZ** A turn that fails changes nothing in the check. Its differences wait in the decision inbox (per `DIB-decision-inbox.md`).

### State
7. **DRF-FR-YIMS** The checks live in the Factory state on the machine, and are never committed. The newest 50 checks and each check with a difference that is open, kept, or **to plan** or whose run did not end are kept.
7. **DRF-FR-DMRS** The state also holds, for each specification, the commit and the text hash of its last check of the area `built`: the last part that is `checked`, names it, and read it. `list_drift_checks` gives for each one if it was never checked, changed since then, or is unchanged.
7. **DRF-FR-VBVF** Each change of a check emits `"drift changed"`.
7. **DRF-FR-UNEL** Each operation and each step logs its start, its outcome, its duration, and its counts through `LGC-logging.md`. No record of this module holds a request, a question, a quote, an edit, or a reason. The `DEBUG` records of the agent of a run hold its task and its answer, as for each other run (per `../tools/EAC-execute-agent-cli.md` EAC-FR-32).

## Contract surface
### Tauri commands
- `"start drift check (request, continues)"` → `start_drift_check(request?, continues?)` → `DriftCheckSummary`. Invoked by `../ui/DRV-drift-review.md`, with the cause `author`.
- `"list drift checks"` → `list_drift_checks()` → `{ checks: DriftCheckSummary[], specifications: { path, state: "never" | "changed" | "unchanged" }[] }`. Invoked by `../ui/DRV-drift-review.md`, and in-process by `../tools/DRT-drift-tools.md`.
- `"read drift check (check_id)"` → `read_drift_check(check_id)` → `DriftCheck`. Invoked by `../ui/DRV-drift-review.md`, and in-process by `../tools/DRT-drift-tools.md`.
- `"decide drift (check_id, answers)"` → `decide_drift(check_id, answers: { id, answer, basis, reason? }[])` → `{ id, result: "applied" | "refused", error }[]`. Invoked by `../ui/DRV-drift-review.md`.
- `"question drift (check_id, id)"` → `question_drift(check_id, id)` → `DriftCheck`. Invoked by `../ui/DRV-drift-review.md`.
- `"undo drift (check_id, ids)"` → `undo_drift(check_id, ids)` → `{ id, result, error }[]`. Invoked by `../ui/DRV-drift-review.md`. The `error` of an entry is `{ code, message, by? }`, or null.
- `"rewrite drift (check_id, id)"` → `rewrite_drift(check_id, id)` → `DriftCheck`. Invoked by `../ui/DRV-drift-review.md`.
- `"plan drift work (check_id)"` → `plan_drift_work(check_id)` → `{ planned: integer }`. Invoked by `../ui/DRV-drift-review.md`.

### Events
- `"drift changed"` — payload `{ check_id, running: boolean, open: integer }`.

```
DriftCheckSummary {
  id, area,          // "design" | "built"
  request, cause, continues,
  run_id,            // null for a check of the area design
  state,             // "waiting" | "running" | "ended" | "failed" | "stopped": that of its run
  end,               // "all_checked" | "page_full" | "time_limit" | "turn_end" | null
  parts: { total, checked, left },
  open: { old_text, missing_work, missing_test, your_call, small },
  to_plan,           // count
  planned,           // count of the promises that open work holds (DRF-FR-VTMV)
  known_open,        // count (DRF-FR-BVEA)
  known_in,          // the id of the check that holds one of them, or null (DRF-FR-BVEA)
  started_at, ended_at
}
DriftCheck {
  summary: DriftCheckSummary,
  commit,            // the commit of the checkout
  parts: { title, feature_ids, specifications, code_paths, state, cause, dropped,
           not_checked: { what, why }[] }[],
  differences: Difference[]
}
Difference {
  id, kind,          // "old_text" | "missing_work" | "missing_test" | "your_call" | "small"
  question, statement,
  feature_ids,
  sides: { level, path, line, ref, quote }[],   // for a feature, ref is the plan item and path is null
  behaviors: { text, ref, path, quote }[],      // for missing_test, else empty
  gap,               // "closed" | "no_task" | null
  decision,          // { name, commit, at } | null
  answers: {
    design: { label, consequence, edits: HldEdit[], work },
    built:  { label, consequence, edits: HldEdit[], work }
  },                 // work is a text or null
  recommended,       // { answer: "design" | "built", reason } | null
  state,             // "open" | "decided" | "to_plan" | "planned" | "kept"
  answer, reason, decided_at,
  basis,
  rewriting          // boolean (DRF-FR-KVRJ)
}
HldEdit { path, heading, old, new }
```

Errors are typed: `no_project_open`, `request_invalid`, `unknown_check`, `unknown_difference`, `nothing_left`, `agent_unavailable`, `difference_changed`, `proposal_pending`, `text_changed`, `already_planned`, `nothing_to_plan`, `plan_unavailable`, and each error of the main branch check.

## Non-functional requirements
- A check of the area `built` costs one turn for its scope, and at most two turns for each part, beside the turns of DRF-FR-VQTA. A follow-up check has no scope turn.
- A check is advice. It blocks no run, no merge, and no approval.
- The answer of one turn stays below the result limit of `../tools/EAC-execute-agent-cli.md`, because it holds the differences of one part alone.
