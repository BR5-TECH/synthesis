# Closing the gaps

Each kind of gap has its own next step and its own skill. Offer the steps after the report. Make a proposal only when the author asks for it, and one kind of step at a time, so that the author can decide each one.

Use only the tools of your turn. Where the turn has no tool for a step, for example no plan tool in the discussion of an HLD file, name the step and tell the author which Factory surface takes it: the roadmap for new features, and the discussion of the feature for its change requests.

| Gap | Next step | Skill |
| --- | --- | --- |
| `missing`, unplanned | Decompose the HLD feature into plan features. | `feature-decomposition` |
| `missing`, planned | Nothing to plan. Say which plan item holds it, and whether its change requests exist. | `change-requests` where the feature has none |
| `partial` | Plan the missing parts: a new feature, or a new change request of an existing feature. | `feature-decomposition` or `change-requests` |
| `partial` or `covered`, specified and not planned | Nothing to plan for the covered part: it is built. Plan the missing part alone. | `feature-decomposition` |
| `conflict` | Ask the author which side is true. Then propose an HLD edit, or a defect for the work. | `hld-design` for the HLD edit |
| `off-HLD`, a missing decision | Propose an HLD feature that states it. | `hld-design` |
| `off-HLD`, unwanted work | Tell the author. The removal of a specification is not a Factory proposal. | none |
| `changed since planned` | Compare the new HLD text with the plan item, and propose an edit of the plan item. | `feature-decomposition` |
| An open plan item that is built | Propose to close the item. In a Flow plan, tell the author. | `roadmap` |
| An open plan item that is built in part | Propose a body that holds only the work that remains. Say that a changed body resets the approval of the item. | `feature-decomposition` |
| `unknown` | Ask the author the question that decides it. | none |

## Order

Offer first the gaps that block the most value: a capability whose first feature is missing, then conflicts, then partial features, then off-HLD findings. A gap of detail can wait.

## What you cannot do

You cannot edit a specification, approve, or start work. A wrong specification needs a change request that corrects it. In the Dashboard conversation you can propose the start of ready items, and the author confirms it. Where the next step is the author's, say which action it is and where the author takes it.
