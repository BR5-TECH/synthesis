# Decision inbox

**Spec code:** `DIB`
**HLD:** FA-7

## Intent
The backend of the decision inbox: one list of everything in the Factory that waits for the author. It holds run questions, failed runs, the cost gate, features and change requests to approve, approved work to start, follow-ups that run agents propose, merges, HLD hunks, queue proposals of agents, warnings of run agents, and the HLD gap reminder. The list puts first what blocks work. Each source feeds the list through one **inbound adapter**, so a new source of decisions adds one adapter and changes no other. The list is derived from the modules that own each decision, so it is never a second source of truth: the author decides an item where the work is, and the item leaves the list because its source changed. The desktop and the phone read the same list.

## Functional requirements
1. **DIB-FR-RPGJ** `list_factory_inbox()` derives the inbox from its sources on each call. It stores no inbox item and writes nothing.
1. **DIB-FR-YAIQ** The inbox is the union of its **inbound adapters**. An adapter reads one source and returns items of its own kinds. They are `run_questions` (run question), `failed_runs` (failed run), `cost_gate` (cost gate), `approvals` (feature, change request, batch start), `hld` (HLD hunk, HLD gaps), `queue_proposals` (queue proposal), `change_sets` (waiting change set), `merges` (merge), `follow_ups` (follow-up), and `agent_notes` (agent note).
1. **DIB-FR-BWMG** Each kind has exactly one adapter. An adapter stores nothing, writes nothing, and performs no decision. The core gives each item its group (DIB-FR-JBAS), its place in the order (DIB-FR-WQQN), and its id (DIB-FR-SHUT), so no adapter decides them.
1. **DIB-FR-VUWC** An adapter that cannot read its source contributes no item, and the call answers with the items of the other adapters. The failure logs one `WARN` record that names the adapter and the error kind, and no item name.
2. **DIB-FR-VRDP** A **run question** item exists for each item of `FOR-factory-orchestrator.md` in `awaiting_author`, and for each item whose run holds an open tool-form escalation (per `GXD-graduation-execution.md` GXD-FR-QPXW). It names the run, the item, and the agent that asked (per `GRD-graduation.md` GRD-FR-WKMD), and carries `live_until` while the escalation is live.
3. **DIB-FR-IJDO** A **failed run** item exists for each item in `failed` (per `FOR-factory-orchestrator.md` FOR-FR-BMDX). It names the run, the item, and the count of items that wait on that item.
4. **DIB-FR-NVLC** A **cost gate** item exists while the Factory is paused with the reason `cost_gate` (per `SPL-spend-and-limits.md`). It names each scope whose limit is reached.
5. **DIB-FR-OSKZ** A **feature** item exists for each plan proposal of `MPR-map-plan-proposals.md` that holds a waiting row. It also exists for each milestone that holds a feature in the approval state `proposed` or `scope_changed`, and names those features.
6. **DIB-FR-UJNE** A **change request** item exists for each feature that holds a task or a defect with a change request in the approval state `proposed` or `scope_changed`. It names those items. An ad-hoc item makes no change request item.
7. **DIB-FR-WLAM** A **batch start** item exists for each milestone that holds a `ready` item whose autonomy level is `step` or `batch`. It names those items. A `ready` item at the level `next_gate` makes no item, because the orchestrator starts it.
7. **DIB-FR-HNCP** An item delivered outside the Factory (per `FOR-factory-orchestrator.md` FOR-FR-DQWM) makes no feature item, no change request item, and no batch start item, and no such item names it.
8. **DIB-FR-OVFP** A **merge** item exists for each item in `awaiting_merge`: an item that waits for the pull request of its latest run to merge. It names the run, and carries `review_verdict`, `review_count`, `proof_attached` (per `POD-proof-of-delivery.md`), and `pull_request_state` (`open`, `closed`, or null) from the run record. Items of other kinds leave these fields out.
9. **DIB-FR-EIXK** An **HLD hunk** item exists for each proposal of `../tools/PPC-propose-prompt-changes-tool.md` to an HLD file that holds a hunk that waits for a decision. It names the file and the count of such hunks.
10. **DIB-FR-HEOW** A **queue proposal** item exists for each queue proposal of `FOR-factory-orchestrator.md` FOR-FR-STSU. It names the agent and the change.
11. **DIB-FR-VTNS** One **HLD gaps** item exists while the gap analysis of `HLI-hld-index.md` HLI-FR-KMWT holds an unplanned feature or a feature changed since planned. It names both counts, and the count of `off_hld_specifications` (per HLI-FR-SQWE) where that is not zero. That count alone makes no item. It is a reminder and blocks nothing.
11. **DIB-FR-PGHP** A **follow-up** item exists for each follow-up in the state `proposed` of a run of a Factory item (per `RNF-run-notes-and-follow-ups.md`). It names the run, the item, and the follow-up id in `proposal_ref`. Its title is the title of the follow-up, and its instant is the instant of the follow-up.
11. **DIB-FR-OTGI** An **agent note** item exists for each note of the level `warning` in the state `new` of a run of a Factory item (per `RNF-run-notes-and-follow-ups.md`). It names the run, the item, and the note id in `proposal_ref`. Its title is the first 120 characters of the note text, and its instant is that of the note.
11. **DIB-FR-VBRZ** A **waiting change set** item exists for each feature with an unpublished change request that has no task (per `FOR-factory-orchestrator.md` FOR-FR-OBVS). It names the feature, its title is the name of the feature, `waiting_count` is the count of those change requests with no task, and its instant is the instant of the call. It is a reminder and blocks nothing.
12. **DIB-FR-JBAS** Each item has a **group**: `blocks_work` for a run question, a failed run, and the cost gate; `approvals` for a feature, a change request, a batch start, an HLD hunk, a queue proposal, and a follow-up; `merges` for a merge; and `reminders` for the HLD gaps, a waiting change set, and an agent note.
13. **DIB-FR-WQQN** The list is ordered by group in the order of DIB-FR-JBAS, then by kind in this order: run question, failed run, cost gate, feature, change request, batch start, HLD hunk, queue proposal, follow-up, merge, HLD gaps, waiting change set, agent note. Items of one kind are ordered by the instant since which they wait, the oldest first.
13. **DIB-FR-FSBB** The instant of a feature, change request, or batch start item is its approval instant where one exists, and the instant of the call otherwise. The title of an HLD hunk item is the project-relative path of its HLD file. A plan proposal item has an empty title.
14. **DIB-FR-SHUT** Each item carries a stable `id` derived from its kind and its source, so the same decision keeps the same id from one call to the next.
15. **DIB-FR-ODMQ** No item carries an action that this module performs. The author decides each item through the operation that owns its source, and the item leaves the list when that source changes.
16. **DIB-FR-YWOK** `"factory inbox changed"` is emitted after each `"factory changed"`, `"graduation run changed"`, `"hld index changed"`, change of a plan proposal, and change of a proposal to an HLD file, where the derived list differs from the list of the last emission.
17. **DIB-FR-IJHY** Each call logs the count of items of each kind, the duration of each adapter, and its duration through `LGC-logging.md`. No record carries an item name, a question, or an agent message.
18. **DIB-FR-ECNU** `list_factory_inbox` refuses with `no_project_open` when no project is open, and logs the refusal.

