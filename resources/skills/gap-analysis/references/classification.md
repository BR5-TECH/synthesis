# Classifying a feature

## The statuses

Give each HLD feature of the scope one status:

- **covered.** Specifications state each part of the feature: each behavior, limit, and quality of its text. The feature is built. Name the specs and the requirement IDs.
- **partial.** Specifications state some parts and not others. A part that a requirement calls a stub or a demo is a missing part. Name the parts that are there, with their IDs, and the parts that are missing.
- **missing.** No specification states the feature, so it is not built. Name the searches that found nothing: the ID and the words.
- **conflict.** A specification states something that cannot be true together with the HLD feature. Quote both sides in a few words, with the spec path and the requirement ID.
- **unknown.** You cannot decide from what you can read. Say what is not clear, and what would decide it.

Add the plan state of the feature: **unplanned** (no plan item and no specification cites it), **specified** (a specification cites it and no plan item does: read the specification to find what is built), **planned** (a plan item cites it and no run merged), **in progress** (a run of a citing item is active), or **merged** (each citing task is merged). Add **changed since planned** where the gap analysis of the Factory reports it.

## Off-HLD findings

A specification area with no HLD feature is **off-HLD**. It is one of these:

- A decision that the HLD is missing. The HLD needs a feature for it.
- Detail of an HLD feature that the HLD states at a higher level. This is not a gap: name the feature that it belongs to.
- Work that the design no longer wants. The author decides to remove it.

Do not decide which one alone. Name the area and ask.

## Evidence

- A requirement ID and the spec path are evidence. A spec title alone is weak evidence: read the requirements.
- A spec that cites the HLD feature ID is strong evidence of the link, but read the requirements to check that they state the whole feature.
- A requirement is evidence that the behavior is built, unless its own text says that it is a stub or a demo.
- The plan state is evidence of the plan alone. An open plan item does not say that its work is not built: the author can have built it outside the plan. Where a requirement and the plan state do not agree, the requirement is right.
- The words of the HLD and of a specification can differ. Compare the behavior, not the words.

## Partial or covered

A feature is `covered` only when each part of its text has a requirement. Read each nested item of the feature: a limit, an audit rule, or a quality in a nested item is a part. One missing part makes the feature `partial`.

## Open plan items

Compare each open plan item of the scope with the specifications:

- **built.** Requirements state each part of its scope and each of its acceptance criteria. The item must be closed.
- **built in part.** Requirements state some parts. Name the parts that remain: they are the new body of the item.
- **not built.** No requirement states its scope. The item is correct as it is.
