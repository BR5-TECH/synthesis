# The life of a change request

Each step below has one owner. You propose. The author decides. The Factory runs only what the author approved and started.

1. **Proposed.** You record a `new_change` row of `propose_plan_changes`. Nothing is created yet. The author accepts or rejects the row on its card, or asks you for another split.
2. **No task yet.** On the accept, the application creates a change of the feature, and no task. The feature is the one that the row names in `parent_issue`, or else the feature of the discussion. A row that names a defect or a task links the change to it at once, and step 3 does not apply. The change request list of the feature shows it with the mark `no task yet`. The author refines the text in the tab of the change, and reworks the set with you in the change request tab: you propose `modify_change`, `drop_change`, and `new_change` rows.
3. **Task created.** When the author agrees with the scope, **Create tasks** makes the tasks of all change requests of the feature in one action: the name as the title, the prompt as the body, the feature as its parent, and the HLD IDs of the feature. It links each change to its task and adds the dependency edges.
4. **Approved.** The same action approves the tasks and the feature, unless the author turns that off. The author can also approve a task later. A task of a feature that is not approved cannot be approved to run. When the text of the change request changes after the approval, the approval no longer matches, and the task waits for a new approval.
5. **Ready and started.** A task is ready when it is approved and each task that blocks it is merged or dropped. The author starts it, alone or in a batch, or the autonomy level starts it. Then a run implements it on its own branch.
6. **Merged.** The run passes its review and its proof, and the author merges the branch into the base branch.

## In OpenSpec mode

When OpenSpec mode is on, the change request of a task is an OpenSpec change, and the author links it to the task. Write the same content: what the system must do, the qualities, and the acceptance checks. Where your turn has no tool that creates an OpenSpec change, give the text in your reply and tell the author.

## What you can and cannot do

- You can propose change requests, propose edits to their text, propose to merge or drop them, and propose their order.
- You cannot create the tasks, approve, start, merge, or set an autonomy level or a limit. When one of these is the next step, tell the author which action is theirs and where they take it.

## Why a task does not start

Read the status of the task in the Factory state and tell the author the reason:

- `not_approved`: the task or its feature waits for the approval of the author.
- `no_change_request`: the task has no linked change request.
- `waiting`: a task that it waits on is not merged or dropped yet.
- `held`: the author held it until another task merges.
- `ready`: it can start. The author starts it, or the autonomy level does.
- `dropped`: the task is dropped from the plan. It never starts.
