# Factory tools

**Spec code:** `FTL`
**HLD:** FA-9, FA-14, FA-23

## Intent
The tools that a Factory agent uses in a Factory discussion (per `../core/FDS-factory-discussions.md`). The three HLD read tools belong to the agent of every discussion, so that each agent can compare the HLD with the plan. They are the Factory operations that the desktop uses, seen from an agent: the agent reads the state of the Factory, the decision inbox, the HLD, the spend, and the facts of a run, and it proposes changes to the work queue and the start of ready items. The author decides each proposal. The writes that need no decision are the actions of the Maintainer (per `../core/MNT-maintainer.md`): a pause of new runs, a message to a running agent, a restart of a live turn, and a hold of an item. Out of scope: an approval, the creation of an ad-hoc item, a start, a resume, an autonomy level, a limit, the merge of a pull request, and a write to a main branch. No tool of this set can do them, and no other tool of the conversation loop can do them either.

## Functional requirements
1. **FTL-FR-VMCA** The set is nineteen `rig` portable tools that conform to `TLC-tool-conventions.md` in full: `read_factory_brief`, `read_factory_state`, `read_factory_inbox`, `read_factory_spend`, `read_run_facts`, `propose_queue_change`, `propose_run_start`, `propose_focus`, `show_decisions`, `show_work_queue`, `pause_factory_runs`, `read_run_activity`, `message_run`, `restart_run_turn`, `hold_item`, `revise_follow_up`, and the HLD read tools `read_hld_feature`, `list_hld_features`, and `list_specifications`.
2. **FTL-FR-OOUJ** The HLD read tools are attached to every turn on every target (per `../ai/CVL-conversation-loop.md` CVL-FR-HDQY). Each other tool is attached to turns on a `factory` target and to no other turn (per CVL-FR-ETSC), on the terms of FTL-FR-GDOQ. Each description and each parameter schema is the fixed text of the contract surface (per TLC-FR-05, TLC-FR-06).
3. **FTL-FR-NCWT** The nine read tools are declared read-only (per TLC-FR-17). A call changes no file, no plan, no run, and no store.
4. **FTL-FR-ZVSR** `read_factory_state` returns the answer of `get_factory_state` (per `../core/FOR-factory-orchestrator.md`): the autonomy levels, the pause, and each Factory item with its approval, its status, its task, its runs, and what it waits on. An optional `milestone` argument limits the plan items to one milestone and leaves the ad-hoc items in the answer.
4. **FTL-FR-ALIA** `read_factory_brief` returns the answer of `get_factory_brief` (per `../core/FBR-factory-brief.md`). An optional `since` date replaces the last visit of the author. A call never marks the brief as seen.
5. **FTL-FR-XKDU** `read_factory_inbox` returns the items of `list_factory_inbox` in their order (per `../core/DIB-decision-inbox.md`), each with its kind, its group, its title, and its references.
6. **FTL-FR-PXOO** `read_hld_feature` takes a feature id. It returns the feature's title, capability, HLD file, and text, its trace (per `../core/HLI-hld-index.md`), the paths of the specifications that cite it, and whether it is unplanned, specified, or changed since planned. An unknown id is the **unknown feature** refusal.
7. **FTL-FR-NGMM** `read_factory_spend` takes a scope of `project`, a milestone id, or a release name, and returns the answer of `load_factory_spend` (per `../core/SPL-spend-and-limits.md`): the tokens, the money where it is known, the count of runs with no money, and the limit.
8. **FTL-FR-AUQL** `read_run_facts` takes a run id. It returns the run's state, its passes, the verdict of each review, the findings ledger with the ID, the status, and the latest note of each finding, the questions and answers of its decision ledger, its failure or rest, the changed paths with their line counts, its proof state, and each follow-up with its id, kind, title, text, reason, and state.
9. **FTL-FR-LIFX** `read_run_facts` never returns the text of a source file, a diff, a log line of agent output, or the text of a proof page. An unknown run id is the **unknown run** refusal.
   - *Why:* a Factory agent has no access to the source code (per `../core/FDS-factory-discussions.md` FDS-FR-QVZL).
