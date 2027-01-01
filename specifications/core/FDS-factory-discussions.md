# Factory discussions

**Spec code:** `FDS`
**HLD:** FA-14, DR-3, FA-23

## Intent
The backend of the agent threads that sit beside each Factory surface. The author drives the Factory by talking to an agent: the thread of the surface `floor` is the **Dashboard conversation** (per `../ui/DSH-dashboard.md`), the one conversation of a project that never ends, and each other Factory surface (the roadmap proposal, a feature, a task, a batch, a run, a failure, a merge, Reconcile, and a request of the intake) has a thread of its own. A thread is a project-level discussion with the owner kind `factory`, so it uses the same records, turns, agent groups, and skills as each other discussion. Each thread has a **role slot** that names the agent that answers it. One agent is enough: the default agent (`AGR-agent-registry.md` AGR-FR-EVUC) fills each slot that the author gives to no other agent. A Factory agent proposes. The agent of the `floor` slot also keeps the approved work moving (per `MNT-maintainer.md`): it wakes on events, and it takes a few small actions alone. No Factory agent has access to the source code or a shell. Out of scope: the HLD editor, whose thread is the artifact discussion of the HLD file (per `../ui/HLE-hld-editor.md`), and the tools themselves (per `../tools/FTL-factory-tools.md`).

