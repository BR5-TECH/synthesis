# The life of a task

Each step below has one owner. You propose. The author decides. The Factory runs only what the author approved and started.

1. **Proposed.** You record a `new_task` row of `propose_plan_changes`. Nothing is created yet. The author accepts or rejects the row on its card, or asks you for another split.
2. **Not in the plan.** On the accept, the application creates a task of the feature. It does not add the task to the plan. The feature is the one that the row names in `parent_issue`, or else the feature of the discussion. A row that names a defect or a task of the plan links the new task to that plan item at once, and step 3 does not apply. The task list of the feature shows the task with the mark `not in the plan`. The author refines the text in the tab of the task, and reworks the set with you in the tab of the feature: you propose `modify_task`, `drop_task`, and `new_task` rows.
3. **In the plan.** When the author agrees with the scope, **Add task to the plan…** makes a plan item for each task of the feature in one action: the name as the title, the prompt as the body, the feature as its parent, and the HLD links of the feature. It links each task to its plan item and adds the dependency edges.
4. **Approved.** The same action approves the tasks and the feature, unless the author turns that off. The author can also approve a task later. A task of a feature that is not approved cannot be approved to run. When the text of the task changes after the approval, the approval no longer matches, and the task waits for a new approval.
5. **Ready and started.** A task is ready when it is approved and each task that blocks it is merged or dropped. The author starts it, alone or in a batch, or the autonomy level starts it. Then a run implements it on its own branch.
6. **Merged.** The run passes its review and its proof, and the author merges the branch into the base branch.

## In OpenSpec mode

When OpenSpec mode is on, the text of a task in the plan is an OpenSpec change, and the author links it to the plan item. Write the same content: what the system must do, the qualities, and the acceptance checks. Where your turn has no tool that creates an OpenSpec change, give the text in your reply and tell the author.

## What you can and cannot do

- You can propose tasks, propose edits to their text, propose to merge or drop them, and propose their order.
- You cannot add the tasks to the plan, approve, start, merge, or set an autonomy level or a limit. When one of these is the next step, tell the author which action is theirs and where they take it.

## Why a task does not start

Read the status of the task in the Factory state and tell the author the reason:

- `not_approved`: the task or its feature waits for the approval of the author.
- `no_text`: the task is in the plan, and it has no text yet.
- `waiting`: a task that it waits on is not merged or dropped yet.
- `held`: the author held it until another task merges.
- `ready`: it can start. The author starts it, or the autonomy level does.
- `dropped`: the task is dropped from the plan. It never starts.