6. **FTL-FR-CKYE** `list_hld_features` takes no argument. It returns each feature of the HLD files in file order, with its id, title, capability, file, line, the paths of the specifications that cite it, and whether it is unplanned, specified, or changed since planned. It also returns the plan items that cite no HLD feature, and the unknown HLD ids that plan items cite (per `../core/HLI-hld-index.md` HLI-FR-KMWT).
6. **FTL-FR-JVQH** `list_hld_features` also returns `hldFiles`: each HLD file of the project in the order of the settings, with its path, its count of features, and whether it is missing. An agent thus sees a file with no feature, and a document that is no HLD file.
6. **FTL-FR-WZKD** Where the plan or the state of the Factory can not be read, `read_hld_feature` and `list_hld_features` still answer with the HLD and the specifications. `planNote` then says that the state of the plan is not in the answer. Each value that needs the plan is null, and the lists of plan items are empty. Otherwise the answer has no `planNote`, also in a project with no plan.
   - *Why:* the HLD and the specifications are files of the project. An agent can read and compare them while the computer is offline, or while the tracker has no token.
9. **FTL-FR-HEZJ** `list_specifications` returns each specification of the project in path order with its path, its title, the HLD ids of its HLD line, and whether it has such a line (per `../core/HLI-hld-index.md` HLI-FR-WOLK). An optional `off_hld` argument limits the answer to the specifications with no HLD line.
10. **FTL-FR-JHGR** `propose_queue_change` takes a `reason` and an ordered list of `steps`. A step is `move`, `add_edge`, `remove_edge`, `set_priority`, or `set_release`, each one a `QueueStep` of `../core/FOR-factory-orchestrator.md`. The list of steps is one `QueueChange`. A step that adds an item does not exist.
11. **FTL-FR-PPEF** No step of a queue change names an ad-hoc item (per `../core/FOR-factory-orchestrator.md` FOR-FR-SJGA). A step that does is the **invalid change** refusal.
12. **FTL-FR-BGAJ** A call first checks the change through `preview_queue_change`. A step that names an unknown item, an edge that makes a cycle, or a release on an item that is not a milestone or a defect is the **invalid change** refusal, which names the step and the cause.
13. **FTL-FR-MLYJ** A valid call records one queue proposal with the plan revision that the preview read, through `record_queue_proposal` of `../core/FOR-factory-orchestrator.md`. It appends one comment of the agent that holds the reason and a card of the proposal with its preview: the new order and the new overlaps.
14. **FTL-FR-JQRI** `propose_queue_change` ends the turn on the call that recorded the proposal (per `../ai/CVL-conversation-loop.md` CVL-FR-15). The author accepts, rejects, or discusses the proposal on its card. An accept applies it through `decide_queue_proposal` of `../core/FOR-factory-orchestrator.md` with the recorded revision, so a stale proposal is refused.
15. **FTL-FR-ZQNL** `propose_queue_change` works in the same way for a Flow plan and for a GitHub plan. The agent proposes new items and milestones through `propose_plan_changes` (per `PPT-propose-plan-changes-tool.md`), for a GitHub plan and for a Flow plan. A queue change never creates an item (per `../core/FOR-factory-orchestrator.md` FOR-FR-DFYJ).
15. **FTL-FR-ESQL** `propose_run_start` takes a `reason` and 1 to 20 `item_ids`. It proposes that the author starts these items. It starts no run, and it holds, approves, and resumes nothing.
15. **FTL-FR-PPBB** Each named item is `ready` in the Factory state at the call (per `../core/FOR-factory-orchestrator.md` FOR-FR-WXPU). Any other id is the **not ready** refusal, which names the item and its status. An empty list or more than 20 items is the **bad items** refusal. A repeated id counts once.
15. **FTL-FR-OPKS** A valid call appends one comment of the agent that holds the reason, with one `run_start_proposal` attachment that names the items in queue order (per `../core/CMS-comments-storage.md` CMS-FR-WRGQ). It writes nothing to the Factory state and nothing to the plan.
15. **FTL-FR-YRLM** `propose_run_start` ends the turn on the call that posted the comment (per CVL-FR-15). The author starts the items in the Go window that the card opens (per `../ui/FFL-factory-floor.md` FFL-FR-WXOM).
15. **FTL-FR-HDGD** `propose_focus` takes a `reason`, a `text` of at most 500 characters, and at most 10 `item_ids`. A longer text is the **focus too long** refusal, and an id that the plan does not hold is the **bad items** refusal. A valid call records one focus proposal, appends one comment with the reason, and ends the turn.
15. **FTL-FR-BXFR** `show_decisions` takes a `reason` and 1 to 3 `inbox_ids`. It shows these items of the decision inbox to the author as cards (per `../ui/DCC-decision-cards.md`). It decides nothing, and it changes no item.
15. **FTL-FR-PIQM** A valid call appends one comment of the agent that holds the reason, with one `decision_cards` attachment that names the items in the given order. The turn ends on the call (per CVL-FR-15). An id that the inbox does not hold now is the **unknown decision** refusal, which names the id. No id, or more than 3, is the **bad items** refusal.
15. **FTL-FR-XSUR** An item whose open card the conversation already shows after the last message of the author gets no second card. The comment then holds the reason and names the other items alone, and with no other item it has no attachment. The answer names these items in `already_shown`.
    - *Why:* the author sees the first card on the same screen and would decide one thing two times.
