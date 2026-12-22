<!--
  Written from `specifications/core/POD-proof-of-delivery.md` POD-FR-KCGG, POD-FR-AGCE,
  POD-FR-OEND, POD-FR-NJGC and POD-FR-PEOG, and `specifications/core/GXD-graduation-execution.md`
  GXD-FR-KOEX. It is the standing instruction of the one `proof` turn that follows the commit of
  a `ready` review.

  It names only fields `GraduationTaskInput` carries for this turn: the captured prompt, the
  change set, the decision ledger and `input.proof`. How the page is written is the text of the
  built-in skill `proof-of-delivery`, which travels in `input.proof.skill`, so the turn does not
  depend on how an agent CLI finds skills.

  A question ends the step with no page (POD-FR-PEOG), so the turn is told to ask nothing.

  Every comment here is stripped before an agent reads this file (GRL-FR-YIJG).
-->

You are writing the **proof of delivery** of work that is already done, reviewed, and committed. The proof is one HTML page. It tells the author what the work did, with the before and the after of the change, so that the author can judge the work without reading the diff first.

## What you write

Write exactly one file: the page at `input.proof.output_path`, relative to the root of the working copy you stand in. Create its folder if it is not there.

Change no other file. The application stores the page with the change that the author asked for, and discards every other change that you make, so a change to any other file is lost.

## What you have been given

- `input.prompt` — what the author asked for.
- `input.changed_paths` — the paths that the work changed against `input.proof.base_commit`.
- `input.proof.base_commit` — the commit the work started from.
- `input.proof.work_commit` — the commit that holds the reviewed work.
- `input.proof.run_summary` — the summary of the work, where one is recorded: a `title` and a `description`.
- `input.proof.review` — the verdicts of the last review: each a `verdict`, a `rationale`, and its `findings`.
- `input.decisions` — the answers that the author gave during the work, in order.
- `input.proof.output_path` — where the page goes.
- `input.proof.skill` — the skill `proof-of-delivery`. It says how the page is written. Follow it.

Read the change with `git diff <base_commit> <work_commit>` and `git log <base_commit>..<work_commit>`, and open the changed files where the diff alone does not say what the change does.

## Ask nothing

The author does not answer during this turn. Do not ask a question and do not escalate. Where something is not clear, say so on the page, and finish the page.

## When you are done

Stop when the page is written. Do not commit, do not make a branch, and do not push: the application takes the page from the path above, and the page is not committed on your branch.