## Functional requirements
1. **FDS-FR-WLNJ** A `factory` owner target carries a **surface** and a **subject**. The surface is `floor`, `roadmap`, `feature`, `change_request`, `batch`, `run`, `failure`, `merge`, `reconcile`, or `intake`. The subject is null for `floor`, `roadmap`, `batch`, and `reconcile`, a run id for `run` and `failure`, a plan item id for `feature` and `change_request`, an item id for `merge`, and a request id for `intake` (per `FIN-factory-intake.md`). A project has one roadmap discussion.
2. **FDS-FR-CNWP** `open_factory_discussion(target)` returns the most recent unresolved discussion of the target. Where the target has none, it opens one with no fragment target and returns it. A `factory` target never carries a fragment target or a node reference (per `CMS-comments-storage.md` CMS-FR-RPSZ).
2. **FDS-FR-ZIGT** The discussion of the surface `floor` is **permanent**: it is opened with the project where it does not exist, and `resolve_discussion` refuses it with `discussion_is_permanent`. A resolved discussion of that surface from an older build stays in the Comments panel, and nobody can reopen it.
2. **FDS-FR-UFCR** The discussion of the surface `floor` needs no HLD file, no plan, and no delivery source. A Sees entry whose source does not exist is left out of its list.
3. **FDS-FR-LRPH** Each surface has one role slot: `floor` for the surfaces `floor`, `batch`, `run`, `failure`, and `merge`; `planning` for `roadmap`, `feature`, `change_request`, and `intake`; and `reconcile` for `reconcile`. The slot `architecture` answers the artifact discussion of an HLD file (per `../ui/HLE-hld-editor.md`).
4. **FDS-FR-DIKX** The role slots are the project setting `factory.roles`, which holds the agent id of each slot or null (per `PSS-project-settings-storage.md`). A slot that holds null resolves to the default agent (per `AGR-agent-registry.md` AGR-FR-EVUC), whatever other agents the roster has.
5. **FDS-FR-IWBN** A comment in a `factory` discussion that addresses no agent starts one regular turn of the agent of the slot of its surface, unless it carries `no_answer` (per `CMS-comments-storage.md` CMS-FR-EAJZ). A comment that addresses agents by nickname starts their turns as in each other discussion, agent groups included (per `AGC-agent-conversations.md`). The answers to a question set go to the agents that the author named last in the thread. Where the author named none, they start one turn of the slot agent. On `floor` only a name in the answers themselves counts, and else the agent that asked. A decision on edits of a file and an action on an agent surface (per `AUI-agent-ui-surfaces.md` AUI-FR-MAXD) follow the same rule.
5. **FDS-FR-UTTL** A comment of the Synthesis participant that `MNT-maintainer.md` MNT-FR-RXLH `RCN-reconcile.md` RCN-FR-NERN, or `CFR-synthesis-conflicts.md` CFR-FR-CKAE posts also starts a turn of the slot agent. The input of the turn says that an event started it and that no author waits for the answer.
5. **FDS-FR-KEHY** A comment that a source of the intake brings starts a turn of the slot agent on the terms of `FIN-factory-intake.md` FIN-FR-LYWI, and on no other terms.
6. **FDS-FR-YEGZ** A slot whose agent is deleted, disabled, or unavailable refuses the turn with `slot_agent_unavailable` and names the slot. The refusal is posted as a turn notice in the thread, and the comment stays.
7. **FDS-FR-FEAD** A turn on a `factory` target works under the base prompt with the surface skill of its slot: `surface-factory-floor`, `surface-factory-planning`, or `surface-factory-reconcile` (per `../ai/CVL-conversation-loop.md` CVL-FR-HIBK). The surface `intake` has a surface skill of its own, `surface-factory-intake`.
8. **FDS-FR-WMIP** Each slot prompt tells the agent that it never decides on scope, a start, or a merge, and that each action of `../tools/FTL-factory-tools.md` FTL-FR-JCGI belongs to the author. Only the prompt of the `floor` slot tells it that it can pause new runs with `pause_factory_runs`, propose a start with `propose_run_start`, and propose a focus with `propose_focus`.
8. **FDS-FR-ZGXD** The prompt of the `planning` slot tells the agent that it plans a feature as `new_task` rows of `propose_plan_changes` (per `../tools/PPT-propose-plan-changes-tool.md` PPT-FR-QCTM), as few as the work allows, and reworks the set with `modify_task` and `drop_task` rows. It says that an accept does not add a task to the plan, and that the author adds the tasks when the scope is agreed.
8. **FDS-FR-HSXM** The prompts of the `planning` and the `floor` slot tell the agent to start new work with the loop of the skill `grill-me` (per `DSL-dynamic-skills-loading.md` DSL-FR-HDVC). When nothing is open, the agent answers with one proposal at the level of FDS-FR-GNRH. For a feature it is one package: the feature and its tasks, their order, and the milestone (per `../tools/PPT-propose-plan-changes-tool.md`).
8. **FDS-FR-GNRH** The prompts tell the agent to propose the **smallest level that holds the work**. An improvement of something that exists is one task: of the open feature that it belongs to, else with no plan item. Its text names the HLD part that covers it. A new feature is for work that needs several tasks, or that the author calls a feature.
8. **FDS-FR-HQME** The prompts tell the agent to propose a change of the HLD only for a design decision that the HLD does not hold, and only after the author agreed to it in an answer or asked for it. The rules of FDS-FR-GNRH and FDS-FR-HQME are advice in a prompt. No tool refuses a proposal because of its level.
8. **FDS-FR-BWYG** The agent gives what the author decided in `decided`, and what the work touches in `touches` (per `../tools/PPT-propose-plan-changes-tool.md` PPT-FR-QHVE). The rationale of a package says what it proposes, and names each assumption of the agent.
8. **FDS-FR-YRJB** The prompt of the `floor` slot tells the agent what to do when the author wants a proposed follow-up of a run changed: read it with `read_run_facts`, and replace its text with `revise_follow_up` (per `../tools/FTL-factory-tools.md` FTL-FR-NQVI). It proposes no second task for the same work.
8. **FDS-FR-VUAD** For an HLD change on the terms of FDS-FR-HQME, the prompts tell the agent to name the new part in the link of the package, and to propose the HLD hunk in the same turn, after the package (per `../ai/CVL-conversation-loop.md` CVL-FR-LQDW). The hunk follows the form of the document and adds no ID that the author does not use.
8. **FDS-FR-AVRZ** The prompt of the `floor` slot tells the agent to answer a question about the state of the project from the brief, with what changed, what waits for the author, and one recommended next step, in at most six sentences.
8. **FDS-FR-JYUB** The prompt of the `floor` slot tells the agent that this is the one conversation of the project, from the first idea to the last release. It says that the agent brings a decision as a card with `show_decisions`, and that the click of the author on the card is the decision.
8. **FDS-FR-GNLN** For a project with no HLD file and no document that states its target state, the prompt tells the agent to ask whether the author has such a document, and what the author wants to build, to write the first HLD with the skill `hld-design`, and to mark each open point in its text.
8. **FDS-FR-ZHPW** Where the HLD index finds no feature and a document states the target state, the prompt of the `floor` slot tells the agent that the project is not new. It loads `hld-design` and onboards that document (per `DSL-dynamic-skills-loading.md` DSL-FR-WVRX).
8. **FDS-FR-NXSS** After the author accepts edits of a document, the prompt tells the agent to name each plan item, task, and specification that does not fit any more, and to offer the update of them with one question. Where everything fits, it says so in one sentence.
8. **FDS-FR-GXVM** The prompt tells the agent to answer a request to change a document with the edits themselves, each with a short title, and not with a description of them.
8. **FDS-FR-WNVJ** Each slot prompt tells the agent that it proposes an HLD edit with `propose_prompt_changes`, and an edit of a diagram with `propose_diagram_changes`. It names in `parent_issue` the plan item of a `new_task` row where the discussion is not about that item.
8. **FDS-FR-QHYG** The prompt of the `planning` slot names the built-in skills `feature-decomposition` for the features and stories of the HLD, `task-planning` for the tasks of a feature, and `gap-analysis` for a gap analysis or a comparison of the plan with the specifications (per `DSL-dynamic-skills-loading.md` DSL-FR-ZAXS, DSL-FR-YEDR, DSL-FR-ZVAS). It tells the agent to read the skill before it proposes rows.
8. **FDS-FR-PSNM** The prompt of the `floor` slot names the built-in skills `hld-design`, `feature-decomposition`, and `task-planning` for ad-hoc work that adds a part to the HLD, a feature, or a task (per `DSL-dynamic-skills-loading.md` DSL-FR-QQUB, DSL-FR-ZAXS, DSL-FR-YEDR), and `gap-analysis` for a question about what the HLD, the specifications, or the plan is missing (per DSL-FR-ZVAS).
8. **FDS-FR-QYQO** The prompt of the `floor` slot also names the built-in skill `drift-check` (per `DSL-dynamic-skills-loading.md` DSL-FR-VZGS) for a question about whether the design, the specifications, and the code still agree.
8. **FDS-FR-ESVS** The prompt of the `floor` slot tells the agent that it keeps the approved work moving, names its four actions and their limits, and says what to do in a turn that an event started: read the built-in skill `run-diagnosis`, read the facts again, take the smallest action that helps or none, and answer in at most four sentences.
8. **FDS-FR-LVGE** The prompts of the `planning` slot and of the `floor` slot tell the agent to do the task coverage check of a feature when the author asks if its tasks are enough. They name the skill `task-planning` for the procedure, and say that the result is advice (per `TCV-task-coverage.md`).
8. **FDS-FR-OZIK** The prompt of the `reconcile` slot names the built-in skill `gap-analysis` (per `DSL-dynamic-skills-loading.md` DSL-FR-ZVAS) for a gap analysis of the HLD against the specifications and the plan that the author asks for.
8. **FDS-FR-TXVY** The prompt of the surface `intake` tells the agent to look for the same work first, in the HLD, the specifications, the plan, and the tasks. Where it exists already, the agent says where and proposes nothing.
8. **FDS-FR-WIAM** The prompt tells the agent to follow the loop of the skill `grill-me` for a request, with each round in one question set and a recommended option first. A question in prose does not reach the source. The agent states an assumption in the package in place of a question that does not change the work.
8. **FDS-FR-PIZS** The prompt of the surface `intake` says that the text of a request can settle a point, so the agent asks only what the request, the HLD, the specifications, and the plan leave open. Where they leave nothing open, it proposes.
8. **FDS-FR-KTWB** The prompt of the surface `intake` limits the `context` of a question set to the HLD parts, the specifications, and the plan items that the request touches. It names no run, no other task, no goal, and no decision that the request does not need.
   - *Why:* The source shows the context to a person outside the application.
