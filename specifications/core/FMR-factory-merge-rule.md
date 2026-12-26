# Factory merge rule

**Spec code:** `FMR`
**HLD:** FA-5, FA-18

## Intent
The backend that merges the pull request of a Factory task, on the decision of the author or on a rule that the author set. A project has one **merge rule**, and a feature can have its own. With **Ask me**, each merge waits for the author. With **Merge when green**, code of the core merges a pull request that passes each check of this module, so finished work does not wait for a click that decides nothing. A pull request that is not green goes to the author with the reasons. An agent never merges, and no text of a comment or a review takes part in the decision. Out of scope: the repair of a pull request, which is `AWK-assisted-work.md`, and a merge of work that is not a Factory item.

## Functional requirements
1. **FMR-FR-LXII** The merge rule is `ask` or `when_green`. The project rule is in the Factory settings and is `ask` where unset (per `PSS-project-settings-storage.md`). A feature can have its own rule. An item takes the rule of its feature, and the project rule otherwise.
2. **FMR-FR-FJRP** `set_factory_merge_rule(scope, rule)` stores the rule of the project or of one feature. A `null` rule removes the rule of a feature. It refuses an item that is not a feature with `not_a_feature`.
3. **FMR-FR-FZHU** The rule that is stored at the moment of a merge applies. A change to `ask` stops each automatic merge that has not been sent.
4. **FMR-FR-FWGM** Each item in `awaiting_merge` has a **merge state**, computed by a pure function of its run record and the last watch read of `AWK-assisted-work.md` AWK-FR-QZLN. It is `green`, `pending`, or `not_green`, with the list of its reasons.
5. **FMR-FR-XANN** The state is `green` only where all of these hold: the last review verdict is `ready`; the head has at least one check, and each check passed; no entry of `behaviors` is not clear; no reviewer's newest decision asks for changes; GitHub reports that nothing blocks the merge; and the head is the commit that the application pushed last.
6. **FMR-FR-RXVB** The state is `pending` where the only reasons are `checks_pending`, `mergeability_unknown`, and `assistance_works`. A reason `check_failed`, `conflict`, or `branch_behind` counts as `assistance_works` while an attempt of assisted work repairs it or can still start for it.
7. **FMR-FR-FKHC** Each other reason makes the state `not_green`: `review_not_ready`, `no_checks`, `check_failed`, `checks_unreadable`, `behavior_unclear`, `changes_requested`, `conflict`, `branch_behind`, `head_moved`, `blocked_by_github`, `merge_refused`, `no_pull_request`, and `pull_request_closed`.
8. **FMR-FR-SBHQ** A fact that the application could not read is never taken as passed. No watch read yet gives `pending` with `mergeability_unknown`.
9. **FMR-FR-NSTX** After each watch read, the module merges each item whose rule is `when_green` and whose state is `green`. It needs no window for this (per `RPR-run-pull-request.md` RPR-FR-ZGIX). While the Factory is paused, it merges nothing on its own, except where the reason of the pause is `cost_gate`.
   - *Why:* a merge spends nothing, but an author who pauses wants the Factory to stop.
10. **FMR-FR-VQLT** Each merge names the head commit that the state was computed for. Where the head on GitHub differs, GitHub refuses the merge, and the module reads the pull request again.
11. **FMR-FR-FQVU** The module sends at most one automatic merge for one head commit that GitHub answers. A refusal of GitHub, also of the token, gives the reason `merge_refused` with the message of GitHub, until the head changes or the author merges. A request with no answer is sent again after the next watch read, for the same head.
12. **FMR-FR-QHIS** `merge_factory_item(item_id, expected_head, accept_reasons)` merges on the decision of the author, whatever the rule. It refuses an item that is not `awaiting_merge` with its status, a head that differs with `head_moved`, and a state that is not `green` with `not_green` and the reasons, unless `accept_reasons` names each of them.
13. **FMR-FR-BFAO** The method is the first one that the repository allows, in this order: squash, merge commit, rebase. Where the token cannot read which methods the repository allows, the module tries them in this order until GitHub allows one. The module enables no auto-merge of GitHub, forces nothing, and overrides no branch protection.
14. **FMR-FR-LFBJ** After a merge that GitHub accepts, the module reads the pull request state at once, on the terms of `RPR-run-pull-request.md` RPR-FR-ONCM. The item becomes `merged` on the terms of `FOR-factory-orchestrator.md` FOR-FR-FASX.
15. **FMR-FR-HXTN** The task record keeps how the merge was made: `rule` or `author`, the head commit, the instant, and the reasons that the author accepted.
16. **FMR-FR-PLFL** After a restart, the module sends no merge before a new watch read. A merge that GitHub made before the restart shows as `merged` at that read.
17. **FMR-FR-KDIX** Only the author's surface calls `set_factory_merge_rule` and `merge_factory_item`. No agent tool reaches them, and no agent text is an input of the merge state.
18. **FMR-FR-AEPS** Each computed change of a merge state, each merge, and each refusal logs one record through `LGC-logging.md` with the item id, the pull request number, the rule, and the reason codes. No record holds a token, a title, or a message of a person.
19. **FMR-FR-RNPS** Each operation refuses with `no_project_open` when no project is open, and logs the refusal.

## Contract surface
### Tauri commands
- `"set factory merge rule (scope, rule)"` → `set_factory_merge_rule(scope, rule)` → `FactoryState` of `FOR-factory-orchestrator.md`. Invoked by `../ui/SET-project-settings.md` and `../ui/BTD-batch-decision.md`.
- `"merge factory item (item_id, expected_head, accept_reasons)"` → `merge_factory_item(item_id, expected_head, accept_reasons)` → `FactoryItem` of `FOR-factory-orchestrator.md`. Side effects: the pull request on GitHub, the run record, and the task record. Invoked by `../ui/MGD-merge-decision.md`.

### In-process
- `merge_state_of(run)` → `MergeState`. Called by `FOR-factory-orchestrator.md` and `DIB-decision-inbox.md`.
- `merge_when_green()` → nothing. Called after each watch read of `AWK-assisted-work.md`.

```
MergeRule = "ask" | "when_green"
MergeRuleScope = { kind: "project" } | { kind: "item", item_id }   // the item is a feature (FMR-FR-FJRP)
MergeState {
  state,            // "green" | "pending" | "not_green"
  head,             // the commit that the state was computed for, or null
  reasons,          // { code: MergeReason, detail: string | null }[]
  rule              // the rule that applies to the item now
}
MergeReason =
  | "checks_pending" | "mergeability_unknown" | "assistance_works"
  | "review_not_ready" | "no_checks" | "check_failed" | "checks_unreadable"
  | "behavior_unclear" | "changes_requested" | "conflict" | "branch_behind"
  | "head_moved" | "blocked_by_github" | "merge_refused"
  | "no_pull_request" | "pull_request_closed"
```

Errors are typed: `no_project_open`, `unknown_item`, `not_a_feature`, `not_awaiting_merge`, `not_green`, `head_moved`, `merge_refused`, `github_rate_limited`, and `no_github_token`.

## Non-functional requirements
- The module adds no timer and no read of its own: it works on the reads that the watch of a pull request makes.
- Every behavior that needs GitHub is exercisable with a stub of the GitHub operations.
