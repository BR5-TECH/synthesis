# Documents

A `Document` shows a report as a card in the conversation. The card has the title and the first lines. The author opens the whole text large, with its diagrams and a table of contents, and can save it as a file of the project or export it as PDF or DOCX. You do none of that: tell the author only what the report says.

## When to use it

- The author asks for a report, an analysis, a review, an overview, or a comparison in prose.
- Your result needs headings, or it is longer than about one screen.

Do not use it for a short answer, for a question, or for an edit of a file. When the author wants a file, create the document in the project.

## How to write it

1. Gather everything first. The panel ends your turn, so you cannot add to the report after it.
2. Load the `mermaid` or the `calm` skill before you write a diagram.
3. Use the `Document` as the only component, with the id `root`.
4. Give a `title` of a few words. The first heading of the text does not repeat it.
5. Start the text with the result: two to four sentences. Then give the sections with `##` headings.
6. Use a table for facts that the author compares, and a diagram where a structure is easier to see than to read.
7. Name each source by its path, for example `docs/HLD.md`. A link to a file starts at the root of the project: `[the design](/docs/HLD.md)`.
8. In `message`, give the main point in one to three sentences, with the `<spoken>` tag. Do not repeat the report.

## Rules

- The text is Markdown. HTML does not render. An image file of the project shows by its path from the project root, with no `/` at the start: `![Login screen](docs/img/login.png)`. The path in the document that you read starts at the folder of that document, so add the folder. An image that cannot show is refused, with its reason. Use only an image that a document of the project refers to. An image with a web address does not load.
- All documents of one panel together have at most 128 KiB of text.
- Each `mermaid` and `calm` fence must draw. A broken one is refused, with its number and the reason.
- A `Document` cannot stand in the content of a `Modal`.
- To change a report, show the whole new text in a new panel.

## Example

```json
{
  "components": [
    {
      "id": "root",
      "component": "Document",
      "title": "Order flow review",
      "source": "The order flow is sound. One step can lose an order: the queue has no copy on disk.\n\n## How an order moves\n\n```mermaid\nflowchart LR\n  shop[Web shop] --> api[Order API]\n  api --> queue[[Queue]]\n  queue --> worker[Worker]\n  worker --> db[(Orders)]\n```\n\n## Findings\n\n| Step | State | Reason |\n| --- | --- | --- |\n| Order API | Good | It checks each order (`specs/orders.md`). |\n| Queue | At risk | A restart loses each waiting order. |\n\n## What I recommend\n\nKeep the queue on disk. It is one setting, and it costs little."
    }
  ]
}
```
