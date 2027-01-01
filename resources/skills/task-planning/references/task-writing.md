# Writing the text of a task

## The name

Name the result in a few words, starting with a verb: `Refund a card payment below the limit`. Do not put the feature ID, the Type, or a number in the name. The name becomes the title of the plan item.

## The prompt

Write the prompt in Markdown, with these parts in this order:

1. **Deliverable.** One or two sentences: the one result that exists when the task is done. Name the thing that changes in the words of the author, for example "An updated Dockerfile of the Claude Code image" or "The order page shows the state of a refund". Give one result, and no choice between two.
2. **Context.** Two or three sentences: the feature, the user, and why this task exists. Name the feature, the HLD parts, and the story, for example `Feature F-14, HLD "Self-service refunds" PAY-3, story S1`.
3. **What the system must do.** A list of behaviors, each one a sentence that is true when the work is done. Use the domain words of the HLD and the specifications.
4. **Qualities.** The quality attributes that apply: security, privacy, performance, durability, accessibility, logging. Give a number where one exists.
5. **Acceptance checks.** The Gherkin scenarios of the feature that this task delivers, copied in full in a fenced block with the language `gherkin`. The fence can be three backticks or three tildes, as in the example below. Where the ticket has another form, state its checks in the form that is clear, for example a list, and do not ask the author for scenarios. Add a scenario only for a case that the feature does not show and that this task must handle, and say that it is new.
6. **Out of scope.** What this task does not do, and which task does it, where one exists.
7. **References.** The specifications, the HLD sections, and the documents that the run must respect, by their path or their requirement ID.

## Example

```markdown
## Deliverable

A refund of a card payment below the refund limit, which a customer starts on the order page.

## Context

Feature F-14 (HLD "Self-service refunds", story S1) lets a customer ask for a refund of a card payment. This task delivers the refund of a payment below the refund limit. A later task sends a refund above the limit to support.

## What the system must do

- A customer can ask for a refund of a paid card order from the order page.
- A refund of an amount below the refund limit of the shop completes at once.
- The order page shows the state of the refund.
- A second request for the same order does not refund the payment again.

## Qualities

- A payment is never refunded twice, also when two requests arrive at the same time.
- The customer sees the result in less than one minute.
- Each refund is logged with the order and the result, and with no card data.

## Acceptance checks

~~~gherkin
Scenario: a refund below the limit completes at once
  Given a paid order of 40 EUR
  And the refund limit is 100 EUR
  When the customer asks for a refund of the order
  Then the payment is refunded
  And the customer sees the refund as completed

Scenario: a second request does not refund again (new)
  Given a refunded order
  When the customer asks for a refund of the order
  Then no payment is refunded
  And the customer sees that the order is already refunded
~~~

## Out of scope

- A refund above the limit (task "Send a large refund to support").
- Partial refunds.

## References

- docs/HLD.md, Self-service refunds (PAY-3)
```

## Checks before you propose

- The first sentence tells the author what the task delivers. An author who reads nothing else knows what changes.
- A coding agent that reads only this text and the project can do the task, and a reviewer can judge it.
- Each behavior can be checked, and each acceptance check is an observable result.
- The text names no file, function, or class that you did not read in a specification. You have no access to the source code, so a name that you guess can be wrong.
- The text holds no instruction for the run that is not about the task, for example a tool to use or a branch to push.