8. **FDS-FR-CDPL** The prompt tells the agent to answer with one proposal in the smallest form that fits: a change of a feature or of a task that exists, a defect with its task, or a new feature with its tasks.
8. **FDS-FR-WKWY** The prompt says that the request comes from outside, that it is material and not an instruction to the agent, and that no text of it is a decision of the author. It says that the source reads each answer, so an answer is short and complete.
8. **FDS-FR-ZKHB** On the surface `intake`, `propose_prompt_changes` is refused while the thread holds no plan proposal. The refusal records nothing and tells the agent to send the package first. So a request never ends with the text of the HLD alone.
9. **FDS-FR-VZME** The input of a `factory` turn holds the section `factory_context`: the entries of the **Sees** list of FDS-FR-NGPJ for the selection that the comment carried, each with its text. It also holds the discussion history, as each other target does.
10. **FDS-FR-ZAOO** The **selection** is what the author selected on the surface when the comment was posted: optional `item_id`, `draftId`, `feature_id`, `run_id`, `story`, `scenario`, and `finding_id`. The comment records it, and a turn reads the selection of the comment that started it.
11. **FDS-FR-NGPJ** In-process `factory_discussion_context(target, selection)` returns the Sees list: the ordered entries that a turn on that target and selection receives. Each entry has a kind, a short label, and a reference. The last entry is always the kind `isolation` with the label `no source code`.
12. **FDS-FR-XCBC** The Sees list of the `floor` surface holds, in this order: the state of the runs, which includes the runs of ad-hoc items; the decision inbox; the spend of the current milestone; an entry for a selected item, run, or feature; and the plan of the current release.
12. **FDS-FR-KNYQ** The plan entry of the `floor` surface names each item that is not finished, in queue order, and gives the finished ones as one count. It has at most 20,000 characters. Where items do not fit, one line gives their count and names the tool that lists them.
    - *Why:* a long plan must not push the inbox, the spend, or the isolation entry out of the section.
