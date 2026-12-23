# How many change requests a feature needs

## Start with one

One change request that delivers the whole feature is the first choice. A coding agent can do a large piece of work in one run, with its own plan, and each split costs the author one more text to read, one more run, one more review, and one more merge.

- Most features need **one or two** change requests.
- Some large features need **three**.
- When you see the need for more than three, the feature is too large. Say so, and propose to slice the feature again (the `feature-decomposition` skill). Do not write a long list of small change requests.

Do not make a change request for each story, for each scenario, or for each layer. Do not make a change request for tests, for documents, or for clean-up: each change request does its own.

## When to split

Split only where one of these is true:

- **A part has value or risk of its own.** The author wants to merge it, use it, or check it before the rest exists.
- **One review cannot hold it.** The result is so large that a reviewer cannot judge it in one sitting.
- **Two parts are independent and large.** They change different areas, and two runs at the same time save real time.

When you are not sure, do not split. The author can ask for a split later, and that is easier than a merge.

## How to split

1. The first change request delivers the thinnest path from end to end, with the parts that the others need.
2. The next one adds the cases, the limits, the other roles, or a quality that needs its own work.
3. Each scenario of the feature is delivered by exactly one change request. A scenario is not split between two.
4. Each change request leaves the project in a working state, so that its branch can merge alone.

## Order and parallel work

- Give the order in `after` of the row: the `key` of another change row, the id of a change request that has no task yet, or a task of the plan. The order becomes a dependency edge when the author creates the tasks.
- Two change requests with no order can run in parallel. This is faster, but only when they change different areas. Where they probably change the same area, give them an order, or make them one change request.
- Do not add an order only to make the set look neat. Each edge makes the work slower.
- For tasks that exist already, propose the edge with `propose_queue_change`.

## Say why

In the rationale, give the number of change requests and the reason for it, in one sentence. For example: "One change request: the three stories use the same screen and the same data." Name each scenario that stays open, and why.
