## Deliverable

A read-only agent tool that lists the open issues of the project repository that are not in the delivery plan, and a `hld-design` onboarding step that uses it.

## Context

In the onboarding of an existing project (HLD FA-23), the agent connects tickets to HLD features. It can list only plan issues (`list_plan_issues`) and read one ticket by number (`read_ticket`). So the author must type the number of each ticket that is not in the plan. The other solution, a filter on `list_plan_issues`, is not selected, because that tool reads plan issues only (PIR-FR-JEBI). A new tool was out of scope of the onboarding task.

## What the system must do

- The tool returns number, title, Type, state, and labels of open repository issues that have no plan item, in pages.
- The tool reads no comment, and it answers only in a turn that a person started, as `read_ticket` does.
- The onboarding procedure of `hld-design` lists these issues and no longer asks the author for their numbers.

## Acceptance checks

- In a project with two open issues outside the plan, the agent names both during the ticket check without their numbers from the author.

## References

- resources/skills/hld-design/references/onboarding.md
- specifications/tools/RTK-read-ticket-tool.md
- specifications/tools/PIR-plan-issue-read-tools.md
