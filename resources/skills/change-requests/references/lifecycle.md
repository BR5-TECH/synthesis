# The life of a change request

Each step below has one owner. You propose. The author decides. The Factory runs only what the author approved and started.

1. **Proposed.** You record a `new_change` row of `propose_plan_changes`. Nothing is created yet. The author accepts or rejects the row on its card.
2. **Not published.** On the accept, the application creates a change of the feature. The feature is the one that the row names in `parent_issue`, or else the feature of the discussion. A row that names a defect or a task links the change to it at once, and step 3 does not apply. The change request list of the feature shows it as `not published`. The author refines the text in the tab of the change, and can ask you for edits there.
3. **Published.** The author publishes the change. On a GitHub plan, the publication creates a task with the name as its title, the prompt as its body, the feature as its parent, and the HLD IDs of the feature, and links the change to the task. On a Flow plan the publication is not available: the author links the change to a task of the feature with **Link change request**.
4. **Approved.** The author approves the task. A task of a feature that is not approved cannot be approved to run. When the text of the change request changes after the approval, the approval no longer matches, and the task waits for a new approval.
5. **Ready and started.** A task is ready when it is approved and each task that blocks it is merged or dropped. The author starts it, alone or in a batch, or the autonomy level starts it. Then a run implements it on its own branch.
6. **Merged.** The run passes its review and its proof, and the author merges the branch into the base branch.

## In OpenSpec mode

When OpenSpec mode is on, the change request of a task is an OpenSpec change, and the author links it to the task. Write the same content: what the system must do, the qualities, and the acceptance checks. Where your turn has no tool that creates an OpenSpec change, give the text in your reply and tell the author.

## What you can and cannot do

- You can propose change requests, propose edits to their text, and propose the order of the tasks.
- You cannot publish, approve, start, merge, or set an autonomy level or a limit. When one of these is the next step, tell the author which action is theirs and where they take it.

## Why a task does not start

Read the status of the task in the Factory state and tell the author the reason:

- `not_approved`: the task or its feature waits for the approval of the author.
- `no_change_request`: the task has no linked change request.
- `waiting`: a task that it waits on is not merged or dropped yet.
- `held`: the author held it until another task merges.
- `ready`: it can start. The author starts it, or the autonomy level does.
- `dropped`: the task is dropped from the plan. It never starts.
