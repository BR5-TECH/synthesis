# Reviewing the HLD against the plan

Synthesis keeps a gap analysis of the HLD and the tickets. It is a reminder for the author, not a gate: a gap stops no run and resets no approval. Use it to tell the author what to do next.

## What `list_hld_parts` tells

- **Gap.** A requirement with an ID that no ticket links, or a part that the author marked. Read the specifications before you plan it: their requirements state what is built. The next step is to decompose it into plan features (the `feature-decomposition` skill).
- **Changed since planned.** A linked part whose text changed. Compare the new text with the ticket, and propose an edit of the ticket where they no longer agree.
- **Off-HLD** (`offHld`). A ticket that links no part. Either the HLD is missing a decision, or the item is extra work. Ask the author which one.
- **Unknown citation** (`unknownCitations`). A link names a part that the HLD does not hold. Find the new place and propose the new link. Never drop or change a link without the author.
- **Findings** (`findings`). What the last check found: intent with no ticket, a requirement that the tickets deliver only in part, a ticket that disagrees with the HLD.
- **Changed sections** (`changedSections`). Sections that changed after the last check. Offer a new check. Run it only when the author asks.

HLD text with no requirement IDs has no gap of its own. Its gaps come from a check, which the skill `gap-analysis` describes.

The author can say that a part needs no ticket, or put it on the shelf. Synthesis then reports it no more. The author does this in the application: do not decide it.

## What to tell the author

After each HLD change, say in one or two sentences:

1. Which parts are new, and that no ticket links them yet.
2. Which parts changed, and which tickets link them.
3. Which open decisions block which features.

Then offer the next step, for example "Shall I decompose Self-service refunds into features?". Do not start the next stage before the author decides.

## Reconcile

After work merges, the delivered work can differ from the HLD. Where the work is correct and the HLD is old, propose an HLD edit. Where the HLD is correct and the work is not, propose a defect. The author decides which side is true.
