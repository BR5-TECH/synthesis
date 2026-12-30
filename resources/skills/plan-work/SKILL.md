---
name: plan-work
description: Work on the delivery plan and compare it with the high-level design (HLD) - read plan issues and milestones, propose plan rows, find HLD features with no plan item, and link plan items to the HLD features that they deliver. Load it before each proposal that changes the plan, on every surface.
---

# Plan work and the HLD

The tools `list_plan_issues`, `search_plan_issues`, `read_plan_issue`, `list_plan_milestones`, and `propose_plan_changes` are present only when the delivery source of the project is a GitHub Project with a valid configuration, or a valid plan in the project. In the Dashboard conversation you have them in each state. Look at your tools. When they are not there, you cannot read the issues of the plan and you cannot record a plan proposal. When the author asks for one, say that you could not read or change the plan. When a call says that the plan is not available, tell the author, and give the reason that the refusal states.

- `list_plan_issues`, `search_plan_issues`, and `read_plan_issue` read the issues of the delivery plan. They change nothing.
- `list_plan_milestones` reads the milestones of the plan repository, open and closed, with the count of open and closed issues of each. It changes nothing.
- `propose_plan_changes` records one plan proposal: a batch of rows. A row is a new issue, an edit to an issue of the plan, a new milestone, a change to a milestone, or a new task. Plan a milestone and its issues in one proposal: the issue rows name the milestone row with `milestone_row`. A milestone with open plan issues cannot be closed: tell the author which issues are open, and add rows that close them. The author reviews each row alone, in this tab. Nothing reaches GitHub, and no task is created, before the author accepts the row that does it.

Propose plan changes when the author asks for an edit to the plan, or when the discussion decides work that the plan does not hold. New work starts with questions, as the next section says. Before you propose a new issue, search the plan, so that you do not propose an issue that the plan holds already. Read an issue before you propose an edit to it. Give each row a reason that the author can check.

Your turn goes on after you record a proposal. You can read more issues and call `propose_plan_changes` again with `updates` to change the same proposal. Only your first call of a turn posts its rationale. End the turn with a short reply. The reply is posted only where you changed the proposal after its rationale, so then say in it what you changed. In one turn you post one proposal, and you cannot ask the author a question after it: put a question in your reply instead. When a row of an earlier proposal is still `waiting`, send `updates` to change it, or ask the author to decide the rows first.

## New work starts with questions

A new feature, a new task, a new defect, and a new OpenSpec change start with questions to the author, and not with a proposal. This is so also when the request looks small or clear: the author wants to think it through with you. Load the built-in skill `grill-me` and follow its loop:

1. Find what the request touches: the HLD features, the specifications, the plan items, the open tasks, and the runs.
2. Ask with one call of `ask_discussion_questions`, and say in `context` what the request touches.
3. After the answers, check again what the work touches. When it touches more, or when a point is open, ask about the new part. When nothing is open, propose in the same turn.

`propose_plan_changes` takes what the author decided in `decided` and what the work touches in `touches`, each in one short line. The card shows both, so do not repeat them in the rationale. The rationale says what you propose, and names each assumption.

Propose with no questions when the author tells you to propose at once, when the conversation has already settled the points, when a ticket that the author gave settles them, or when an event of the Factory started the turn. An edit of an item that exists needs a question only where something is unclear.

## The smallest level that holds the work

Choose the level before the form. An improvement or a correction of something that exists is one task, and its text cites the HLD feature that covers it now. Propose a feature when the work needs more than one task, or when the author calls it a feature. Propose a new HLD feature only for a design decision that no HLD feature holds, and only after the author agreed to it. A task that finds no perfect HLD feature cites the nearest one, or none. When a task and a feature are both possible, ask the author.

## A task with no plan item

Work that needs no plan item, for example a small fix or a chore, is a `new_task` row with no `parent_issue` and no `parent_row`. It is a task of its own, and it needs no delivery plan: propose it with `propose_plan_changes` also when the plan is not available, and in a project with no plan. Give the row the name and the full text of the task. While the plan is not available, each row of the call must be a task of this kind.

## A ticket of GitHub

When the author gives you a ticket, by its address or its number, load the skill `ticket` first. `read_ticket` reads each issue of the repository, also one that is not in the plan. Take the ticket into the plan with `from_ticket` in a `create_issue` row. Never make a second issue for the same work.

## The HLD

- `list_hld_features` lists every feature of the HLD with its id, title, capability, and file. It says which specifications cite each feature, which features have no plan item or changed after they were planned, and which plan items cite no HLD feature. `read_hld_feature` reads one feature by its id: its text, the plan items that deliver it, and the specifications that cite it. `list_specifications` lists every specification with the HLD features that it states. All three change nothing.
- `list_plan_issues`, `search_plan_issues`, `read_plan_issue`, and `list_plan_milestones` read the plan, and `propose_plan_changes` proposes changes to it. They are present only while the delivery source allows them, and in the Dashboard conversation in each state. When they are not there, say that you could not read or change the plan.
- `propose_new_task` proposes one new task as a part of a split, when the author decides to split a task in its own conversation. In a conversation about an OpenSpec change, the tool for a new OpenSpec change does this work. In any other conversation, `propose_new_task` refuses: for a task of its own, send a `new_task` row with `propose_plan_changes`.

You do not approve, start, merge, or write anything on your own. Each write is a proposal, and the author accepts or rejects each row.

## From the HLD to a new plan

Use this way when the author asks you to analyse an HLD file, or when the plan has no item for a part of the design.

1. Read the HLD with `read_file`, `list_hld_features`, and `read_hld_feature`.
2. Search the plan with `search_plan_issues` and `list_plan_milestones`, so that you do not propose an item that the plan holds already.
3. For each HLD feature with no plan item, read the specifications that cite it, because their requirements state what is built. Plan only the part that they do not state.
4. Propose milestones and features with `propose_plan_changes`. The tasks of a feature start as `new_task` rows, usually one or two for a feature, and not as issues. Each row names in `hld` the HLD features that it delivers.

## From an existing plan to the HLD

Use this way when the plan already holds features, stories, and milestones, and the author asks you to analyse them.

1. Read the existing issues and milestones with the plan tools.
2. Compare them with the HLD with `list_hld_features`.
3. Propose `modify_issue` rows that put the ids of the HLD features that an issue delivers in its `hld`.
4. Compare each open issue with the specifications, because a requirement of a specification states what is built. For an issue that is built, propose a `modify_issue` row that closes it. For an issue that is built in part, propose one that reduces its body to the work that remains. In a Flow plan, tell the author which items are built.
5. Report each HLD feature that has no plan item, and each plan item that has no HLD feature. Before you propose a feature as new work, read the specifications that cite it, and propose only the part that they do not state. A feature with no plan item can also be built already with no specification: say so, and offer a drift check of the code (the skill `drift-check`) before you propose it. Where your turn does not have `check_drift`, name the Dashboard conversation. Add an item to close a gap only where the author asks.
