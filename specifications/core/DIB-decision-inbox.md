# Decision inbox

**Spec code:** `DIB`
**HLD:** FA-7, FA-22

## Intent
The backend of the decision inbox: one list of everything in the Factory that waits for a decision of the author. It holds run questions, failed runs, the cost gate, questions about requests from outside, work that waits for a Go, merges that need the author, HLD hunks, differences of a drift check, queue and focus proposals of agents, and follow-ups that run agents propose. One feature is one item, from its approval to its start. A fact that asks for no decision is a reminder of the brief (per `FBR-factory-brief.md`) and never an item. The list puts first what blocks work. Each source feeds the list through one **inbound adapter**, so a new source of decisions adds one adapter and changes no other. The list is derived from the modules that own each decision, so it is never a second source of truth. The author can reject what an agent proposes and work that is not needed, with a reason that the default agent learns from. The desktop and the phone read the same list.

## Functional requirements
1. **DIB-FR-RPGJ** `list_factory_inbox()` derives the inbox from its sources on each call. It stores no inbox item and writes nothing.
1. **DIB-FR-YAIQ** The inbox is the union of its **inbound adapters**. An adapter reads one source and returns items of its own kinds. They are `run_questions` (run question), `failed_runs` (failed run), `cost_gate` (cost gate), `intake` (request question), `approvals` (go), `hld` (HLD hunk), `queue_proposals` (queue proposal), `focus_proposals` (focus proposal), `merges` (merge), `follow_ups` (follow-up), `conflicts` (conflict), and `drift` (drift).
1. **DIB-FR-BWMG** Each kind has exactly one adapter. An adapter stores nothing, writes nothing, and performs no decision. The core gives each item its group (DIB-FR-JBAS), its place in the order (DIB-FR-WQQN), and its id (DIB-FR-SHUT), so no adapter decides them.
1. **DIB-FR-VUWC** An adapter that cannot read its source contributes no item, and the call answers with the items of the other adapters. The failure logs one `WARN` record that names the adapter and the error kind, and no item name.
2. **DIB-FR-VRDP** A **run question** item exists for each item of `FOR-factory-orchestrator.md` in `awaiting_author`, and for each item whose run holds an open tool-form escalation (per `GXD-graduation-execution.md` GXD-FR-QPXW). It names the run, the item, and the agent that asked (per `GRD-graduation.md` GRD-FR-WKMD), and carries `live_until` while the escalation is live.
3. **DIB-FR-IJDO** A **failed run** item exists for each item in `failed` (per `FOR-factory-orchestrator.md` FOR-FR-BMDX). It names the run, the item, and the count of items that wait on that item.
4. **DIB-FR-NVLC** A **cost gate** item exists while the Factory is paused with the reason `cost_gate` (per `SPL-spend-and-limits.md`). It names each scope whose limit is reached.
4. **DIB-FR-HYGC** A **request question** item exists for each request of `FIN-factory-intake.md` whose thread holds a waiting question set. It names the request, its source in `from`, and the count of the questions. Its title is the title of the request, and its instant is the instant of the set.
5. **DIB-FR-OSKZ** A **go** item exists for each package of a plan proposal that holds a waiting row (per `MPR-map-plan-proposals.md`), and for each feature of the plan that has something to decide: an unpublished task, a task that is `proposed` or `scope_changed` and has a text, or a `ready` task that only the author starts.
5. **DIB-FR-RRRB** **Only the author starts** a `ready` item that is no accepted start (per `FOR-factory-orchestrator.md` FOR-FR-FJZW) and whose level is `step` or `batch`, or that waits after a discard at any level (FOR-FR-GCCA).
6. **DIB-FR-UJNE** A go item also exists for each defect with a text, and for each ad-hoc item, that is `scope_changed`, or `ready` where only the author starts it (DIB-FR-RRRB), and for each such defect that is `proposed`. A plan proposal with waiting rows outside each package makes one go item for those rows.
7. **DIB-FR-WLAM** A go item names the scope of its Go (per `FOR-factory-orchestrator.md`), the items to approve, the items that can start, and the count of tasks that are not in the plan. A feature with no task, in the plan or not, makes no item: the brief names it as work to plan.
7. **DIB-FR-LREH** A go item of a package says if the package makes a feature, a defect, or a task, and names the ticket that the package takes, if any. Where the thread of a request holds its proposal, `from` is the name of the source of that request.
7. **DIB-FR-HNCP** An item that is on the shelf, or that is delivered outside the Factory (per `FOR-factory-orchestrator.md` FOR-FR-DQWM), makes no go item, and no go item names it. An ad-hoc item whose task is archived makes none. A follow-up of its run and a merge of its run stay items.
8. **DIB-FR-OVFP** A **merge** item exists for each item in `awaiting_merge` whose merge state (per `FMR-factory-merge-rule.md`) needs the author: `not_green`, or `green` where the rule is `ask`. A `pending` state makes no item. It names the run, and carries the merge state, `review_verdict`, `review_count`, `proof_attached` (per `POD-proof-of-delivery.md`), and `pull_request_state`.
9. **DIB-FR-EIXK** An **HLD hunk** item exists for each proposal of `../tools/PPC-propose-prompt-changes-tool.md` to an HLD file that holds a hunk that waits for a decision. It names the file and the count of such hunks.
10. **DIB-FR-HEOW** A **queue proposal** item exists for each queue proposal of `FOR-factory-orchestrator.md` FOR-FR-STSU, and a **focus proposal** item for a focus proposal of `FBR-factory-brief.md`. Each names the agent and the change.
11. **DIB-FR-PGHP** A **follow-up** item exists for each follow-up in the state `proposed` of a run of a Factory item (per `RNF-run-notes-and-follow-ups.md`). It names the run, the item, and the follow-up id in `proposal_ref`. Its title is the title of the follow-up, and its instant is the instant of the follow-up.
11. **DIB-FR-QWEN** One **conflict** item exists while the project has an open conflict of `CFR-synthesis-conflicts.md`. It carries their count, the count of those with a suggestion, and the names of the other persons. Its instant is the instant of the oldest one.
11. **DIB-FR-UZID** A **drift** item exists for each drift check that holds an open difference or work to plan (per `DRF-drift-checks.md`). It names the check in `proposal_ref`, and carries the counts of its kinds. Its title is the request of the check, and its instant is that of its newest difference.
12. **DIB-FR-JBAS** Each item has a **group**: `blocks_work` for a run question, a failed run, and the cost gate; `approvals` for a request question, a go, an HLD hunk, a queue proposal, a focus proposal, a follow-up, a conflict, and a drift item; and `merges` for a merge.
13. **DIB-FR-WQQN** The list is ordered by group in the order of DIB-FR-JBAS, then by kind in this order: run question, failed run, cost gate, request question, go, HLD hunk, queue proposal, focus proposal, follow-up, conflict, drift, merge. Items of one kind that name an item of the focus come first. The others are ordered by the instant since which they wait, the oldest first.
13. **DIB-FR-FSBB** The instant of a go item is the newest instant of its proposal, its approval, and its unpublished tasks where one exists, and the instant of the call otherwise. The title of an HLD hunk item is the project-relative path of its HLD file. A go item of a package has the title of the feature row.
14. **DIB-FR-SHUT** Each item carries a stable `id` derived from its kind and its source, so the same decision keeps the same id from one call to the next.
15. **DIB-FR-ODMQ** The author decides each item through the operation that owns its source, and the item leaves the list when that source changes. `accept_inbox_recommendations` (DIB-FR-EEKX) calls those operations and adds no rule of its own.
15. **DIB-FR-ZAAZ** An item of the kinds HLD hunk, queue proposal, and focus proposal, and some follow-ups, carry a **recommendation**: the answer `accept` or `dismiss`, and one line with the reason. The answer is `accept`, because an agent proposes the item. A go of a plan proposal has one on the terms of DIB-FR-NPYY. A follow-up carries a recommendation only where its title equals that of an open plan item or an active task, and the answer is `dismiss`. Each other follow-up becomes work, so the author reads its text and decides on its page (per `../ui/DPR-dashboard-proposal-review.md` DPR-FR-OZTN).
15. **DIB-FR-MPTN** The reason of a queue proposal says what its change does, with the names of its items. An HLD hunk item carries no recommendation while the author holds a hunk of its proposal for a discussion.
15. **DIB-FR-MBPG** The `basis` of a recommendation is a hash of what its answer changes: the reason, and the hunks with their revisions, the steps, the focus, the rows of the plan proposal, or the follow-up. So a change that an agent makes after the author read the list is not accepted with it.
15. **DIB-FR-DWWK** No other item carries a recommendation: each other go, a merge, a run question, a request question, a failed run, a conflict, a drift item, and the cost gate always need a decision of their own.
15. **DIB-FR-NPYY** A go item of a plan proposal has the recommendation `dismiss` where the work of each of its waiting rows is over: a new task of a plan item that is `merged`, `dropped`, or delivered outside the Factory, or a change or a drop of a task that is not `active`. The reason names the work.
15. **DIB-FR-EEKX** `accept_inbox_recommendations(items)` applies the recommendation of each named item, one after the other, through the operation that owns it. Each entry names the item, the answer, and the `basis` that the author saw. The answer names the result of each: `applied`, or `refused` with the error. A refusal stops no other item. An item that has no such recommendation now is `refused` with `not_recommended`.
15. **DIB-FR-DPSC** The accept of an HLD hunk writes at the destination of its proposal (per `EDN-edit-destination.md` EDN-FR-FWKY). With none it is `refused` with `destination_required`, and the item stays.
15. **DIB-FR-GBVX** Only the author's surface calls `accept_inbox_recommendations` and `reject_inbox_item`. No agent tool reaches them.
15. **DIB-FR-XORQ** An item of the kinds go, HLD hunk, queue proposal, focus proposal, and follow-up carries `reject`: the count of tasks that a rejection archives, the count of plan items that it puts on the shelf, and a `basis`, which is a hash of what the item is about. No other kind carries it.
15. **DIB-FR-YYFM** `reject_inbox_item(id, basis, decided_at?)` rejects one item through the operations that own it. It refuses with `item_gone` where the list has no such item, or one with no `reject`, and with `item_changed` where the item has another `basis`. Such a refusal changes nothing.
15. **DIB-FR-TIMG** The rejection of an item that an agent proposed takes the proposal away: it rejects the waiting rows that a go of a plan proposal is about, declines the edits of an HLD hunk item, rejects the queue proposal or the focus proposal, and dismisses the follow-up.
15. **DIB-FR-AHJO** The rejection of a go of the plan puts each task and defect that the item names on the shelf, with the reason as the note. It then archives each task that is not in the plan. The feature itself, its approval, and its other tasks stay. The task of an ad-hoc item is archived.
    - *Why:* the author can restore an archived task and take an item off the shelf, so no rejection loses work.
