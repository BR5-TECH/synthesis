# Product vocabulary

**Spec code:** `PVC`
**HLD:** none

## Intent
The author plans work in one hierarchy: the HLD states the target state of the system, the HLD is decomposed into features, each feature is decomposed into **tasks**, and agents implement the tasks. This spec gives the one word that every user-visible text, every agent-facing text, and the code use for each concept, and the names of the agent tools. It also lists the names that stored data keeps, so that a project of an older build opens with no migration.

## Functional requirements
1. **PVC-FR-KTWB** The vertical panel of `../ui/CHG-changes.md` is the **Commits** panel in every user-visible text: its activity-bar toggle, its header, and each action that opens it, which reads **Open Commits**.
2. **PVC-FR-HMJD** One job for an agent, with its text, is a **task** in every user-visible text, and two or more are **tasks**. It is the object that `DRS-task-storage.md` stores. The panel of `../ui/DRP-tasks-panel.md` is the **Tasks** panel.
2. **PVC-FR-WQDF** A task that a delivery plan holds is **in the plan**, and each other task is **not in the plan**, in every text that tells the two apart. The action that puts a task into the plan is **Add to the plan**. An item of the plan that links to no task has **no text**.
    - *Why:* one word for the job needs a second word for its place, or "create the task of this task" is the result.
3. **PVC-FR-ZQRE** A graduation of `GRD-graduation.md` is an **implementation** in every user-visible text. The action is **Implement**, the terminal status is **Implemented**, the status of a task that a run holds is **Implementing**, and a graduation run is an **implementation run**.
4. **PVC-FR-QWAN** The section of the Runs bottom panel of `../ui/GRU-graduation-runs.md` and the project settings section of `../ui/SET-project-settings.md` that hold graduation runs and their limits are named **Implementation**.
4. **PVC-FR-TECB** An implementation agent that the application reaches through A2A or ACP (per `PAB-protocol-agent-backends.md`) is a **protocol backend** in every user-visible text, and its protocol is named **A2A** or **ACP**. A coding-agent CLI is never called a protocol backend.
4. **PVC-FR-TPEU** A message that the author gives a live turn of an implementation run (per `RST-run-steering.md`) is **steering** in every user-visible text, and the run's list of them is **Author steering**.
5. **PVC-FR-NEXL** The folder that a propose run writes in `openspec/changes/<name>/` is the **OpenSpec change** in every text outside its own tab. A step of its `tasks.md` is an **OpenSpec task** in every text that can name a task of PVC-FR-HMJD too.
6. **PVC-FR-VBPY** One proposed hunk of a proposal to the text of a task is an **edit**, in agent-facing text and in the user-visible text of that proposal.
7. **PVC-FR-CUAT** Every agent-facing text uses the words of PVC-FR-HMJD, PVC-FR-ZQRE, PVC-FR-NEXL, and PVC-FR-VBPY. Agent-facing text is every prompt under `resources/prompts/`, every built-in skill under `resources/skills/`, the text that the backend writes into the input of a turn, and every tool description, parameter description, and refusal message.
8. **PVC-FR-RWDM** The agent tools carry exactly the names of the **Tool names** table of the contract surface. A tool that acts on an OpenSpec change has `openspec` in its name. A tool that acts on a task of PVC-FR-HMJD has `task` in its name.
9. **PVC-FR-LGYT** A stored tool call that carries a **legacy name** of the **Legacy names** table is read as a call of the tool's current name, where the stored call is read again: in the history that a turn sends to a model, in the exchange replay of `../ai/ERP-exchange-replay.md`, and in the activity of `../ui/CTA-comment-agent-turns.md`.
10. **PVC-FR-PXOE** A legacy name maps to a current name only for a conversation whose target kind the **Legacy names** table gives for that name. A stored call with any other name, or on another target kind, keeps its name.
    - *Why:* three legacy names were the names of an OpenSpec tool and later of a task tool, so the target kind alone tells which tool an old call used.
