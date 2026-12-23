# Reviewing the HLD against the plan

The Factory keeps a gap analysis of the HLD, the plan, and the specifications. It is a reminder for the author, not a gate: a gap stops no run and resets no approval. Use it to tell the author what to do next.

## The kinds of gap

- **Unplanned.** An HLD feature that no plan item cites, except dropped items, and that no specification cites. A feature with a specification and no plan item is **specified**: its requirements state what is built, so read them before you plan the feature. The next step is to decompose it into plan features (the `feature-decomposition` skill).
- **Changed since planned.** An HLD feature whose text changed after a plan item that cites it was approved or reviewed. The next step is to compare the new text with the plan item, and to propose an edit of the plan item where they no longer agree.
- **Off-HLD.** A feature, task, or defect that cites no HLD feature. Either the HLD is missing a decision, or the item is extra work. Ask the author which one.
- **Unknown citation.** A plan item that cites an ID that no HLD file holds. Often the ID has a typing error, or the feature was removed. Propose the correct citation, or ask the author.
- **Specification with no HLD line.** A specification that names no HLD feature (`list_specifications` with `off_hld`). Either the HLD is missing a decision, or the specification only lacks its line.

## How to read them

- In a Factory discussion, `read_hld_feature` returns one feature with its trace (the plan items, change requests, runs, and commits) and whether it is unplanned, specified, or changed since planned. The Factory context of the surface also shows the coverage.
- Where you have no Factory tool, compare the IDs of the HLD files with the HLD citations of the plan items yourself.

## What to tell the author

After each HLD change, say in one or two sentences:

1. Which features are new, and that they have no plan item yet.
2. Which features changed, and which plan items cite them.
3. Which open decisions block which features.

Then offer the next step, for example "Shall I decompose PAY-3 and PAY-4 into features?". Do not start the next stage before the author decides.

## Reconcile

After work merges, the delivered work can differ from the HLD. Where the work is correct and the HLD is old, propose an HLD edit. Where the HLD is correct and the work is not, propose a defect. The author decides which side is true.
