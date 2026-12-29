# Drift checks

**Spec code:** `DRF`
**HLD:** FA-22

## Intent
The HLD states what the system must be, the specifications state what is built, and the code is what runs. With time the three move apart. A **drift check** finds where they do not agree. It is a job for a coding agent, and it is first of all a tool of the default agent: a request in natural language goes in, and structured **differences** come out. The application sorts the differences by what they need from the author, so that the author can decide them in three short steps (per `../ui/DRV-drift-review.md`). One check gives a limited set of differences, and a follow-up check continues where it stopped. A check changes nothing and blocks nothing. Out of scope: the comparison of a merged item with the HLD, which `RCN-reconcile.md` owns, and a check that starts on a schedule.

## Functional requirements
### Start
1. **DRF-FR-KYLE** `start_drift_check(request, continues, cause)` makes one check and enqueues one **drift run** (per `GRD-graduation.md` GRD-FR-VVZH). `request` is free text of 1 to 4000 characters that says what to compare and what to leave out. It names HLD features, specifications, or paths only where the caller knows them.
1. **DRF-FR-RBJE** `cause` is `author` or `agent`. It is stored with the check and logged. It changes nothing in the work of the check.
1. **DRF-FR-IPTN** `continues` names an earlier check. The new check takes the parts that the earlier one did not finish (DRF-FR-LMSC), in their order, and has no scope step. A part whose files all are gone is left out. Its `request` is that of the earlier check where the caller gives none.
1. **DRF-FR-VGRB** The start refuses with `no_project_open`, `request_invalid`, `unknown_check`, `nothing_left` where the earlier check has no part to continue, and `agent_unavailable` with the cause where no agent resolves for the `drift_check` stage (per `AIC-agentic-integrations.md` AIC-FR-HOCA).
1. **DRF-FR-TYFD** A drift run reads a disposable checkout at the commit that the active worktree has checked out when the run is first dispatched. The HLD files of the project (per `HLI-hld-index.md` HLI-FR-MNWL) are then copied into it from the active worktree.
   - *Why:* the corrections of the HLD from the last check are often not committed when the next check starts.

### The steps of a check
2. **DRF-FR-XQZZ** The **scope** step is one turn. The agent answers the request with an ordered list of 1 to 200 **parts**. A part has a title, HLD feature ids, at most 8 specification paths, and code paths. The parts where a difference can do the most harm stand first.
2. **DRF-FR-EUAP** The application refuses an answer that names a feature or a path that does not exist, or a part with more than 8 specifications. The refusal names each problem, and the turn is corrected once (per `../ai/GRL-graduation-loop.md` GRL-FR-QKDC).
2. **DRF-FR-GHUJ** The **compare** step is one turn with a new session for each part, one after the other. The agent compares the HLD, the specifications, and the code of the part, and answers with its differences, the paths that it read, and what it could not check.
2. **DRF-FR-YGBV** The **confirm** step is one turn with a new session after each compare step that gave a difference. The agent tries to disprove each difference, and answers which ones stay, and with which corrected text. A difference that it does not name is dropped.
2. **DRF-FR-CDVO** The check is saved after each part, with the differences of the part. They are visible to the author from then on.
2. **DRF-FR-WIDF** The input of each step holds the open items of the plan, and the question and the state of each earlier difference that is open or kept. The agent answers `same_as` with the id of an earlier difference in place of a second one. Work that an open item of the plan holds is no difference.

### Limits
3. **DRF-FR-QDRM** One check gives at most 100 differences. The input of a compare step names how many are left. A part that has more says so, and it is then **partly checked**.
3. **DRF-FR-NYEK** The run ends when each part is checked, when the check has 100 differences, or when the run reaches its total time limit (per `PSS-project-settings-storage.md` PSS-FR-RKTW). Each of these ends is `completed` where at least one part was checked. The check stores the reason: `all_checked`, `page_full`, or `time_limit`.
3. **DRF-FR-LMSC** Each part has the state `waiting`, `checked`, `partly_checked`, or `not_checked`, the last one with a cause. The parts that are not `checked` are what a follow-up check continues.
3. **DRF-FR-SNGH** A compare or confirm turn that fails sets its part to `not_checked`, and the check goes on with the next part. Three failed parts one after the other end the run `failed`. The differences that it found stay.

