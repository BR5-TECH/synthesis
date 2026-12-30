# Factory brief

**Spec code:** `FBR`
**HLD:** FA-7, FA-9, FA-11

## Intent
The backend of the brief: the answer to the question "where are we?" for one project. The author can leave the Factory for days and must not have to remember its state or the short-term goals. The brief says what changed since the last visit, what runs, what waits for the author, what is stuck and why, and what comes next. The core makes it from data alone, with no AI and no network, so it is free, fast, and the same on each surface. It also holds the **focus**, the short-term goals of the project in the words of the author, and the reminders that are no decision. Out of scope: a decision of any kind, a forecast, and a view of several projects.

## Functional requirements
1. **FBR-FR-JZNK** `get_factory_brief(since?)` derives the brief from the modules that own each fact. It writes nothing, starts no agent turn, and sends no network request.
2. **FBR-FR-UENR** A part whose source cannot be read is `null` in the answer, and the other parts are returned. The failure logs one `WARN` record with the part and the error kind.
3. **FBR-FR-CJCH** The **journal** of a project is one append-only file beside the spend records of `SPL-spend-and-limits.md`. Each computation of `FOR-factory-orchestrator.md` FOR-FR-MDXF that changes the status of an item appends one record: the instant, the item id, the status before, and the status after. It stores the status `no_text` as `no_change_request`.
4. **FBR-FR-NHUT** The first computation of a project with no journal appends no record. An item that enters the plan has the status before `null`.
5. **FBR-FR-DFFE** When a project opens, a journal of more than 5000 records keeps its newest 5000. A line that cannot be read is skipped.
6. **FBR-FR-ESSI** `mark_factory_brief_seen(at)` stores the instant of the last visit in the Factory state of the machine. An instant before the stored one changes nothing.
7. **FBR-FR-AOZH** `since` of the answer is the argument where the call has one, the last visit otherwise, and 7 days before the call where the project has no last visit.
8. **FBR-FR-DFDH** `changed` holds one entry for each item with a journal record after `since`: the item id, the status before its first such record, and the status after its last one. An item whose two statuses are equal has no entry. The newest change comes first.
9. **FBR-FR-YVOR** `running` holds each item in `running` with its latest run (per `FOR-factory-orchestrator.md` FOR-FR-YIZH).
10. **FBR-FR-KPHD** `waits` holds the count of decision inbox items of each group and the first three items of the inbox (per `DIB-decision-inbox.md`).
11. **FBR-FR-UPPV** `stuck` holds each approved task, defect, and ad-hoc item in `waiting` whose **root blocker** does not move on its own. The root blocker is found along `waits_on`: an open external blocker, a Blocked status on the tracker, or an item that is `failed`, `awaiting_author`, `awaiting_merge`, `not_approved`, `no_text`, or `shelved`.
12. **FBR-FR-PBHB** `next` holds at most three items with a reason: `start` for a `ready` item that only the author starts (per `DIB-decision-inbox.md` DIB-FR-RRRB), `go` for a feature whose tasks wait for approval, and `plan` for a feature with no task, in the plan or not. Items of the focus come first, then the queue order.
13. **FBR-FR-YKKP** `next` holds no item that is on the shelf, delivered outside the Factory, or already an item of the decision inbox in `waits`.
13. **FBR-FR-VNVS** `maintainer` holds the actions of the Maintainer after `since`, newest first (per `MNT-maintainer.md` MNT-FR-HXMV).
14. **FBR-FR-RGAH** `outside` holds the commits that reached the default branch after `since` through no task of the Factory. It reads the first-parent history of the newest local copy of that branch, at most 200 commits, and leaves out the merge commit of each pull request of a task record.
15. **FBR-FR-GZBG** Each entry of `outside` holds the short commit id, the title, the instant, the pull request number where the title ends with one, and the HLD features that the HLD lines of its changed specifications name (per `HLI-hld-index.md` HLI-FR-WWII).
    - *Why:* the author also works outside the Factory, and a plan that does not see that work states a wrong state of the project.