15. **FTL-FR-CWDG** `show_decisions` is attached to a turn on the surface `floor` alone. The decision of the author on a card starts the next turn of the agent. The application writes the words of the decision as one comment for the agent alone, which the conversation and the search do not show.
15. **FTL-FR-JMPA** `show_work_queue` takes a `reason`. It appends one comment of the agent that holds the reason, with one `work_queue` attachment (per `../core/CMS-comments-storage.md` CMS-FR-ZTEP). It changes no item, no plan, and no run. The turn ends on the call (per CVL-FR-15). A blank reason is refused.
    - *Why:* the implementation queue opens only when the author needs it, so the agent opens it when the author asks what is built or what comes next.
15. **FTL-FR-NUDS** `show_work_queue` is attached to a turn on the surface `floor` alone.
16. **FTL-FR-YNUZ** `pause_factory_runs` takes a `reason` and calls `pause_factory` with the reason `agent` (per `../core/FOR-factory-orchestrator.md`). New runs then do not start. Runs in flight continue. The call appends one comment of the agent that says that it paused new runs and why.
17. **FTL-FR-VSGI** `pause_factory_runs` does not end the turn. A call while new runs are already paused changes nothing and returns `already_paused`.
17. **FTL-FR-HPOX** `read_run_activity` takes a run id and an optional pass. It returns the newest 100 rows of the current or the named pass (per `../core/GRS-graduation-run-log-storage.md`): for a call its tool, its description, its command or path cut at 200 characters, its outcome, and its duration; for a message its first 200 characters; and for each row its instant.
17. **FTL-FR-UWSG** `read_run_activity` also returns the instant of the last step, the elapsed time of a call that runs, the plan steps with their states, and the tokens of the run. It never returns the output of a call, a patch, or the text of a source file. An unknown run is the **unknown run** refusal.
17. **FTL-FR-LGPZ** `message_run` takes a run id, a text of at most 2000 characters, and a mode, and calls `message_factory_run`. `restart_run_turn` takes a run id and such a text, and calls `restart_factory_run_turn`. `hold_item` takes an item id, the ids to wait for, and a reason, and calls `hold_factory_item`. Each one passes the cause of the turn (per `../core/MNT-maintainer.md` MNT-FR-CKVS).
17. **FTL-FR-NQVI** `revise_follow_up` takes a run id, a follow-up id, a title, and the parts of the task text of `PFU-propose-follow-up-tool.md` (PFU-FR-QWNE), and replaces the text of that follow-up through `revise_follow_up` of `../core/RNF-run-notes-and-follow-ups.md`. It decides nothing. In a turn that no message of the author started, it is the **not allowed** refusal. It does not end the turn, and it appends no comment: the author sees the new text on the page of the follow-up.
17. **FTL-FR-UOWA** A part outside its limits is the **bad follow-up** refusal, which names the part. A follow-up that the author decided is the **follow-up decided** refusal, and it says that an accepted one is a task, which `propose_plan_changes` changes. An id that the run does not hold is the **unknown follow-up** refusal.
17. **FTL-FR-RLUN** An action tool does not end the turn. It appends no comment: the agent states what it did and why in its reply. A refusal of `../core/MNT-maintainer.md` is a refusal of the tool that names the cause in words, and only a wrong argument is retryable.
17. **FTL-FR-SZNE** `pause_factory_runs` also records one action of the kind `pause`.
17. **FTL-FR-GDOQ** `pause_factory_runs`, `propose_run_start`, `propose_focus`, `read_run_activity`, `message_run`, `restart_run_turn`, `hold_item`, and `revise_follow_up` are attached only to a turn whose surface takes the `floor` slot: `floor`, `batch`, `run`, `failure`, and `merge` (per `../core/FDS-factory-discussions.md` FDS-FR-LRPH). A turn on the `roadmap`, `feature`, `change_request`, or `reconcile` surface gets the other nine tools of the set. `show_decisions` has its own rule (FTL-FR-CWDG). A turn on the surface `intake` gets these nine less `propose_queue_change`.
17. **FTL-FR-VLYJ** An external agent gets `read_factory_brief` and no other tool of this set (per `../core/EXA-external-agent-connections.md` EXA-FR-TXIH).
18. **FTL-FR-JCGI** No tool of this set approves an item, gives a Go, revokes an approval, creates an ad-hoc item, starts a run, resumes new runs, sets an autonomy level or a merge rule, uses the shelf, sets the focus or a limit, accepts a recommendation, answers a run question, merges a pull request, publishes a proof, or writes to a main branch. No argument of any tool reaches one of these operations.
19. **FTL-FR-JOWD** `read_factory_state` returns an ad-hoc item as a read-only item of the kind `adhoc`. No tool of this set creates or changes one (per `../core/FOR-factory-orchestrator.md` FOR-FR-XWNB).
19. **FTL-FR-CWOF** With no project open, each tool returns the shared **no open project** refusal (per TLC-FR-09). Each call logs its tool name, its outcome, and its duration. No record holds a reason, an item name, or a description.

