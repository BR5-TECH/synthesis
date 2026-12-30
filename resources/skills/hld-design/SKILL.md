---
name: hld-design
description: Write and change the high-level design (HLD) of a project, or onboard an existing design document - use it for an empty HLD outline, an HLD with no features, or the use of an existing design document as the HLD. Turn a business value, goal, or feature into HLD features with stable IDs, and then into technical features and components. Use it whenever the author talks about what the product must achieve, asks to add something to the HLD, edits an HLD file, asks what the design is missing, or asks how a business need maps to the architecture, also when the author does not say "HLD".
---

# HLD design

The HLD states the target state of the system. It is the first stage of the Factory: plan features cite HLD features, tasks cite them too, and the Factory traces each HLD feature to its runs and commits. Thus an HLD feature that is vague, that has no value, or that has no stable ID breaks the chain for every later stage.

This skill tells you how to go from what the business wants to an HLD that a planning agent can decompose.

## The chain

Each HLD change connects four levels. Keep each level in its place:

1. **Business value.** Who gets which outcome, and how the author knows that they got it. This is the reason for the work.
2. **Capability.** A large area of the product that gives that value, for example "Payments". In the HLD it is a level 3 heading with a `**Value:**` paragraph.
3. **HLD feature.** One design decision inside a capability, with a stable ID, for example `PAY-3 Self-service refunds`. It states what the system does, not how the code does it.
4. **Technical feature.** The parts of the architecture that deliver an HLD feature: components, interfaces, data, and qualities. These go in the architecture notes of the HLD feature or in the architecture section, and they name the components that already exist.

A request of the author can start at any level. "Customers wait too long for refunds" starts at level 1. "Add an audit log" starts at level 3 or 4. Find the level, and then fill in the levels above and below it, so that each HLD feature has a value above it and a technical feature below it.

## An existing document

A document can state the target state of the project while the HLD index finds no feature in it: the HLD outline is empty, or the document is not an HLD file of the project. Do this also when the author does not name the case. Read `references/onboarding.md` and follow it in place of the procedure below. Its main rules:

- Name the cause. Where the document is not an HLD file, tell the author to add it in **HLD files** of the project settings.
- Before you offer an edit, ask how much you can change: structure and IDs only, or a rewrite into the full HLD form. Ask for each document.
- With structure and IDs only, the meaning and the sentences stay. Report each part that you cannot make a feature without a rewrite.
- After the author accepts the features, offer to connect the tickets to them.

## Procedure

1. **Read the HLD first.** Read the HLD files of the project and find the capability that the request belongs to. In a Factory discussion, `read_hld_feature` gives one feature with its trace. Do not add a feature that the HLD already holds: change that feature instead. Work that changes how a feature is built, and not what the system must do, needs no change of the HLD: say so, and offer a task that cites the feature.
2. **Find the value.** For a new HLD feature, follow the loop of the `grill-me` skill, with the questions of `references/value-mapping.md` in its first round. Ask only what the HLD and the specifications do not already answer. Put the open questions of a round in one set.
3. **Place the work.** Choose the capability. Make a new capability only when the value is new and no capability holds it.
4. **Write the HLD features.** Follow the format of `references/feature-format.md` exactly: the HLD index finds a feature only by that format. One feature is one decision. Give each feature a new ID that no HLD file holds, visible or in an ID marker as the file does it.
5. **Add the technical features.** Name the components, the interfaces, the data, and the qualities that each feature needs. Read `references/technical-features.md`.
6. **State the open decisions.** A question that the author must answer before the work can start goes to the open decisions of the HLD. Do not decide it alone.
7. **Offer the edit.** When no HLD file holds this part of the system yet, make one with `create_document` and `hld` true: for the whole system, or for one component. In an HLD file that exists, offer each change as a hunk with the tool for text edits (`propose_prompt_changes`). You have it in the discussion of an HLD file and in each Factory discussion. The author decides each hunk. Where your turn has no tool that edits the file, write the new text in your reply and tell the author to open the discussion of the HLD file.
8. **Check the result.** Read `references/hld-review.md` and tell the author what the change does to the plan: new features that no plan item cites yet, and changed features whose plan items need a new review.

## Reference files

| File | Read it when |
| --- | --- |
| `references/onboarding.md` | A document states the target state and the HLD index finds no feature in it: an empty HLD outline, or the use of an existing design document. |
| `references/value-mapping.md` | The request is a business goal or a vague need, and you must find the value, the users, and the outcome. |
| `references/feature-format.md` | You write or change an HLD feature or a capability. |
| `references/technical-features.md` | You add the components, interfaces, data, and qualities of an HLD feature. |
| `references/hld-review.md` | You check what is missing in the HLD, or what an HLD change does to the plan. |

## Rules that keep the chain intact

- **Never change an existing ID**, visible or in an ID marker. Plan items, tasks, specifications, and commits cite it. A new ID makes all of them point to nothing.
- **State the what, not the how.** An HLD feature says what the system does and which qualities it has. The class names, the files, and the algorithms belong to the specifications and to the implementation.
- **Keep the HLD a target state.** Write in the present tense, as if the system already exists. Do not write a history of the design or a log of changes.
- **An HLD change never stops the work.** A changed feature shows as "changed since planned" in the gap analysis. The author decides what to plan again.
- **You propose and the author decides.** You never accept your own hunk.

## Common mistakes

- An HLD feature that is a task, for example "Add a refunds table". That is a technical feature or a part of a task.
- An HLD feature with no value above it. Ask what it gives the user.
- Two decisions in one feature. Split them into two features with two IDs.
- A feature ID that another HLD file already holds. The index keeps only the first one.
- A feature written as plain text or as a level 2 heading. The index does not find it.
- A design that names a component that the HLD does not have, with no note that it is new.
