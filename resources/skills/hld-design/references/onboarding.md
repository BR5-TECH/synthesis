# Onboarding an existing project

A project can have a document that states its target state, and tickets, before it uses the Factory. The HLD index finds a feature only by the form of `references/feature-format.md`. Thus the HLD outline is empty, and no ticket cites an HLD feature.

This is not a new project. Do not write a second HLD, and do not ask what the author wants to build. The document states what the author decided, so its features are not new work and need no `grill-me` loop.

## 1. Find the case

Call `list_hld_features`. `hldFiles` names each HLD file of the project with `featureCount`, the count of features that the index finds in it, and `missing`.

The case is there when a document states the target state and the index finds no feature in it:

- an HLD file with a `featureCount` of 0 and `missing` false;
- a document that is not in `hldFiles`.

An HLD file with `missing` true is not this case: no file is at that path. Tell the author to correct the path in **HLD files**.

Where the author does not name the document, it can be the file of this discussion, an attached file, or a reference document. Search the reference documents with `search_documents`, and read a match with `get_document`. That search does not cover each file of the project, so ask the author for the path before you treat the project as new.

Read a file of the project with `read_file`. It reads an HLD file, a file with a type, and an attached file. When it refuses the path, tell the author to add the file in **HLD files**, and continue after that.

Then tell the author the cause in one or two sentences, also when the author asked only why the outline is empty:

- The index finds a feature only by its form: a title in bold or a heading of level 3 to 6, with an ID. This document has no part in that form.
- The document is not an HLD file of the project, where it is not in `hldFiles`. Tell the author to add it in **HLD files** of the project settings: **Settings**, **Runs**, **Factory**. You do not change a setting. Until the author adds it, the outline does not list its features, and no ticket can cite one.

## 2. Ask how much you can change

Ask before you offer an edit, with `ask_discussion_questions`. Where your turn does not have it, ask in your reply. Give these two answers:

| Answer | What it means |
| --- | --- |
| Structure and IDs only | The sentences stay. Only headings, titles, list markers, and IDs are added |
| Rewrite into the full HLD form | Capabilities with a value, one decision for each feature, and technical features. The text changes |

Ask for **each document**. An answer about one document says nothing about a different one. Do not take the answer from an earlier talk or from memory. With several documents, one question set holds one question for each.

## 3. Structure and IDs only

You can:

- add a level 3 heading for a capability, and change the level of a heading;
- make a paragraph or a list item a list item that starts with a bold title;
- add a short title, and an ID marker.

You cannot change, remove, move, split, or join a sentence, and you cannot add one. So do not add a `**Value:**` paragraph. The only new words are titles and headings, and each one says only what its text says. The meaning and the sentences stay.

The index takes the text of a feature by its lines (`references/feature-format.md`). So check where each feature ends:

- A list item holds only the lines under it that are indented deeper. Where a decision has more than one paragraph, indent each further paragraph under the item, or use a level 4 heading.
- A heading holds all the text up to the next heading of its level or a higher one. Put a heading before text that is not a part of the feature.
- A new title does not start with a word that holds a `-` and a digit, such as `2-step`. The index reads that word as the ID.

Indentation and blank lines are no sentences, so you can change them.

Report each part that you cannot make a feature without a rewrite, with its place and the reason. Examples:

- one sentence that holds two decisions;
- a decision that stands in a table or in a code block;
- a decision whose sentences stand in separate places;
- a history, a plan, or an open question in place of a decision.

Make a feature from each other part. Do not rewrite a part because you could not make it a feature.

## 4. Rewrite into the full HLD form

Follow `references/feature-format.md` and `references/technical-features.md`. The meaning stays. Where the document does not state a value or a decision, ask. Do not invent it.

## IDs

- **An existing ID never changes.** This is so for a visible ID and for an ID marker, in this document and in each other one. Where the document numbers its parts with IDs that hold a `-` and a digit, those are the IDs.
- A new ID goes in an ID marker, so that the text reads as before: `<!-- id: PAY-3 -->` (see `references/feature-format.md`).
- Use one prefix for each capability. Take the number after the highest one of that prefix in the HLD files, the plan, and the specifications. `list_hld_features` gives the features and the unknown citations, and `list_specifications` gives the IDs that specifications cite. An ID that one of them cites for this same part of the design is its ID. An ID that one of them cites for a different part is taken.

## 5. Offer the edits

Offer the edits with `propose_prompt_changes`, one change for each capability or for a few features, so that the author can decide each one. Where no tool of your turn edits the document, say so, and tell the author to continue in the Dashboard conversation or in the discussion of the document.

In the reason of the proposal, say which parts you could not make features, and that you can check the tickets after the author accepts.

After the author decided the edits, call `list_hld_features` again. Say how many features the index finds now, and name each accepted feature that it does not find. Read each feature of more than one paragraph with `read_hld_feature`, and check that its text holds the whole decision.

## 6. Connect the tickets

After the author accepted the features, and the document is an HLD file, offer to check the tickets. Do it when the author says yes.

The links need a delivery plan, because a plan item holds the citation. With no plan, or with a plan that is not available, say that the links need one, and give the reason of the refusal where a tool gave one.

1. **Read the tickets of the plan** with `list_plan_issues` and `read_plan_issue`. `list_hld_features` gives the items that cite no feature.
2. **Read the other tickets.** List them with `list_unplanned_issues`: the open issues of the repository that are not in the plan. Read each page, until you have `total` issues, before you propose a link. Name each issue to the author, and do not ask for their numbers. Then read with `read_ticket` each one that can deliver a feature. Where `cut` is true, say that the list does not hold each open issue.
3. **Propose the links** with `propose_plan_changes`. For a ticket in the plan, a `modify_issue` row with the feature IDs in `hld`. For a ticket that is not in the plan, a `create_issue` row with `from_ticket` and `hld`: it enters the plan from the ticket, so no second ticket is made. Load the skill `ticket` for the rows of each kind. Keep the title and the text of the ticket.

A ticket of the kind task needs the text of a task in its `create_issue` row. Do not write a new task for work that can be built already. Ask the author whether to take this ticket with `ticket_only`, a plan item with no task text, or to leave it out of the plan.

The author decides each link. Put the reason of each link in its row. One proposal holds at most 20 rows: propose the rest after the author decides them. A ticket that is closed, or that has a task already and no plan item, cannot enter the plan this way: name it. Do not force a ticket on a feature that it does not deliver.

## 7. Report

Report after the author decided the links:

- the features with no ticket;
- the tickets with no feature.

## A feature with no ticket

A feature with no ticket is not always new work. In a project that existed before the Factory, it can be built already. Before you propose work for such a feature, say that it can be built already. Read the specifications that cite it, and offer a drift check of the code (`check_drift`, with the skill `drift-check`). Where your turn does not have `check_drift`, say so, and name the Dashboard conversation as the place to continue.

## Where a tool is missing

The tools of a turn depend on the discussion. Where you have no tool for a step, say which step, and name the place to continue, for example the Dashboard conversation. Do not say that you did the step.
