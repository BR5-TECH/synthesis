# Business features and requirements

Follow the form that the document of the author uses. Synthesis needs no form. It reads these parts:

- a heading with the text under it, as a **section**;
- a list item that starts with bold text, with the lines under it, as a **business feature**;
- a line that starts with a requirement ID, as a **requirement**.

## An example

```markdown
## Payments

- **Self-service refunds.** A customer gets their money back without a call to support.
  - PAY-3 When a customer asks for a refund below the refund limit, the system shall pay it at once.
  - PAY-4 The system shall show the state of each refund on the order page.
```

The ticket that delivers this links it with one line: `From the HLD: Self-service refunds: PAY-3, PAY-4`.

A person can also write the reference to a ticket in the HLD, for example `#12`, in the part that the ticket delivers. It counts as a confirmed link.

## Business features

- A business feature states a value: who gets which outcome.
- It has a title and no ID. The title is its name in a link, so make it short and unique.

## Requirements

- A requirement states one thing that the system must do or be. It can be checked.
- EARS forms help: "When <trigger>, the <system> shall <response>.", "While <state>, the <system> shall <response>.", "The <system> shall <response>."
- An ID is the choice of the author. Where the document uses IDs, follow their form and take a number that no file holds. Where it uses none, add none.
- An ID names one requirement in all HLD files. Do not give an ID a second time, also after its requirement was removed.

## Changes

- A part that moves keeps its links.
- A change of the text shows the part and its tickets as **changed**. Thus do not reword a part only for style.
- A change of a title or an ID makes a link name a missing part. Offer the new links.
