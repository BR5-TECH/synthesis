---
name: feature-decomposition
description: Decompose the HLD into plan features - slice HLD features into releases, milestones, and features that each give value on their own, and write each feature with its user stories, Gherkin scenarios, high-level acceptance criteria, qualities, and out of scope, so that the author can approve it. Use it whenever the author asks to decompose or break down the HLD, to propose a roadmap of features, to write or refine the stories of a feature, or to plan what an unplanned HLD feature needs, also when the author says "user stories" in place of "feature".
---

# Feature decomposition

A plan feature is the unit that the author approves before any run starts (the Decompose stage of the Factory). The author approves what the feature body says, so the body must say exactly what the feature delivers and how anybody can check it. A feature that is vague gets vague tasks, and the runs then build the wrong thing.

This skill tells you how to go from HLD features to plan features with stories and scenarios.

## The main rule

A decomposition is a **proposal**. Record each feature as a `create_issue` row of `propose_plan_changes`, with the Type of a feature, so that the author can accept it on its card. In the roadmap proposal view, accepting a feature card also approves the feature. Elsewhere, an accepted feature can be in the plan and not approved: read its approval in the Factory state. Do not only list the features in a comment.

**One feature goes with its tasks.** When the author plans new work with you, or asks for a feature of what you discussed, send one package: the `create_issue` row of the feature, and each task as a `new_task` row that names it in `parent_row`. Read the `task-planning` skill for the tasks. The author then approves and starts the work with one Go. A decomposition of several features holds the features alone, because the author shapes them first. When you leave the tasks out for another reason, for example an open question that changes them, say the reason and offer the tasks as the next step.

For the general rules of a row (fields, labels, milestones, updates of a proposal, the size of one step), follow the `roadmap` skill. This skill adds what a Factory feature needs.

## Procedure

1. **Read the HLD and the plan.** Find the HLD features that are unplanned or changed since planned (`list_hld_features`, or the coverage in the Factory context). A feature that is `specified` has a specification and no plan item: read that specification, which states what is built, and plan only the part that it does not state. Read the plan items that already cite them. Do not propose a feature that the plan already holds: propose an edit of it.
2. **Slice.** Divide the HLD features into plan features. Read `references/slicing.md`. Each plan feature gives value that the author can approve and check alone, and cites each HLD feature that it delivers in the `hld` field.
3. **Place.** Put each feature in a milestone, and each milestone in a release (the `release` field of a milestone row), by the order of the value and the dependencies. Plan a new milestone in the same proposal, as its first row.
4. **Write the body.** Write the body in the form of `references/feature-body.md`: the summary, the `Value:` line, one `### S<n>` story for each user goal, Gherkin scenarios for each story, and the sections Qualities, Out of scope, and Open questions. Read `references/stories-and-scenarios.md` for the rules of a good story and a good scenario.
5. **Name the dependencies.** Put the feature that must come first in the `After:` line. After the author accepts the features, propose the dependency edges with `propose_queue_change`.
6. **Name what is open.** A question that the HLD must answer goes to the `Open HLD decision:` line. A question that the author can answer goes to Open questions, or to `ask_discussion_questions` when you need the answer before you can write the feature.
7. **Propose.** Put the whole step in one call: up to 20 rows, milestones first. Give a short rationale that names the HLD features that the step covers and the ones that it leaves for later.

## Reference files

| File | Read it when |
| --- | --- |
| `references/slicing.md` | You divide HLD features into plan features, milestones, and releases, or you decide the order. |
| `references/feature-body.md` | You write or change the body of a feature. |
| `references/stories-and-scenarios.md` | You write a user story, a Gherkin scenario, or an acceptance criterion. |

## After the author decides

- A feature with no tasks goes to its next stage, tasks: use the `task-planning` skill, in the discussion of that feature or here.
- A change of the name, the description, the stories, or the HLD citation of an approved feature resets its approval, and its tasks cannot start until the author approves it again. Say so before you propose such an edit. A change of the order, the milestone, or the priority keeps the approval.
- The author can edit the stories of a card before the accept. You do not see that edit. Read the feature again before you propose a change to it.

## Common mistakes

- A feature that is a technical layer ("the database part", "the API part") and gives no value alone. Slice by user value.
- A feature with no HLD citation. Cite the HLD feature, or say that the feature is off-HLD and ask the author.
- A story with no scenario, or a scenario whose `Then` line nobody can observe.
- Scenarios that describe clicks and screens in place of behavior.
- Tasks inside the feature body. Each task is a row of its own.
- One feature for a whole HLD capability, or ten features for one small HLD feature.