15. **DIB-FR-VDFX** A rejection that stops in the middle keeps what is done, writes the entry of DIB-FR-LQZG for that part, and answers with the error of the operation that stopped. The item then names what is left, so the same act continues.
15. **DIB-FR-LQZG** A rejection is one act of the author with one entry in the decision record, with the outcome `refused` and the reason (per `CTL-conversation-timeline.md` CTL-FR-YLZL). A dismissal of a go through `accept_inbox_recommendations` does the same, with no reason.
16. **DIB-FR-YWOK** `"factory inbox changed"` is emitted after each `"factory changed"`, `"graduation run changed"`, `"hld index changed"`, `"intake changed"`, `"drift changed"`, `synthesis-conflicts-changed`, change of a plan proposal, and change of a proposal to an HLD file, where the derived list differs from the list of the last emission.
17. **DIB-FR-IJHY** Each call logs the count of items of each kind, the duration of each adapter, and its duration through `LGC-logging.md`. No record carries an item name, a question, or an agent message.
18. **DIB-FR-ECNU** `list_factory_inbox` refuses with `no_project_open` when no project is open, and logs the refusal.

## Contract surface
### Tauri commands
- `"accept inbox recommendations (items)"` → `accept_inbox_recommendations(items: { id, answer: "accept" | "dismiss", basis }[])` → `{ id, result: "applied" | "refused", error }[]`. Side effects: those of each decision. Invoked by `../ui/INB-decision-inbox.md`.
- `"reject inbox item (id, basis)"` → `reject_inbox_item(id, basis, decided_at?)` → nothing. `decided_at` holds the reason (per `CTL-conversation-timeline.md` CTL-FR-YLZL). Side effects: those of DIB-FR-TIMG and DIB-FR-AHJO. Errors `item_gone`, `item_changed`. Invoked by `../ui/INB-decision-inbox.md` and `../ui/DCC-decision-cards.md`.
- `"list factory inbox"` → `list_factory_inbox()` → `InboxItem[]`. Invoked by `../ui/INB-decision-inbox.md`, `../ui/DCC-decision-cards.md`, `../ui/DSH-dashboard.md`, and `../ui/GPR-gerald-presence.md`, and in-process by `../tools/FTL-factory-tools.md`.

