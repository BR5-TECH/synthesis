# Reconcile

**Spec code:** `RCN`
**HLD:** FA-9, FA-15

## Intent
The backend of the Reconcile stage of the Factory. The HLD states the target state, and merged work can move away from it: a run question gets an answer that is a design decision, a feature is built in a way that the HLD does not say, or an item is built that cites no HLD feature. After each merge of a Factory pull request, Reconcile compares the delivered work with the HLD and lists **findings**. An agent in the `reconcile` role slot proposes HLD hunks, and the author decides each one. Reconcile never changes the HLD or the plan itself. Out of scope: the HLD gap analysis of unplanned features, which `HLI-hld-index.md` owns, the comparison of the HLD with the code, which `DRF-drift-checks.md` owns, and the surface that shows the findings (`../ui/RCT-reconcile-tab.md`).

## Functional requirements
1. **RCN-FR-EBQW** Each item that becomes `merged` through the merge of its pull request (per `FOR-factory-orchestrator.md` FOR-FR-FASX) is added to the **pending merges** of Reconcile, in the Factory state. The pending merges survive a restart.
2. **RCN-FR-EEIF** A **reconcile pass** covers each pending merge. A pass starts on its own when a merge is added and no pass is running, and on `start_reconcile()`. A merge that completes during a pass waits for the next pass.
3. **RCN-FR-NERN** A pass first makes the deterministic findings of RCN-FR-UJVB and RCN-FR-MUTP. Then it posts one comment of the Synthesis participant in the `reconcile` Factory discussion (per `FDS-factory-discussions.md` FDS-FR-WLNJ) that names the merged items, which starts one turn of the agent of the `reconcile` slot.
4. **RCN-FR-UJVB** A merged item that cites no HLD feature gets one finding of the kind `off_hld` (per the HLD feature FA-15). Its evidence holds the commits, the run, and whether the run has a proof of delivery.
5. **RCN-FR-MUTP** A merged item that cites an HLD feature whose text changed after the item was approved gets one finding of the kind `changed_since_planned` (per `HLI-hld-index.md`), with the feature id and the item ids.
6. **RCN-FR-TQFI** The reconcile turn reads the material of `FDS-factory-discussions.md` FDS-FR-SOHD: for each merged item, the run summary, the review verdicts, the answers of the decision ledger, the changed paths with their line counts, and the text of each HLD feature that it cites. It reads no proof of delivery page (per `POD-proof-of-delivery.md` POD-FR-DEGH).
7. **RCN-FR-HQEB** The reconcile turn proposes changes to an HLD file through `propose_prompt_changes`, bound to the HLD files of the project (per `../ai/CVL-conversation-loop.md` CVL-FR-PWEK). It has no tool that writes the HLD or the plan.
8. **RCN-FR-RXQO** Each proposal that the reconcile turn records on an HLD file gets one finding of the kind `hld_hunk`. The finding holds the proposal reference, the feature id where the proposal changes the text of one feature, the merged items that it rests on, and their evidence.
9. **RCN-FR-OKWL** A merged item of the pass that has no `off_hld` finding and no `hld_hunk` finding when the reconcile turn ends `delivered` is **in sync**. It gets no finding. The answer of `list_reconcile_findings` counts the items in sync of the last pass.
10. **RCN-FR-SSRC** A pass ends when the reconcile turn ends. A turn that fails, is cancelled, or is refused with `slot_agent_unavailable` ends the pass with its deterministic findings alone, and keeps its merges as pending, so the next pass covers them again.
11. **RCN-FR-MYZI** An `hld_hunk` finding is **open** while its proposal has an undecided hunk. It closes when the author decides each hunk of the proposal, through the decision path of the proposal (per `PCP-prompt-change-proposals.md`).
12. **RCN-FR-OMRR** `dismiss_reconcile_finding(id)` closes an `off_hld` finding (Keep off-HLD) or a `changed_since_planned` finding. It is refused with `not_dismissable` for an `hld_hunk` finding.
13. **RCN-FR-BAEO** A dismissed `changed_since_planned` finding calls `record_hld_review` with its items (per `FOR-factory-orchestrator.md` FOR-FR-ZNDW), so the gap analysis no longer reports them. It changes no approval.
14. **RCN-FR-GKGH** `list_reconcile_findings()` returns the open findings in the order `hld_hunk`, `off_hld`, `changed_since_planned`, then by the time of the merge, newest first, and the count of RCN-FR-OKWL. A closed finding is not returned.
15. **RCN-FR-YMXX** Each change of a finding emits `"reconcile findings changed"`. An `hld_hunk` finding that is open is also an item of the decision inbox (per `DIB-decision-inbox.md`).
16. **RCN-FR-VKUG** Reconcile writes no HLD file, no plan item, no edge, and no approval. A change to the HLD comes only from a hunk that the author accepts.
17. **RCN-FR-FUYK** The findings and the pending merges live in the Factory state on the machine. They are never committed.
18. **RCN-FR-SAWR** Each operation logs its start, its outcome, and the count of findings of each kind. No record holds HLD text, a proposal text, or an item name.

## Contract surface
### Tauri commands
- `"start reconcile"` → `start_reconcile()` → `{ started: boolean }`. `started` is false where a pass is running or no merge is pending. Errors `no_project_open`. Invoked by `../ui/RCT-reconcile-tab.md`.
- `"list reconcile findings"` → `list_reconcile_findings()` → `{ findings: Finding[], in_sync: number }`. Errors `no_project_open`. Invoked by `../ui/RCT-reconcile-tab.md`.
- `"dismiss reconcile finding (id)"` → `dismiss_reconcile_finding(id)` → `Finding[]`. Errors `no_project_open`, `finding_not_found`, `not_dismissable`. Invoked by `../ui/RCT-reconcile-tab.md`.

### Events
- `"reconcile findings changed"` — payload `{ open: number, running: boolean }`.

```
Finding {
  id,
  kind,               // "hld_hunk" | "off_hld" | "changed_since_planned"
  feature_id,         // string | null
  item_ids,           // the merged plan items that the finding rests on
  evidence: {
    commits,          // commit ids
    run_id,           // string | null
    has_proof,        // the run saved a proof of delivery
    answers           // { question, answer, pass }[] of the decision ledger
  },
  proposal_ref,       // { proposal_id, path } | null; hld_hunk alone
  merged_at           // RFC 3339 UTC, the latest merge it rests on
}
```

## Non-functional requirements
- A pass costs one agent turn, whatever the count of merges that it covers.
- A finding is advice to the author. It blocks no run, no merge, and no approval.