11. **PVC-FR-SQAF** `read_task` and `measure_document` accept `change_id` and `draft_id` as aliases of `task_id`. `propose_plan_changes` accepts the `op` values `new_change` and `new_draft` for `new_task`, `modify_change` for `modify_task`, and `drop_change` for `drop_task`, and the field `change` for `task`. The schema that a model receives names the current names alone.
11. **PVC-FR-XKRM** A stored skill path that starts with a legacy skill folder of the **Legacy skill folders** table is read as a path in the current folder.
12. **PVC-FR-JBPC** The activity status of a call with a legacy name is the status of its current name (per `../ui/CTA-comment-agent-turns.md` CTA-FR-HEYB).
13. **PVC-FR-TKJW** A field of a tool output that names a task of PVC-FR-HMJD has `task` in its name. `read_task` and `search_tasks` return the id of a task as `task_id`, and `search_tasks` returns its matches in a `tasks` list.
14. **PVC-FR-MBQE** A storage commit that the application makes on the `synthesis` branch has the subject `synthesis: update <n> files` (per `PST-project-storage.md` PST-FR-YWXF). A commit that an older build made keeps its subject.
15. **PVC-FR-ODXM** The names of the **Stored names** table do not change. The code uses the word task for them, and gives the stored name only where a record is read or written. A record that goes to the frontend unchanged keeps its stored field names there. Spec codes do not change.
    - *Why:* a new stored name needs a migration of each project and of the branch that its computers share.
16. **PVC-FR-HGTI** A specification uses "task" for a task of PVC-FR-HMJD, and "graduation" as the internal name of an implementation of PVC-FR-ZQRE. It quotes a stored name of PVC-FR-ODXM as it is stored. A user-visible label that a specification quotes uses the words of this spec.
17. **PVC-FR-JCWO** Every user-visible text of the Factory uses the words of the **Factory vocabulary** table: **Factory**, **goal**, **package**, **Go**, **shelf**, **merge rule**, **milestone**, **release**, **autonomy level** with its three levels, **role slot**, **proof of delivery**, **off-HLD**, and **HLD gap**.
17. **PVC-FR-YHBG** In the Factory, the text of a task is the Markdown text that `DRS-task-storage.md` stores, or an OpenSpec change of PVC-FR-NEXL where OpenSpec mode is on. No user-visible text and no agent-facing text says "change request".
17. **PVC-FR-LGCG** The autonomy levels read **Step by step**, **Batch**, and **Run to next gate** in every user-visible text. Their stored values are `step`, `batch`, and `next_gate`.
17. **PVC-FR-MHUU** The one conversation of a project is the **Dashboard conversation** in agent-facing text, and has no name in user-visible text: a control names the agent, and a view of it in another tab is called **Project**. No user-visible text says Factory Floor.
17. **PVC-FR-KQNC** The agent that keeps the approved work moving is named by its nickname in every user-visible text, which is Gerald unless the author chose another agent. **Maintainer** is an internal name alone. No user-visible text says Maintainer, decision inbox, or brief.
17. **PVC-FR-UFTN** A GitHub draft pull request, a draft item of a GitHub Project, and the GitHub review state **Changes requested** keep their GitHub names. A GitHub issue that the author can claim is an **issue**, and the claim makes a task.

## Contract surface
This spec registers no command and no event. It holds the tables that the requirements above use.

**Vocabulary**

```
concept (internal name)                    user-visible and agent-facing word
-----------------------------------------  ----------------------------------
Changes panel (CHG)                        Commits panel
task (DRS)                                 task
Tasks panel (DRP)                          Tasks panel
graduate / graduated / graduating          Implement / Implemented / Implementing
graduation run                             implementation run
Graduation (Runs section, settings)        Implementation
task template                              task template
OpenSpec change (OSM)                      OpenSpec change
proposed hunk of a task proposal           edit
sub-agent job (DLG)                        delegated work
```

**Factory vocabulary**