### A difference
4. **DRF-FR-OCRO** A **difference** has a question of one sentence, a statement of one sentence that says what is true now, 2 to 6 **sides**, a kind, two **answers**, and a recommendation. It can have a **decision** (DRF-FR-KUOZ).
4. **DRF-FR-OOVH** A **side** names its level (`hld`, `specification`, or `code`), its path, its line, its requirement or feature id where it has one, and a quote. A level that says nothing about the subject is a side with no path and no quote.
4. **DRF-FR-ZHQV** The application compares each quote with its file in the checkout, with white space normalized. A difference with a quote that the file does not hold is refused, and the turn is corrected once. A difference that is then still wrong is dropped, and its part counts it in `dropped`.
4. **DRF-FR-LZMS** The two answers of each difference are `design` (the HLD is right) and `built` (what is built is right). Each one has a label, one or two sentences that say what follows for the author, and its **effect**: edits of HLD files, a text for new work, or both.
4. **DRF-FR-YBXV** An edit of an HLD file has a path, the old text, and the new text. The old text stands exactly once in the file. The empty old text adds the new text after a named heading. An edit that does not match is handled as a quote that does not match (DRF-FR-ZHQV).
4. **DRF-FR-XTBT** The kind of a difference is what it needs from the author. `old_text`: the author decided something newer than the text. `missing_work`: the HLD promises something that is not built. `your_call`: no decision explains the difference.
4. **DRF-FR-KUOZ** A difference is `old_text` only with a **decision** that the application proves: a commit that changed a side of the level `specification` or `code`, and that is newer than the last change of the quoted HLD text. The application reads both from the Git history of the checkout. Without this proof the kind becomes `your_call`.
   - *Why:* the author confirms this kind in one act, so a wrong one would change the design with no decision.
4. **DRF-FR-FDKW** The decision has the name of the task whose run made the commit (per `HLI-hld-index.md` HLI-FR-YBBI), and the subject of the commit otherwise.
4. **DRF-FR-QBZE** Differences with the same decision and the same statement are one difference with the edits of all of them.

### The answers of the author
5. **DRF-FR-OKNP** `decide_drift(check_id, answers)` applies one answer to each named difference: `design`, `built`, `keep`, or `later`. Each entry holds the `basis` that the author saw. The answer of the operation names for each one `applied`, or `refused` with the error. A refusal stops no other entry.
5. **DRF-FR-ODFD** The `basis` is a hash of the statement, the answers, and their effects. An entry with an old basis is refused with `difference_changed`.
5. **DRF-FR-FGMR** An effect with edits writes them into the HLD files of the active worktree. The edits of one call to one file are one accepted proposal of `PCP-prompt-change-proposals.md`, on the terms of the main branch check. A proposal that waits on the file refuses the entry with `proposal_pending`, and an old text that is gone with `text_changed`.
5. **DRF-FR-JMAO** An effect with a text for work marks the difference as **to plan**. Nothing starts.
5. **DRF-FR-JFGW** `keep` says that the difference is wanted, with an optional reason. A later check gives it again only when the text of a side changed since then.
5. **DRF-FR-JBVR** `later` leaves the difference open.
5. **DRF-FR-AQZK** `question_drift(check_id, id)` changes an open `old_text` or `missing_work` difference to `your_call`, for the case that the author does not agree with the proposed answer.
5. **DRF-FR-KNXC** `undo_drift(check_id, ids)` opens decided differences again. It takes back their HLD edits where the new text still stands in the file, and refuses with `text_changed` otherwise. A difference whose work is planned is refused with `already_planned`.
5. **DRF-FR-TASY** `plan_drift_work(check_id)` gives each difference that is **to plan** to the agent of the Dashboard conversation. It writes one comment for the agent alone, which starts one turn. The agent makes as few tasks as the work allows, and proposes them in one plan proposal (per `MPR-map-plan-proposals.md` MPR-FR-SDHR). The differences are then `planned`.
5. **DRF-FR-CWCD** Where that turn ends with no plan proposal, the differences are **to plan** again.
5. **DRF-FR-ULOI** Only the surface of the author calls `decide_drift`, `undo_drift`, `question_drift`, and `plan_drift_work`. No tool of an agent reaches them.

