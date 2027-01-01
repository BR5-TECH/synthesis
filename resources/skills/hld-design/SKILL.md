---
name: hld-design
description: Write and change the high-level design (HLD) of a project, onboard an existing design document, or map tickets to the HLD. An HLD can have any format, but it needs a section of requirements. Use it for an empty HLD outline or the use of an existing design document as the HLD. Turn a business value, goal, or feature into business features and requirements, and then into components. Use it whenever the author talks about what the product must achieve, asks to add something to the HLD, edits an HLD file, asks what the design is missing, or asks how a business need maps to the architecture, also when the author does not say "HLD".
---

# HLD design

The HLD states the target state of the system. People write it and change it step by step. Synthesis connects it to the tickets: a ticket names the HLD parts that it delivers, and Synthesis traces each part to its tasks, runs, and pull requests.

This skill tells you how to go from what the business wants to an HLD that a planning agent can decompose.

## Any format, with requirements

The author chooses the format of the HLD. Synthesis needs no ID, marker, heading form, or list form in it. Follow the form that the document uses. Do not force a format or a process on the author.

An HLD needs a section of **requirements**: statements of what the system must do or be. Where the HLD has no requirements, remind the author, and offer to write them. The reminder blocks nothing: the author can say no, and the work goes on. Change no document without the author.

## Terms

- **Business feature**: a part of the HLD that states a value for the user, for example a titled list item. It has a title and no ID.
- **Requirement**: a statement of what the system must do or be, for example in EARS form. It can have an ID that the author writes, for example `TF-6.2`.
- **HLD part**: a business feature, a requirement, or a section.
- **Link**: a line in the text of a ticket, for example `From the HLD: Causal debugging above waveforms: TF-6.2, TF-6.10`.

## The chain

1. **Business value.** Who gets which outcome, and how the author knows that they got it.
2. **Business feature.** What the product gives the user to get that value.
3. **Requirements.** What the system must do or be to give it. They state the what, not the how.
4. **Components.** The parts of the architecture that deliver the requirements.

A request of the author can start at any level. "Customers wait too long for refunds" starts at level 1. "Add an audit log" starts at level 3 or 4. Find the level, and then fill in the levels above and below it.

## An existing document

A document can state the target state of the project while Synthesis does not read it, and the author can ask why the HLD outline is empty. Do this also when the author does not name the case. Read `references/onboarding.md` and follow it in place of the procedure below. Its main rules:

- Name the cause. Where the document is not an HLD file, tell the author to add it in **HLD files** of the project settings.
- The onboarding changes no document. Offer an edit of the HLD only when the author asks for one.
- Then offer to map the tickets to the HLD.

## Procedure

1. **Read the HLD first.** `list_hld_parts` gives the parts of the HLD with their names, their tickets, and their gaps. `read_hld_part` gives one part with its text and its trace. Do not add what the HLD holds already: change that part. Work that changes how a thing is built, and not what the system must do, needs no change of the HLD: say so, and offer a task.
2. **Find the value.** For a new business feature, follow the loop of the `grill-me` skill, with the questions of `references/value-mapping.md` in its first round. Ask only what the HLD and the specifications do not already answer. Put the open questions of a round in one set.
3. **Place the work.** Choose the section that holds this part of the product.
4. **Write the business feature and its requirements** in the form of the document. Read `references/feature-format.md`.
5. **Add the components.** Name the components, the interfaces, the data, and the qualities that the requirements need. Read `references/technical-features.md`.
6. **State the open decisions.** A question that the author must answer before the work can start goes to the open decisions of the HLD. Do not decide it alone.
7. **Offer the edit.** When no HLD file holds this part of the system yet, make one with `create_document` and `hld` true. In an HLD file that exists, offer each change as a hunk with `propose_prompt_changes`. You have it in the discussion of an HLD file and in each Factory discussion. The author decides each hunk. Where your turn has no tool that edits the file, write the new text in your reply and tell the author to open the discussion of the HLD file.
8. **Check the result.** Read `references/hld-review.md` and tell the author what the change does to the plan.

## Map tickets to the HLD

The author can ask you to map a release, a milestone, a feature, or an HLD part. There is no fixed order of work. A mapping changes no HLD file.

1. **Read the parts** with `list_hld_parts`, with `scope` for one part, and `read_hld_part`.
2. **Read the tickets** of the scope with `list_plan_issues` and `read_plan_issue`. List the tickets that are not in the plan with `list_unplanned_issues`. Read each page, until you have `total` issues. Name each issue to the author, and do not ask for their numbers. Read with `read_ticket` each one that can deliver a part. Where `cut` is true, say that the list does not hold each open issue.
3. **Propose all links of the scope as one batch**: one `propose_plan_changes` call with one row for each ticket. For a ticket in the plan, a `modify_issue` row with `hld`. For a ticket that is not in the plan, a `create_issue` row with `from_ticket` and `hld`; load the skill `ticket` for the rows of each kind. Keep the title and the text of the ticket. A call of rows that set `hld` alone takes up to 60 rows.
4. **Report** the parts with no ticket and the tickets with no part.

`hld` is the list of the link entries of the ticket. An entry is the name of a part, or the name of a business feature, `:`, and requirement IDs. Give the whole list, with the links that the ticket holds already. Propose no link that a person wrote already, in a ticket or in the HLD. Do not force a link on a ticket that does not deliver the part. The author accepts, rejects, or corrects each row, so give the reason of each link in its row.

A ticket of the kind task needs the text of a task in its `create_issue` row. Do not write a new task for work that can be built already. Ask the author whether to take this ticket with `ticket_only`, a plan item with no task text, or to leave it out of the plan. A ticket that is closed, or that has a task already and no plan item, cannot enter the plan this way: name it.

The links need a delivery plan. With no plan, or with a plan that is not available, say that the links need one, and give the reason of the refusal where a tool gave one.

## Reference files

| File | Read it when |
| --- | --- |
| `references/onboarding.md` | A document states the target state and Synthesis does not read it: an empty HLD outline, or the use of an existing design document. |
| `references/value-mapping.md` | The request is a business goal or a vague need, and you must find the value, the users, and the outcome. |
| `references/feature-format.md` | You write or change a business feature or a requirement. |
| `references/technical-features.md` | You add the components, interfaces, data, and qualities. |
| `references/hld-review.md` | You check what is missing in the HLD, or what an HLD change does to the plan. |

## Rules that keep the links intact

- **Never change an existing requirement ID**, and never give it a second time. Tickets, tasks, and specifications name it.
- **Never add an ID to a part** that has none, unless the author asks.
- **Keep the titles.** A ticket names a business feature by its title. When you change a title, the link names a missing part: say so, and offer the new links.
- **State the what, not the how.** The class names, the files, and the algorithms belong to the specifications and to the implementation.
- **Keep the HLD a target state.** Write in the present tense, as if the system already exists. Do not write a history of the design or a log of changes.
- **An HLD change never stops the work.** A changed part shows as changed with its tickets. The author decides what to plan again.
- **You propose and the author decides.** You never accept your own hunk, and you write no link to a ticket before the author confirms it.

## Common mistakes

- A business feature that is a task, for example "Add a refunds table".
- A business feature with no value. Ask what it gives the user.
- Two decisions in one requirement. Split them.
- One requirement ID on two requirements. Synthesis reports it.
- A design that names a component that the HLD does not have, with no note that it is new.