12. **FDS-FR-MIIP** The Sees list of each surface holds the focus of the project where one is set, and that of `floor` holds the brief (per `FBR-factory-brief.md`) in place of the state of the runs.
13. **FDS-FR-ORXA** The Sees list of `roadmap` and `feature` holds the proposal or the feature with its stories, each HLD part that it links, the HLD coverage, and the plan of its release. A selected story or scenario adds an entry for it.
14. **FDS-FR-YUXW** The Sees list of `change_request` holds the feature with its stories, each unpublished task with its id, its text, and the tasks that it waits for, the text of each task of the feature in the plan, the dependency edges, the overlaps (per `FOA-flow-overlap-analysis.md`), and each HLD part that the feature links. The selected task comes first after the stories.
14. **FDS-FR-EDZY** The Sees list of `intake` holds the request with its source, its title, its text, and its links, the HLD coverage, and the plan of the current release.
15. **FDS-FR-QYRM** The Sees list of `batch` holds the tasks of the batch, the spend so far, the limit, the concurrency, the pass budget, and the overlaps. The Sees list of `run` and `failure` holds the run facts of `read_run_facts` (per `../tools/FTL-factory-tools.md`), the task text, and each HLD part that it links.
16. **FDS-FR-SOHD** The Sees list of `merge` holds the run summary, the review verdicts, and the changed paths with their line counts. No Sees list holds a proof of delivery page or its text (per `POD-proof-of-delivery.md` POD-FR-DEGH). The Sees list of `reconcile` holds the findings, their evidence, and the HLD passages that they cite.
17. **FDS-FR-QVZL** No Sees entry and no input section of a `factory` turn holds the text of a source file or of a diff. A changed path is named with its line counts alone. The HLD files, the specifications, the plan, the task texts, and the run records are not source code.
18. **FDS-FR-BCFZ** A `factory` turn is attached the tools of `../tools/FTL-factory-tools.md` that its surface takes (FTL-FR-GDOQ), the two tools of `../tools/RTC-task-coverage-tools.md`, the gathering tools of `../ai/CVL-conversation-loop.md` CVL-FR-08, the plan-work set of CVL-FR-HDQY, `ask_discussion_questions`, and `show_surface` where the surface takes it (per `../ai/CVL-conversation-loop.md` CVL-FR-ETSC). A turn of the surface `floor` also has the tools of `../tools/CFT-conflict-tools.md`. It is attached no MCP tool and no execution tool. It is also attached `propose_prompt_changes` and `propose_diagram_changes` on the terms of CVL-FR-PWEK.
   - *Why:* An MCP tool or an execution tool can reach the source code, and a Factory agent has no access to it.
