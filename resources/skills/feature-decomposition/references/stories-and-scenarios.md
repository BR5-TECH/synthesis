# Stories, scenarios, and acceptance criteria

The stories say why the feature exists for each user. The scenarios say how anybody can check that it works. The change requests of the next stage trace back to the scenarios, and the review of each run checks against them. Thus a scenario is a promise that a test or a person can verify.

## A user story

Write each story as one sentence:

> As a `<role>`, I want `<goal>`, so that `<benefit>`.

Check each story against these points:

- **Independent.** It can be delivered without another story of a later feature.
- **Valuable.** Its benefit is something the role cares about, not a technical step.
- **Small.** It fits in one to three change requests.
- **Testable.** It has at least one scenario.

A feature usually has one to five stories. More than five stories is a sign that the feature is two features.

## A Gherkin scenario

- **One behavior in each scenario.** One `When`, and the `Then` lines that follow from it. Two `When` lines are two scenarios.
- **Given** sets the state before the action. Use concrete values: "a paid order of 40 EUR", not "an order".
- **When** is the one action of a user or a system.
- **Then** is an observable result: what the user sees, what the system stores, what another system receives. A `Then` line that nobody can observe is not a check.
- **Behavior, not the interface.** Write "the customer asks for a refund", not "the customer clicks the red button in the top bar". The UI can change and the scenario stays true.
- **The domain words.** Use the words of the HLD and of the project, one word for one thing.
- **The error paths.** Each story has at least one scenario for a failure or a limit: a refusal, an empty case, a value above a limit.

## Acceptance criteria

The scenarios are the acceptance criteria of a feature. Add a criterion outside the scenarios only for a quality that no scenario shows, and put it in the Qualities section with a number where one exists, for example "less than 2 seconds" or "no data leaves the device".

Keep the criteria at a high level. The detailed rules, the edge cases of each field, and the messages of the UI belong to the specifications and to the change requests. A feature is approved on what it promises, not on its implementation.

## Common mistakes

- A story whose role is "the system" or "the developer". Find the real user.
- A scenario that tests two things, so that a failure does not say which one broke.
- A `Then` line such as "it works" or "the data is correct".
- A scenario per field of a form. Group the fields in one scenario, and leave the detail to the specifications.
