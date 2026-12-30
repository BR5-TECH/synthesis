# The format of an HLD feature

The application reads the HLD files with an index. The index finds the capabilities and the features by their form alone, and it ignores everything else. A feature that the index does not find has no trace, no gap mark, and no plan item can cite it. Thus follow this form exactly.

## A feature

A feature starts in one of two ways:

- A list item that starts with bold text: `**<ID> <title>.**`, then the text of the feature.
- A heading of level 3 to 6 that starts with `<ID> `, then the title.

The `<ID>` is one token with no space. It holds a `-` and a digit, for example `PAY-3`, `FA-12`, or `AUTH-7`. The title is the rest of the bold text or the heading, with no final `.`. The ID can be visible, as here, or hidden in an ID marker.

```markdown
### Payments

**Value:** a customer gets their money back without a call to support, and support spends its time on hard cases.

- **PAY-3 Self-service refunds.** A customer asks for a refund of a card payment from the order page. The system refunds a payment of less than the refund limit at once, and sends a larger one to a support agent for a decision.
  - **Limit.** The refund limit is a setting of the shop. Its default is 100 EUR.
  - **Audit.** Each refund records who asked, who decided, and when.
- **PAY-4 Refund status.** The customer sees the state of each refund on the order page.
```

## The ID marker

The **ID marker** is an HTML comment that holds the ID. A reader of the rendered document does not see it, so the text reads as plain prose. It stands on the first line of the feature:

- after the bold text of a list item;
- in a heading of level 3 to 6, at its end.

```markdown
### Payments

- **Self-service refunds.** <!-- id: PAY-3 --> A customer asks for a refund from the order page.

#### Refund status <!-- id: PAY-4 -->

The customer sees the state of each refund on the order page.
```

- The marker is not part of the title or of the text of the feature. A marker that you add to a feature changes no hash.
- Spaces inside the comment are free: `<!--id:PAY-3-->` is the same marker.
- A feature has one ID. Where it has a visible ID, that one counts, and the marker is an ordinary comment. Of two markers on one line, the first one counts.
- Follow the form that the file uses. In a file with no ID, use the marker.
- Never turn a visible ID into a marker, or a marker into a visible ID, unless the author asks. The ID itself never changes.

## The text of a feature

- For a list item, the text is the item and each nested item under it.
- For a heading, the text is the heading and the content under it, up to the next heading of the same level or a higher level.
- Text in a fenced code block is never a feature.

The index keeps a hash of the text of each feature. When the text changes after a plan item was approved, the gap analysis shows the feature as **changed since planned**. Thus a change of one word in a feature is a change of the design. Do not reword a feature only for style.

## A capability

The capability of a feature is the nearest level 3 heading above it that is not itself a feature. Start each capability with a `**Value:**` paragraph that says who gets which outcome. Put the features of the capability under it as a list or as level 4 headings.

## IDs

- An ID is unique in all the HLD files of the project. When an ID occurs twice, the index keeps the first one and reports the second as a duplicate.
- Choose the prefix of the capability that the project already uses, and the next free number. Search the HLD files for the ID before you use it, also in the ID markers.
- Never renumber and never reuse an ID. When a feature is no longer part of the design, remove it. Its ID stays retired.
- The ID is the choice of the author. Where the project has no prefix for a new capability, propose one and say so.

## Nested items

Use nested items for the parts of one decision: a limit, a rule, a quality, a note on the architecture. A nested item is part of the text of the feature, so its change is a change of the feature. Do not use a nested item for a second decision: write a second feature.