## Contract surface
### Tauri commands
- `"list factory inbox"` → `list_factory_inbox()` → `InboxItem[]`. Invoked by `../ui/INB-decision-inbox.md` and `../ui/FRG-factory-region.md`, and in-process by `../tools/FTL-factory-tools.md`.

### Events
- `"factory inbox changed"` — payload `{ count }` (DIB-FR-YWOK).

```
InboxItem {
  id,                // DIB-FR-SHUT
  kind,              // "run_question" | "failed_run" | "cost_gate" | "feature" | "change_request"
                     // | "batch_start" | "hld_hunk" | "queue_proposal" | "follow_up" | "merge"
                     // | "hld_gaps" | "change_set" | "agent_note"
  group,             // "blocks_work" | "approvals" | "merges" | "reminders"
  title,             // the name of the item, the feature, the milestone, or the file it is about
  item_id,           // plan item id or ad-hoc item id, or null
  item_ids,          // the items it names, or empty
  feature_ids,       // HLD feature ids that those items cite
  run_id,            // or null
  proposal_ref,      // { kind: "plan" | "prompt" | "queue" | "follow_up" | "note", id } | null;
                     //   a follow-up and an agent note name their id here (DIB-FR-PGHP, DIB-FR-OTGI)
  asked_by,          // agent id or agent profile name, or null
  waiting_count,     // items that wait on a failed run, or the change requests of a change set; else 0
  live_until,        // RFC 3339 UTC while the agent of a run question waits (DIB-FR-VRDP), else null
  since              // the instant since which it waits
}
```

Errors are typed: `no_project_open`.

This module reads `FOR-factory-orchestrator.md`, `GRD-graduation.md`, `SPL-spend-and-limits.md`, `MPR-map-plan-proposals.md`, the prompt change proposals of `PCP-prompt-change-proposals.md`, `HLI-hld-index.md`, and `POD-proof-of-delivery.md`.

## Non-functional requirements
- The list is derived from data that is on the machine, so it answers with no network request.
- A remote client reads the same list through the same operation, so the desktop and the phone never disagree about what waits.