## Contract surface
### The tools
`read_factory_state`, `read_factory_inbox`, `read_hld_feature`, `list_hld_features`, `list_specifications`, `read_factory_spend`, `read_run_facts`: read-only, one instance each for as long as the application runs. `propose_queue_change`, `propose_run_start`, `show_work_queue`, and `pause_factory_runs`: constructed per turn (per TLC-FR-15), with the origin of the conversation and the agent participant, so the conversation that they post into is fixed before the model composes an argument.

### The descriptions
> `read_factory_brief`: Read where the project stands: what changed since the last visit of the author, what runs, what waits for the author, what is stuck and why, what comes next, the work that merged outside the Factory, and the focus. Start here when the author asks where the project is or what to do next.

> `propose_focus`: Propose the short-term goals of the project as one short text with the plan items that they name. The author accepts or rejects it. Your turn ends after this call.

> `show_decisions`: Show the author 1 to 3 items of the decision inbox as cards in this conversation, so that the author decides them here. It decides nothing and changes no item. Read the inbox first, because each id must be in it now. Your turn ends after this call, and the decision of the author starts your next turn.

> `show_work_queue`: Open the implementation queue beside this conversation: what runs now and the approved work that comes next, in order. Use it when the author asks what is being built, what comes next, or for the plan of the work. Put your short answer in the reason, because it is your message. Your turn ends after this call.

> `read_factory_state`: Read the state of the Factory: the autonomy level, whether new runs are paused, and each plan item with its approval, its status, the id of its task, its runs, and what it waits for. You can limit the answer to one milestone.

> `list_hld_features`: List every feature of the HLD with its id, title, capability, and file, the specifications that cite it, and whether it has a plan item or changed since it was planned. It also lists the plan items that cite no HLD feature, and the HLD files of the project with the count of features in each one. Use it to compare the HLD with the plan and with the specifications, and to see why an HLD outline is empty.

> `list_specifications`: List every specification of the project with its path, its title, and the HLD features that it states. A specification with no HLD line names no feature yet. Use it to find what is specified and is not in the HLD. It gives no text: read a specification with `read_file`.

> `read_factory_inbox`: Read the decision inbox: what waits for the author, in the order that the author sees it.

> `read_hld_feature`: Read one feature of the HLD by its id: its text, the plan items that deliver it, the specifications that cite it, and whether it has a plan item.

> `read_factory_spend`: Read the spend of the project, a milestone, or a release: tokens, money where the vendor reports it, and the limit that the author set. There is no forecast.

> `read_run_facts`: Read the facts of one run: its state, its passes, the review verdicts, the questions and answers, the changed paths with their line counts, and the follow-ups that it proposed. It gives no source code and no diff.

> `propose_queue_change`: Propose a change to the work queue: move an item, add or remove a dependency edge, or set a priority or a release. To propose a new feature, task, defect, or milestone, use `propose_plan_changes`. The author decides the proposal. Your turn ends after this call.

> `propose_run_start`: Propose that the author starts items that are ready. It starts nothing: the author reviews the start and confirms it. Read the Factory state first, because each item must have the status `ready`. Your turn ends after this call.

> `pause_factory_runs`: Pause new runs of the Factory. Runs in flight continue. Only the author can resume. Use it when new runs would add risk.

> `read_run_activity`: Read what the agent of one run does now: its newest calls with their outcomes and durations, its messages, its plan steps, and its tokens. It gives no output of a call and no source code.