```
concept (internal name)                    user-visible and agent-facing word
-----------------------------------------  ----------------------------------
Factory (FOR)                              Factory
Factory discussion, surface floor (FDS)    Dashboard conversation; Project (view)
factory inbox (DIB)                        Waits for you; decision inbox (agents)
work queue (WQU)                           the name of the milestone; work queue
release label of milestones (DSR)          release
autonomy level step / batch / next_gate    Step by step / Batch / Run to next gate
factory brief (FBR)                        Since <instant>; brief (agents)
focus of the brief (FBR)                   goal
merge rule ask / when_green (FMR)          Ask me / Merge when green
item with a shelf entry (FOR)              on the shelf
role slot planning / floor / reconcile /   role slot: Planning / Dashboard /
  architecture                               Reconcile / Architecture
proof (POD)                                proof of delivery
item that cites no HLD feature             off-HLD
HLD gap (HLI)                              HLD gap
task of a feature with a plan item         task in the plan
task of a feature with no plan item        task not in the plan
```

**Tool names**

```
tool                               spec
---------------------------------  -----------------------------------------------
search_tasks                       ../tools/DST-task-search-tool.md
read_task                          ../tools/RDT-read-task-tool.md
propose_task_edits                 ../tools/PDC-propose-task-changes-tool.md
decide_task_edits                  ../tools/DDC-decide-task-changes-tool.md
propose_new_task                   ../tools/PND-propose-new-task-tool.md
read_implementation_file           ../tools/RGF-read-graduation-file-tool.md
propose_openspec_change_edits      ../tools/PCE-propose-change-edits-tool.md
decide_openspec_change_edits       ../tools/DCE-decide-change-edits-tool.md
propose_new_openspec_change        ../tools/PNC-propose-new-change-tool.md
request_openspec_change_action     ../tools/RCA-request-change-action-tool.md
```

**Legacy names**

```
legacy name               current name                      target kind
------------------------  --------------------------------  ------------------
search_drafts             search_tasks                      every kind
read_draft                read_task                         every kind
propose_draft_changes     propose_task_edits                every kind
decide_draft_changes      decide_task_edits                 every kind
propose_new_draft         propose_new_task                  every kind
search_changes            search_tasks                      every kind
read_change               read_task                         every kind
propose_change_edits      propose_task_edits                not change
decide_change_edits       decide_task_edits                 not change
propose_new_change        propose_new_task                  not change
propose_change_edits      propose_openspec_change_edits     change
decide_change_edits       decide_openspec_change_edits      change
propose_new_change        propose_new_openspec_change       change
request_change_action     request_openspec_change_action    change
```

The target kind `change` is an OpenSpec change (per `../ai/CVL-conversation-loop.md` CVL-FR-EZKH). An implementation turn replays no stored tool call, so `read_graduation_file` has no row.

**Legacy skill folders**

```
legacy folder       current folder
------------------  ------------------------
surface-draft       surface-task
surface-change      surface-openspec-change
change-requests     task-planning
```

**Stored names**

```
place                                       stored names
------------------------------------------  ---------------------------------------
`synthesis` branch and project folder       .synthesis/drafts/, draft.toml,
                                              new-drafts/, originalDraftId, drafts
project.toml, local.toml                    draftTemplate, drafts_panel, draftId
app data folder of a repository             drafts/<id>/comments/
comment and statistics logs                 target kind draft, draftId,
                                              new_draft_proposal, new_draft_subject,
                                              draft_history_entry
proposals, history, publications            draftId, createdDraftId, new_draft,
                                              draft_discussion, draft_comment
run records, queue, run notes, proofs       draftId, draftName
                                              changeRequestFeatureId
plan rows, Flow file, delivery overlay      new_draft, modify_draft, drop_draft,
                                              draftId, draft
Factory state and journals                  draftId, draft, no_change_request,
                                              change_request (surface)
layout and saved tabs                       draftDiscussionRatios,
                                              draftDiscussionHidden, drafts, draft
```

## Non-functional requirements
- A project that an older build of the application wrote opens and works without a migration.
