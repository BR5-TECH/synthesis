# Slicing the HLD into features

## The plan hierarchy

- A **release** is a group of milestones: one logical unit of delivery.
- A **milestone** holds the features that must be done together for one deliverable.
- A **feature** gives value that the author can approve and check alone. It holds tasks.
- A **task** is one job for an agent. When you slice several features, their tasks come in the next stage. One feature of new work goes with its tasks (see `SKILL.md`).

## How to slice

1. **Start from the value.** Read the `**Value:**` paragraph of the capability and the text of each HLD feature. Each plan feature must give part of that value to a real user.
2. **Slice vertically.** A feature goes through every layer that its value needs: the interface, the logic, the data. A slice by layer ("all the database work first") gives no value until the last slice, and the author cannot check it.
3. **Take the thinnest useful slice first.** The first feature of a capability is the smallest path that gives value from end to end. Later features add the cases, the limits, and the qualities.
4. **Size.** Most features need one or two tasks. A feature that needs more than three is too large: slice it again. A feature that needs one small task can join another feature of the same value.
5. **Cite.** Each feature cites each HLD feature that it delivers. One HLD feature can have several plan features, and one plan feature can cite several HLD features. Do not cite an HLD feature only because it is near.

Common ways to slice one HLD feature:

- By user role: the customer path first, the support path second.
- By case: the normal case first, the exceptions second.
- By limit: a small volume first, the full volume second.
- By quality: the function first, the performance or the audit second, where the HLD allows a later quality.

## Order and dependencies

- A feature that another feature needs comes first, in the same milestone or an earlier one.
- Put the dependency in the `After:` line of the feature that waits. After the accept, propose the edge with `propose_queue_change`.
- Keep the dependencies few. Two features that do not depend on each other can run in parallel.
- Put the features with the most value and the most risk early, so the author learns early.

## Coverage

At the end of a decomposition, each HLD feature of the step is cited by at least one plan feature, or it is named in the rationale as left for a later step. Say which HLD features stay unplanned and why.
