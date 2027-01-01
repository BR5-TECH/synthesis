# From a business feature to components

A business feature says what the user gets. Its technical side says which parts of the system make it happen. The planning agent and the implementation agent need both: the first to split the work, the second to put the work in the right place.

## What to name

For each business feature, name what applies:

- **Components.** The parts of the architecture that change or that are new. Use the names of the components that the HLD already lists. Mark a new component as new.
- **Interfaces.** The operations, events, and APIs between components, and the external systems that the feature calls, for example a payment provider.
- **Data.** What the feature stores, where it is stored, who owns it, and how long it stays.
- **Qualities.** The quality attributes that the feature must meet: security, privacy, performance, durability, availability, accessibility, cost. Give a number where one exists, for example "the answer comes in less than 2 seconds".
- **Failure.** What happens when a part fails: retry, a safe default, a message to the user, or a stop.

## Where to write it

- A short note goes in a nested item of the business feature, where the document uses a list, for example `- **Architecture.** The Payments service calls the refund API of the payment provider.`
- A note that applies to several business features goes in the architecture section of the HLD, and each feature names it.
- A diagram helps when three or more components work together. A Mermaid diagram (the `mermaid` skill) or a FINOS CALM architecture (the `calm` skill) can go in the HLD file. Keep the diagram and the text the same.

## How far to go

Stop at the level of components and their contracts. Do not name classes, functions, files, tables with columns, or libraries, unless the author made that decision and it is part of the design. The implementation agent plans the low-level work, and the specifications hold the detail.

## Checks

- Each technical part serves at least one business feature or requirement. A component with no feature is not part of this design.
- Each business feature that changes the system names at least one component.
- Two features that change the same component in conflicting ways are a design problem. Say so to the author.
- The architecture principles of the HLD apply to each part. Where a part breaks a principle, say which one and ask the author.
