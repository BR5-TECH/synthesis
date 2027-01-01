/**
 * PGV-page-view.md: a document of several pages with each kind of block that
 * the page view breaks or moves.
 */
const SENTENCES = [
  "The delivery service reads each order one time and writes the result to the store.",
  "It tells the caller when the work is complete, and it keeps the order until then.",
  "A courier sees only the orders of one area, with the address and the time window.",
  "When an address is not complete, the service asks the customer and stops the clock.",
  "Each change of an order goes to the audit log with the name of the person who made it.",
  "The store answers in less than one second, also when one of its three nodes is down.",
  "A late order shows at the top of the list, so the team can call the customer in time.",
];
const SENTENCE = SENTENCES[0];
const paragraph = (n: number, count: number) =>
  Array.from({ length: count }, (_, i) => SENTENCES[(n + i) % SENTENCES.length]).join(" ");

export const PAGES_ID = "specifications/ui/DLV-delivery-guide.md";

export const MD_BODY_PAGES = `# Delivery guide

${paragraph(1, 4)}

## Scope

${paragraph(2, 5)}

- First item: ${SENTENCE}
- Second item with **bold text**, *emphasis*, \`inline code\`, and a [link](https://example.com).
  - Nested item: ${SENTENCE}
- Last item: ${SENTENCE} ${SENTENCE} ${SENTENCE} ${SENTENCE} ${SENTENCE}

### Numbers

1. Prepare the release.
2. ${SENTENCE} ${SENTENCE}
3. Publish it.

> ${paragraph(3, 8)}

## Code

\`\`\`ts
${Array.from({ length: 46 }, (_, i) => `const value${i + 1} = compute(${i + 1}, "line ${i + 1}");`).join("\n")}
\`\`\`

${paragraph(4, 9)}

## Table

| Step | Owner | Result |
| --- | --- | --- |
${Array.from({ length: 34 }, (_, i) => `| Step ${i + 1} | Team ${(i % 4) + 1} | ${i % 5 === 0 ? SENTENCE : "Done"} |`).join("\n")}

---

## Diagram

\`\`\`mermaid
flowchart TD
  A[Receive] --> B{Valid?}
  B -- yes --> C[Store]
  B -- no --> D[Reject]
  C --> E[Report]
\`\`\`

${paragraph(5, 6)}

<!-- %%% -->

<!-- center -->
### A centred heading

${paragraph(6, 3)}

<!-- % -->
## A new page

- [x] Done
- [ ] Open: ${SENTENCE} ${SENTENCE}

${paragraph(7, 12)}
`;