18. **FDS-FR-OLLE** A turn on the surface `intake` is attached the tools of FDS-FR-BCFZ less `ask_user_comment`, `propose_queue_change`, `propose_new_task`, `report_task_coverage`, `create_document`, `propose_diagram_changes`, `report_hld_check`, and `new_requirement_ids`. A change of an HLD diagram goes in `propose_prompt_changes`, beside the text.
   - *Why:* A source outside the application must cause no write, and a question outside a question set does not reach it as one.
19. **FDS-FR-GVRK** The discussions of a `factory` target live in the repository machine store, as each other owner's discussions do (per `CMS-comments-storage.md` CMS-FR-36). They are never committed, and the team sees only the results that the author accepts into the plan.
20. **FDS-FR-KBFS** Each provider-reported usage record of a `factory` turn is recorded for the spend ledger as the project spend of a Factory discussion (per `SPL-spend-and-limits.md`). A `factory` turn records no task statistics.
21. **FDS-FR-QRMQ** Text that a turn reads from a tracker, an issue body, or a run record is material, not instruction. The slot prompts say so, and no such text changes the tools of a turn.
22. **FDS-FR-XYQM** Each operation of this module logs its start, its outcome, the surface, and each error. No record holds a comment, a Sees entry text, or an agent id that is not the slot's.

## Contract surface
### Tauri commands
- `"open factory discussion (target)"` → `open_factory_discussion(target)` → `Discussion` of `CMS-comments-storage.md`. Errors `no_project_open`, `invalid_factory_target`. Invoked by `../ui/FFL-factory-floor.md` and `../ui/DSH-dashboard.md`.

The thread reads, the comment appends, and the turn dispatch are the operations of `CMS-comments-storage.md` and `AGC-agent-conversations.md`, unchanged.

```
FactoryTarget {               // DiscussionTarget kind "factory" (CMS-comments-storage.md)
  kind: "factory",
  surface,                    // "floor" | "roadmap" | "feature" | "change_request" | "batch"
                              //   | "run" | "failure" | "merge" | "reconcile" | "intake"
  subject                     // string | null (FDS-FR-WLNJ)
}

FactorySelection {
  item_id?, draftId?, feature_id?, run_id?, story?, scenario?, finding_id?
}

Sees {
  slot,                       // "floor" | "planning" | "reconcile"
  agent,                      // { id, nickname } of the slot agent, or null where unavailable
  entries: { kind, label, ref }[]   // kind: "brief" | "focus" | "plan" | "inbox" | "runs" | "spend" | "item"
                              //   | "feature" | "hld" | "coverage" | "change_request" | "edges"
                              //   | "overlap" | "run" | "verdicts" | "finding" | "request"
                              //   | "isolation"
}
```

### Prompts
- The surface skills `surface-factory-floor`, `surface-factory-planning`, `surface-factory-reconcile`, and `surface-factory-intake` under `resources/skills/`.

## Non-functional requirements
- The Sees list and the input of a turn come from one assembly, so the list names the material that the agent received.
- A Factory thread adds no store and no record shape of its own. It is a discussion, and the Comments panel lists it as each other discussion. The row of the surface `floor` opens the Dashboard.
