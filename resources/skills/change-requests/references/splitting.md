# Splitting a feature into change requests

## The size of one change request

- It delivers one or more whole scenarios of the feature. A scenario is not split between two change requests.
- One run can do it: a reviewer can read its result in one sitting. As a guide, two to five scenarios, or one story.
- It leaves the project in a working state, so that its branch can merge alone.
- A feature has one to about eight change requests. A feature that needs more is too large: tell the author and propose to slice the feature again (the `feature-decomposition` skill).

## How to split

1. **Walk the stories in order.** The first change request delivers the thinnest path from end to end: the main scenario of the first story.
2. **Add the cases.** Later change requests add the limits, the errors, and the other roles.
3. **Add the qualities.** A quality that needs its own work, for example an audit trail, can be its own change request, where the feature allows the function to come first.
4. **Keep shared work in the first change request.** Where two scenarios need the same new part, the first change request that needs it builds it, and the next one waits for it.

## Order and parallel work

- A change request that needs the result of another one waits for it. After the tasks exist, propose a `blocks` edge with `propose_queue_change`.
- Two change requests with no edge can run in parallel, each on its own branch. This is faster, but only when they change different areas.
- Where two change requests probably change the same area, give them an order, or make them one change request. The overlap analysis of the Factory shows file conflicts of the tasks, and the author sees them before a batch start.
- Do not add an edge only to make an order look neat. Each edge makes the work slower.

## Coverage

At the end, each scenario of the feature is delivered by exactly one change request. Name in the rationale each scenario that stays open, and why.