16. **FBR-FR-HWAJ** `reminders` holds the counts of the HLD gap analysis (per `HLI-hld-index.md`), each feature with an unpublished task (per `FOR-factory-orchestrator.md`), each unread warning of a run agent (per `RNF-run-notes-and-follow-ups.md`), and each shelf entry whose date is today or earlier.
16. **FBR-FR-MWKJ** `reminders` also holds each feature of a GitHub plan whose status is `merged`, whose issue is open, and whose Project `Status` is not `Done`, as `features_to_close`. A feature that is delivered outside the Factory is not in it. The planning and the floor agent offer a row that closes it (per `FDS-factory-discussions.md`).
17. **FBR-FR-KWYU** `setup` names each role slot that is unset, with the agent that answers it now (per `FDS-factory-discussions.md` FDS-FR-DIKX).
18. **FBR-FR-BJEJ** The **focus** is one text of at most 500 characters and at most 10 plan item ids. The Factory settings store it (per `PSS-project-settings-storage.md`). `set_factory_focus(focus)` replaces it, and `null` removes it. It refuses a longer value with `focus_too_long`.
19. **FBR-FR-PBDD** The brief leaves out a focus item that the plan does not hold, and marks one that is `merged` or `dropped` as finished. The focus changes no order, no status, and no approval.
20. **FBR-FR-LIII** `record_focus_proposal(proposal)` keeps one **focus proposal** of an agent in the Factory state, with its agent and its comment. A newer proposal replaces an older one that waits. `decide_focus_proposal(proposal_id, decision)` stores the text on `accept`, writes nothing on `reject`, and removes the proposal.
21. **FBR-FR-IFPO** Only the author's surface calls `set_factory_focus`, `decide_focus_proposal`, and `mark_factory_brief_seen`. No agent tool reaches them.
22. **FBR-FR-MUUW** `"factory brief changed"` is emitted after a change of the focus or of a focus proposal. The other parts follow the events of the modules that own them.
23. **FBR-FR-JLVL** Each operation logs its outcome, its duration, and the count of entries of each part through `LGC-logging.md`. No record holds an item name, a commit title, or the text of the focus.
24. **FBR-FR-NDQR** Each operation refuses with `no_project_open` when no project is open, and logs the refusal.

## Contract surface
### Tauri commands
- `"get factory brief (since)"` → `get_factory_brief(since?)` → `FactoryBrief`. Invoked by `../ui/DSH-dashboard.md`, `../ui/PRL-project-line.md`, and `../ui/IMQ-implementation-queue.md`, and in-process by `../tools/FTL-factory-tools.md` and `FDS-factory-discussions.md`.
- `"mark factory brief seen (at)"` → `mark_factory_brief_seen(at)` → nothing. Invoked by `../ui/DSH-dashboard.md`.
- `"set factory focus (focus)"` → `set_factory_focus(focus)` → `FactoryBrief`. Invoked by `../ui/PRL-project-line.md`.
- `"decide focus proposal (proposal_id, decision)"` → `decide_focus_proposal(proposal_id, decision)` → `FactoryBrief`. Invoked by `../ui/FFL-factory-floor.md`.

### In-process
- `record_focus_proposal(proposal)` → `proposal_id`. Called by `../tools/FTL-factory-tools.md` only.
- `append_status_changes(changes)` → nothing. Called by `FOR-factory-orchestrator.md` only.

### Events
- `"factory brief changed"` — payload `{}`.

```
FactoryBrief {
  since,                 // RFC 3339 UTC
  focus,                 // { text, items: { item_id, finished }[] } | null
  focus_proposal,        // { id, text, item_ids, agent_id, comment_ref } | null
  changed,               // { item_id, before: Status | null, after: Status, at }[]
  running,               // { item_id, latest_run }[]
  waits,                 // { counts: { blocks_work, approvals, merges }, first: InboxItem[] }
  stuck,                 // { item_id, root: { kind: "item", item_id, status }
                         //   | { kind: "external", title, url } | { kind: "tracker_status", item_id } }[]
  next,                  // { item_id, reason: "start" | "go" | "plan", in_focus }[]
  outside,               // { commit, title, at, pull_request, feature_ids }[]
  maintainer,            // MaintainerAction[] (MNT-maintainer.md)
  reminders,             // { unplanned, changed_since_planned, off_hld_specifications,
                         //   change_sets: { item_id, count }[], notes: { run_id, note_id, item_id }[],
                         //   shelf_due: ShelfEntry[],
                         //   features_to_close: item_id[] }
  setup                  // { slot, agent_id }[]; agent_id: the agent that answers now, or null
}
```

Errors are typed: `no_project_open`, `focus_too_long`, `unknown_proposal`.

## Non-functional requirements
- The brief of a plan of several hundred items is ready fast enough to show with the Dashboard, with no separate wait.
- The journal and the last visit stay on the machine. The focus is shared with the team.
