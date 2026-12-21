## Intent

Four improvements to the Factory: a resizable HLD outline, a work queue that holds only open work, a direct route from a Dashboard milestone card to the delivery map, and one equal tool set for every conversation agent. Users: authors and architects who plan and run delivery from the HLD and a GitHub Project.

### Issue 1

The author can change the width of the HLD outline pane (HLD editor) by dragging the boundary between the pane and the editing surface.

### Issue 2

A GitHub feature that is done must not be in the work queue as work. A feature is done when its Project Status is Done or its issue is closed. The queue shows such features as work delivered outside the Factory, not as queue items.

### Issue 3

Each milestone card of the Dashboard Delivery widget gets a small floating control that opens the delivery map. The click on the card itself keeps its present meaning: it selects the milestone and sets the scope of the work queue and the spend line.

### Issue 4

Every conversation agent (Factory Floor and the other Factory surfaces, Map, change, artifact, and the rest) has the same tools to analyse the HLD against the plan, in a new (greenfield) project and in a project that already has GitHub features and stories (brownfield).

## User journey

- The author opens the HLD editor and drags the boundary of the outline pane. The pane gets wider or narrower while the pointer moves. The width is the same at the next start.
- The author opens the Dashboard. The work queue lists only open features. Below the lanes a muted line says that N features were delivered outside the Factory. The author turns on a filter and sees those features, each marked as delivered outside the Factory, with no start, approve, or move action.
- The author points at a milestone card of the Delivery widget and presses the small floating control. The Map tab opens on the Delivery lens with that milestone selected.
- Greenfield: the author asks any discussion agent to analyse an HLD file. The agent proposes milestones and features that cite the HLD features. Brownfield: the author asks the agent to analyse the existing GitHub features and stories. The agent proposes to link each one to the HLD features that it delivers, and names the HLD features that have no item and the items that have no HLD feature. The author accepts or rejects each row.

## Requirements

### Issue 1: HLD outline width

- The boundary is a vertical splitter with a resize cursor on hover, and it moves live during the drag.
- The pane width has a minimum and a maximum, so neither the outline nor the editing surface can become unusable. The width is re-clamped when the window changes size.
- The width is saved when the drag ends and restored at the next start.
- The splitter works with the keyboard (arrow keys when focused) and has an accessible name and a separator role.
- The outline keeps its own scroll.

### Issue 2: Done features in the work queue

- A feature is done when its Project Status is Done or its issue is closed. This applies to a GitHub plan.
- A done feature has no lane, no chip, no approval, and no start action in the queue. It does not count in `to approve`, and it is not a candidate for a batch start.
- Under the lanes, a muted line shows `N delivered outside the Factory`. It shows only where N is more than zero.
- A filter control, like the status filter of the delivery map, shows or hides these features. They are hidden at first. The choice is restored per project.
- A shown done feature is clearly marked as delivered outside the Factory (a word, not only a colour), and it cannot be moved, started, or approved.
- The queue changes at once when the Status or the issue state changes on GitHub, on the terms of the existing refresh of the queue.

### Issue 3: Map control on the milestone card

- Each milestone card shows a small control that floats over the card. It shows on hover and on keyboard focus of the card, and a touch or keyboard user can always reach it.
- The control has an accessible name and a tooltip, for example `Open in delivery map`.
- Activation opens the Map tab on its Delivery lens with that milestone selected, on the terms of the existing request to show a delivery item. It opens no issue view.
- Activation does not trigger the card's own select action and does not change the scope of the work queue or the spend line.
- The control is not in the way of the card's content or the timeline axis, and it works when the axis scrolls.

### Issue 4: Equal tools for every conversation agent

- Every discussion agent, on every surface and target, has the same set of tools for plan work: the plan read tools, the milestone tools, the plan proposal tool, the HLD read tools, the tool to read a file, and the tool to propose a new change (decomposition of a change). Where a surface now has fewer tools, it gets the full set. Where the delivery source does not allow a tool, the agent says so, as today.
- Tools that act on the Factory state only (for example the pause of new runs and the queue change) stay on the Factory surfaces, because they need the Factory context. No agent gets a tool that approves, starts, merges, or writes without the author's decision. Every write stays a proposal that the author accepts per row.
- Greenfield: the agent reads the HLD and proposes milestones, features, and tasks, each citing the HLD features that it delivers.
- Brownfield: the agent reads the existing GitHub features, stories, and milestones, and proposes to link them to HLD features after the fact. It reports HLD features with no plan item and plan items with no HLD feature. It searches the plan first, so it does not propose an item that already exists.
- The prompt of each surface describes the same tools and these two ways of working, so the agent uses them without being told.

## Expected deliverables

- The HLD outline pane resizes by drag and keyboard, with a saved width.
- The work queue hides done GitHub features, shows the muted `delivered outside the Factory` line and its filter, and marks shown done features.
- The Dashboard milestone card has the floating map control.
- Every conversation agent has the tool set of Issue 4, and its prompt describes it.
- Definition of done: each user journey step above works as written. In a project with a done feature and an open feature, the queue shows only the open one until the filter is on. An agent on a non-Factory surface can propose milestones and features from an HLD file, and can propose HLD links for existing GitHub issues. The specifications that these behaviours change (HLD editor, work queue, Dashboard, conversation tools) are updated to match.