# Classifying a feature

## The statuses

Give each HLD feature of the scope one status:

- **covered.** Specifications state each part of the feature: each behavior, limit, and quality of its text. Name the specs and the requirement IDs.
- **partial.** Specifications state some parts and not others. Name the parts that are there, with their IDs, and the parts that are missing.
- **missing.** No specification states the feature. Name the searches that found nothing: the ID and the words.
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
- The plan state is evidence of the plan, not of the implementation. A merged task with a proof of delivery is the best evidence that the work is built.
- The words of the HLD and of a specification can differ. Compare the behavior, not the words.

## Partial or covered

A feature is `covered` only when each part of its text has a requirement. Read each nested item of the feature: a limit, an audit rule, or a quality in a nested item is a part. One missing part makes the feature `partial`.