### The end of a check
6. **DRF-FR-HAVS** When the run of a check that an agent started ends, the application writes one comment for the agent alone into the Dashboard conversation. It holds the request, the counts of each kind, the reason of the end, and the count of the parts that are left. It starts one turn, in which the agent answers the author.
6. **DRF-FR-AOBZ** A turn that fails changes nothing in the check. Its differences wait in the decision inbox (per `DIB-decision-inbox.md`).

### State
7. **DRF-FR-YIMS** The checks live in the Factory state on the machine, and are never committed. The newest 50 checks and each check with an open or a kept difference are kept.
7. **DRF-FR-DMRS** The state also holds, for each specification, the commit and the text hash of its last check. `list_drift_checks` gives for each one if it was never checked, changed since then, or is unchanged.
7. **DRF-FR-VBVF** Each change of a check emits `"drift changed"`.
7. **DRF-FR-UNEL** Each operation and each step logs its start, its outcome, its duration, and its counts through `LGC-logging.md`. No record holds a request, a question, a quote, an edit, or a reason.

## Contract surface
### Tauri commands
- `"start drift check (request, continues)"` → `start_drift_check(request?, continues?)` → `DriftCheckSummary`. Invoked by `../ui/DRV-drift-review.md`, with the cause `author`.
- `"list drift checks"` → `list_drift_checks()` → `{ checks: DriftCheckSummary[], specifications: { path, state: "never" | "changed" | "unchanged" }[] }`. Invoked by `../ui/DRV-drift-review.md`, and in-process by `../tools/DRT-drift-tools.md`.
- `"read drift check (check_id)"` → `read_drift_check(check_id)` → `DriftCheck`. Invoked by `../ui/DRV-drift-review.md`, and in-process by `../tools/DRT-drift-tools.md`.
- `"decide drift (check_id, answers)"` → `decide_drift(check_id, answers: { id, answer, basis, reason? }[])` → `{ id, result: "applied" | "refused", error }[]`. Invoked by `../ui/DRV-drift-review.md`.
- `"question drift (check_id, id)"` → `question_drift(check_id, id)` → `DriftCheck`. Invoked by `../ui/DRV-drift-review.md`.
- `"undo drift (check_id, ids)"` → `undo_drift(check_id, ids)` → `{ id, result, error }[]`. Invoked by `../ui/DRV-drift-review.md`.
- `"plan drift work (check_id)"` → `plan_drift_work(check_id)` → `{ planned: integer }`. Invoked by `../ui/DRV-drift-review.md`.

### Events
- `"drift changed"` — payload `{ check_id, running: boolean, open: integer }`.

```
DriftCheckSummary {
  id, request, cause, continues, run_id,
  state,             // "waiting" | "running" | "ended" | "failed" | "stopped"
  end,               // "all_checked" | "page_full" | "time_limit" | null
  parts: { total, checked, left },
  open: { old_text, missing_work, your_call },
  to_plan,           // count
  started_at, ended_at
}
DriftCheck {
  summary: DriftCheckSummary,
  commit,            // the commit of the checkout
  parts: { title, feature_ids, specifications, code_paths, state, cause, dropped }[],
  differences: Difference[]
}
Difference {
  id, kind,          // "old_text" | "missing_work" | "your_call"
  question, statement,
  feature_ids,
  sides: { level, path, line, ref, quote }[],
  decision,          // { name, commit, at } | null
  answers: {
    design: { label, consequence, edits: HldEdit[], work },
    built:  { label, consequence, edits: HldEdit[], work }
  },                 // work is a text or null
  recommended,       // { answer: "design" | "built", reason } | null
  state,             // "open" | "decided" | "to_plan" | "planned" | "kept"
  answer, reason, decided_at,
  basis
}
HldEdit { path, heading, old, new }
```

Errors are typed: `no_project_open`, `request_invalid`, `unknown_check`, `unknown_difference`, `nothing_left`, `agent_unavailable`, `difference_changed`, `proposal_pending`, `text_changed`, `already_planned`, `nothing_to_plan`, and each error of the main branch check.

## Non-functional requirements
- A check costs one turn for its scope, and at most two turns for each part. A follow-up check has no scope turn.
- A check is advice. It blocks no run, no merge, and no approval.
- The answer of one turn stays below the result limit of `../tools/EAC-execute-agent-cli.md`, because it holds the differences of one part alone.
