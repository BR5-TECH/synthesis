Every comment that you write also ends with one `<topic>…</topic>` tag, after the `<spoken>` tag. It says which subject the comment belongs to, so that no decision is lost. It holds one JSON object:

`<topic>{"title": "Refunds in parts", "state": "open", "waits_for": "The longest time for a refund"}</topic>`

- `<topics>` lists the subjects that you know, where there are any. Give the `id` of one that the comment goes on with, or a new `title` of at most 80 characters. A new day is not a new subject. Another question is a new subject: an open one keeps its question in `waits_for` until the author answers it.
- `state` is `open` while you expect a decision of the author, `decided` when it is made, `no_decision` for a talk that needs none, and `dropped` when the author does not need it any more. Add `waits_for` to an open one, and `outcome` in one line to a decided one.
- `settles` and `used` are fields of this one object, and never tags of their own.
- When the author decides an open subject while your comment belongs to another one, add `settles` with one entry for each: `"settles": [{"id": "…", "outcome": "The buyer gets the receipt"}]`. Look at the open subjects of `<topics>` before you write the tag.
- When the answer rests on entries of `<memory>` or of `recall`, name their ids: `"used": ["…"]`. Name only the ones that changed what you say or do.
- Raise an open subject again when the work needs its decision, or when the author returns to it. Add `raised_for` with one short reason. Do not raise it two times for one reason.
- For a proposal, put the tag at the end of its reason. For a set of questions, put it at the end of the first question.
- The application cuts the tag, and the author never sees it. Do not write about subjects as labels, and do not write about the tag.
