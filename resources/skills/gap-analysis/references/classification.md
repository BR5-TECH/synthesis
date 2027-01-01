# Classifying a part

## The statuses

Give each business feature and requirement of the scope one status:

- **covered.** Specifications state each thing that the part says: each behavior, limit, and quality of its text. The part is built. Name the specs and the requirement IDs.
- **partial.** Specifications state some parts and not others. A part that a requirement calls a stub or a demo is a missing part. Name the parts that are there, with their IDs, and the parts that are missing.
- **missing.** No specification states the part, so it is not built. Name the searches that found nothing: the ID and the words.
- **conflict.** A specification states something that cannot be true together with the HLD part. Quote both sides in a few words, with the spec path and the requirement ID.
- **unknown.** You cannot decide from what you can read. Say what is not clear, and what would decide it.

Add the plan state of the part: **unplanned** (no ticket links it), **planned** (a ticket links it and no run merged), **in progress** (a run of a linking item is active), or **merged** (each linking task is merged). Add **changed since planned** where `list_hld_parts` reports it.

## Off-HLD findings

A specification area with no HLD part is **off-HLD**. It is one of these:

- A decision that the HLD is missing. The HLD needs a part for it.
- Detail of an HLD part that the HLD states at a higher level. This is not a gap: name the part that it belongs to.
- Work that the design no longer wants. The author decides to remove it.

Do not decide which one alone. Name the area and ask.

## Evidence

- A requirement ID and the spec path are evidence. A spec title alone is weak evidence: read the requirements.
- A spec that references the requirement ID is strong evidence of the link, but read the requirements to check that they state the whole requirement.
- A requirement is evidence that the behavior is built, unless its own text says that it is a stub or a demo.
- The plan state is evidence of the plan alone. An open plan item does not say that its work is not built: the author can have built it outside the plan. Where a requirement and the plan state do not agree, the requirement is right.
- The words of the HLD and of a specification can differ. Compare the behavior, not the words.

## Partial or covered

A part is `covered` only when each statement of its text has a requirement of a specification. Read each nested item: a limit, an audit rule, or a quality in a nested item counts. One missing statement makes the part `partial`.

## Open plan items

Compare each open plan item of the scope with the specifications:

- **built.** Requirements state each part of its scope and each of its acceptance criteria. The item must be closed.
- **built in part.** Requirements state some parts. Name the parts that remain: they are the new body of the item.
- **not built.** No requirement states its scope. The item is correct as it is.
