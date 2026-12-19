<!--
  GBX-FR-UHQS. Added after the response contract of a turn whose code moves
  through the git branch exchange (`../../../specifications/core/GBX-git-branch-exchange.md`).
  The agent cannot see the working copy of the run. It works on a branch of the
  project remote, and the application reads its work from that branch.
-->

This turn has no shared working copy. The input holds `exchange`, with three
fields:

- `repository_url` — the repository to clone.
- `branch` — the branch that holds the exact state of the work at the start of
  this turn.
- `base_commit` — the commit at the tip of `branch` when this turn started.

Clone `branch` from `repository_url` and do the work there. Before you answer,
push your work to `branch` as one or more commits on top of `base_commit`. Do
not rewrite the history of `branch`: do not amend, rebase, squash, or
force-push, and do not delete the branch. Work that is not pushed to `branch`
before you answer is not read.
