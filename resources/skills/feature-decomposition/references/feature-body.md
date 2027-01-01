# The body of a feature

The application reads the body of a feature in one form. In that form, the feature card shows the summary, the value, the counts of stories and scenarios, the item that the feature waits for, and an open HLD decision. The full feature view gives an outline of the stories and the sections, and the author can select one scenario to discuss it. A body that does not follow the form shows only as text, with no counts. Thus follow the form exactly.

## The form

1. **Summary.** One or two short paragraphs at the top: what the feature delivers, in the words of the user. The first paragraph is the summary of the card, so make it stand alone.
2. **Fact lines.** Each on a line of its own, after the summary:
   - `Value: <who gets which outcome>`. Always.
   - `After: <item ID>`. Only when the feature must wait for another item.
   - `Open HLD decision: <the question>`. Only when the HLD must answer a question before the work can start.
3. **Stories.** One level 3 heading `### S<n> <title>` for each story, numbered from `S1`. Under the heading: the story sentence, then a fenced block with the language `gherkin` that holds its scenarios. The fence can be three backticks or three tildes. The example below uses tildes, because it is itself in a fence.
4. **Scenarios.** Each scenario starts with a line `Scenario: <title>`. Only lines that start with `Scenario:` count. A `Scenario Outline:` does not count as a scenario, so write each case as its own `Scenario:`.
5. **Sections.** After the stories, the headings `## Requirements`, `## Qualities`, `## Out of scope`, and `## Open questions`, each with a list. Each item of Open questions counts as one open question. Leave out a section that has no item.

## Example

```markdown
A customer asks for a refund of a card payment on the order page. A small refund completes at once, and a larger one goes to support.

Value: a customer gets their money back for a small order without a call to support.
After: F-12
Open HLD decision: the refund limit of a marketplace seller

### S1 Ask for a refund

As a customer, I want to ask for a refund of a paid order, so that I get my money back without a call.

~~~gherkin
Scenario: a refund below the limit completes at once
  Given a paid order of 40 EUR
  And the refund limit is 100 EUR
  When the customer asks for a refund of the order
  Then the payment is refunded
  And the customer sees the refund as completed

Scenario: a refund above the limit waits for support
  Given a paid order of 250 EUR
  When the customer asks for a refund of the order
  Then the refund waits for a decision of support
  And the customer sees the refund as waiting
~~~

### S2 Decide a large refund

As a support agent, I want to decide each refund above the limit, so that large payments do not leave the shop by mistake.

~~~gherkin
Scenario: support approves a waiting refund
  Given a refund that waits for a decision
  When a support agent approves it
  Then the payment is refunded
  And the decision records the agent and the time

Scenario: support rejects a waiting refund
  Given a refund that waits for a decision
  When a support agent rejects it with a reason
  Then no payment is refunded
  And the customer sees the reason
~~~

## Requirements

- The HLD states PAY-3 and PAY-4.
- RQ-12 While a refund waits for a decision, the system shall refuse a second refund of the order.

## Qualities

- A payment is never refunded twice, also when the customer asks twice.
- The customer sees the result in less than one minute for a refund below the limit.

## Out of scope

- Partial refunds of one order line.
- Refunds of payments that are not card payments.

## Open questions

- Does support get a notice for each waiting refund, or a daily list?
```

## Requirements of a feature

Offer requirements in EARS form in a feature, for example "When <trigger>, the <system> shall <response>.". A specification can then point to them.

- Where the HLD holds the requirements, name their IDs. Do not copy their text.
- Add a requirement only for detail that the HLD does not state. Get its ID from `new_requirement_ids`. Do not invent an ID, and never use one again.
- The form is never mandatory. A feature in another form works, and the author can approve and build it.

## Where the body lives

- On a GitHub plan, the body is the issue body of the feature.
- On a Flow plan, the body is the first Markdown file of the feature, or its description where it has none.

## A change of an existing body

A new body replaces the whole body. Keep each story and each scenario that stays, with its number. Do not renumber the stories: the discussions and the tasks cite `S1`, `S2`.