### Events
- `"factory inbox changed"` — payload `{ count }` (DIB-FR-YWOK).

```
InboxItem {
  id,                // DIB-FR-SHUT
  kind,              // "run_question" | "failed_run" | "cost_gate" | "request_question" | "go" | "hld_hunk"
                     // | "queue_proposal" | "focus_proposal" | "follow_up" | "conflict" | "drift" | "merge"
  group,             // "blocks_work" | "approvals" | "merges"
  go,                // { scope: GoScope, approves: id[], starts: id[], without_task: integer, makes: "feature" | "defect" | "task" | null, ticket: integer | null } for a go, else absent; absent for rows outside each package (DIB-FR-UJNE)
  merge,             // MergeState of FMR-factory-merge-rule.md for a merge, else null
  recommendation,    // { answer: "accept" | "dismiss", reason, basis } | null
  reject,            // { archives: integer, shelves: integer, basis } where the author can reject it, else absent (DIB-FR-XORQ)
  title,             // the name of the item, the feature, the milestone, or the file it is about
  item_id,           // plan item id or ad-hoc item id, or null
  item_ids,          // the items it names, or empty
  feature_ids,       // names of the HLD parts that those items link
  run_id,            // or null
  proposal_ref,      // { kind: "plan" | "prompt" | "queue" | "focus" | "follow_up" | "drift", id, discussion_id? } | null (DIB-FR-PGHP); discussion_id for a plan proposal alone
  from,              // the name of the source of a request, or null (DIB-FR-HYGC, DIB-FR-LREH)
  request,           // { id, discussion_id, questions: integer } for a request question, else absent
  drift,             // { old_text, missing_work, your_call, small, to_plan: integer } for a drift item, else absent (DIB-FR-UZID)
  asked_by,          // agent id or agent profile name, or null
  waiting_count,     // items that wait on a failed run; else 0
  live_until,        // RFC 3339 UTC while the agent of a run question waits (DIB-FR-VRDP), else null
  since              // the instant since which it waits
}
```

Errors are typed: `no_project_open`, `not_recommended`, `item_gone`, `item_changed`, and each error of the operation that owns a decision.

This module reads `FOR-factory-orchestrator.md`, `GRD-graduation.md`, `SPL-spend-and-limits.md`, `MPR-map-plan-proposals.md`, the prompt change proposals of `PCP-prompt-change-proposals.md`, `HLI-hld-index.md`, `FIN-factory-intake.md`, `DRF-drift-checks.md`, and `POD-proof-of-delivery.md`.

## Non-functional requirements
- The list is derived from data that is on the machine, so it answers with no network request.
- A remote client reads the same list through the same operation, so the desktop and the phone never disagree about what waits.