> `message_run`: Send a message to the agent of a run while its work turn is live. Use it when the work drifts, goes in circles, or misses a fact. The agent sees that you sent it. It gives no new scope and no decision of the author. A coding CLI reads it only between its calls, so it does not free a command that hangs.

> `restart_run_turn`: Stop the live turn of a run and start the same phase again. Use it when a command hangs or the turn cannot recover. The work in the files stays. Say in the text what went wrong and what to do in another way. Where `done` is false, the turn stopped and could not start again: tell the author to continue the run.

> `hold_item`: Hold an item that did not start until other items merge. Use it when two items change the same area, or when one needs the result of the other. The author can release it. It changes no dependency edge: propose one with `propose_queue_change` where the order must stay.

> `revise_follow_up`: Replace the text of a follow-up of a run that waits for the author, when the author asks for a change of it. Read it first with `read_run_facts`. Give every part again, and keep what the author did not ask to change. It accepts nothing: the author reads the new text and decides. A follow-up that the author accepted is a task, which `propose_plan_changes` changes.

### Arguments
- `revise_follow_up`: `{ run_id: string, follow_up_id: string, title: string, deliverable: string, context: string, requirements: string[], acceptance_checks: string[], out_of_scope?: string[], references?: string[] }`.
- `read_run_activity`: `{ run_id: string, pass?: integer }`.
- `message_run`: `{ run_id: string, text: string, mode: "interrupt" | "after_step" }`.
- `restart_run_turn`: `{ run_id: string, text: string }`.
- `hold_item`: `{ item_id: string, until: string[], reason: string }`.
- `read_factory_brief`: `{ since?: string }`, a date as `YYYY-MM-DD`.
- `propose_focus`: `{ reason: string, text: string, item_ids?: string[] }`.
- `show_decisions`: `{ reason: string, inbox_ids: string[] }`.
- `read_factory_state`: `{ milestone?: string }`.
- `read_factory_inbox`: `{}`.
- `read_hld_feature`: `{ feature_id: string }`.
- `list_hld_features`: `{}`.
- `list_specifications`: `{ off_hld?: boolean }`.
- `read_factory_spend`: `{ scope: { kind: "project" } | { kind: "milestone", item_id } | { kind: "release", name } }`.
- `read_run_facts`: `{ run_id: string }`.
- `propose_queue_change`: `{ reason: string, steps: QueueStep[] }`, `QueueStep` as `../core/FOR-factory-orchestrator.md` defines it.
- `propose_run_start`: `{ reason: string, item_ids: string[] }`.
- `pause_factory_runs`: `{ reason: string }`.

### Output
Data per TLC-FR-08. `list_hld_features` returns `{ features: { id, title, capability, path, line, specifications: path[], unplanned, specified, changedSincePlanned }[], offHld: item_id[], unknownCitations: { featureId, items }[], hldFiles: { path, featureCount, missing }[], planNote?: string }`. `read_hld_feature` has the same optional `planNote`. `list_specifications` returns `{ specifications: { path, title, hld: string[], hasHldLine }[] }`. `propose_queue_change` returns `{ proposed: true, proposal_id }`. `propose_run_start` returns `{ proposed: true, item_ids }`. `pause_factory_runs` returns `{ paused: true }` or `{ paused: true, already_paused: true }`. Each other action tool returns `{ done, actions_left }`. `done` is false only for a restart that stopped the turn and could not start it again. `actions_left` is the rest of the budget of the run, or null where none applies.

### Refusals
**no open project**, **unknown feature**, **unknown run**, **unknown milestone**, **invalid change** (with the step index and the cause), **not ready** (with the item and its status), **bad items**, **focus too long**, **unknown decision** (with the id), **blank reason**, **text too long**, **not allowed**, **budget spent**, **not a work turn**, **run state**, **hold refused**, **bad follow-up**, **follow-up decided**, **unknown follow-up**.

### Side effects
`propose_queue_change` records one queue proposal and appends one comment. `propose_run_start` appends one comment. `propose_focus` records one focus proposal and appends one comment. `show_decisions` appends one comment. `pause_factory_runs` pauses new runs and appends one comment. `message_run` adds one steering entry, `restart_run_turn` restarts one live turn, `hold_item` stores one hold, and `revise_follow_up` replaces the text of one follow-up. Each action records one entry of the Maintainer. The read tools have none.

## Non-functional requirements
- The tools hold no Factory logic of their own. Each one calls the operation that the desktop calls, so an agent and the author see the same answer.
- The descriptions say what the agent cannot do, so that an agent tells the author which action is the author's, in place of trying another tool.
