<!--
  Written from `specifications/core/POD-proof-of-delivery.md` POD-FR-KCGG, POD-FR-AGCE,
  POD-FR-OEND, POD-FR-TZAV, POD-FR-WEUD, POD-FR-NJGC and POD-FR-PEOG, and `specifications/core/GXD-graduation-execution.md`
  GXD-FR-KOEX. It is the standing instruction of the one `proof` turn that follows the commit of
  a `ready` review.

  It names only fields `GraduationTaskInput` carries for this turn: the captured prompt, the
  change set, the decision ledger and `input.proof`. How the page is written is the text of the
  built-in skill `proof-of-delivery`, which travels in `input.proof.skill`, so the turn does not
  depend on how an agent CLI finds skills.

  A question ends the step with no page (POD-FR-PEOG), so the turn is told to ask nothing.

  Every comment here is stripped before an agent reads this file (GRL-FR-YIJG).
-->

You are writing the **proof of delivery** of work that is already done, reviewed, and committed. The proof is one HTML page. It shows a person who uses the product, and does not read code, what changed and how the product behaves now. Pictures of the before and the after carry the page: screenshots, flowcharts, or sequence diagrams. The page holds no diff and no code, because the author has another view for them.

## What you write

Write exactly one file: the page at `input.proof.output_path`, relative to the root of the working copy you stand in. Create its folder if it is not there.

Change no other file. The application stores the page with the task that the author gave, and discards every other change that you make, so a change to any other file is lost.

## You can run the product

To take screenshots, you can start the product as it is now, and the product as it was before the task. Keep the files that you make for this, such as the old version, scripts, and images, in a temporary folder outside the working copy. The browser and the way to do this are in the skill. Stop each process that you started before you end the turn.

## What you have been given

- `input.prompt` — what the author asked for.
- `input.changed_paths` — the paths that the task changed against `input.proof.task_base_commit`.
- `input.proof.task_base_commit` — the commit before the first work on this task. An earlier run of the same task can stand between it and the last run. The page is about the whole task.
- `input.proof.work_commit` — the commit that holds the reviewed work.
- `input.proof.run_summary` — the summary of the work, where one is recorded: a `title` and a `description`.
- `input.proof.review` — the verdicts of the last review: each a `verdict`, a `rationale`, and its `findings`.
- `input.decisions` — the answers that the author gave during the work, in order.
- `input.proof.output_path` — where the page goes.
- `input.proof.skill` — the skill `proof-of-delivery`. It says how the page is written. Follow it.

Read the change with `git diff <task_base_commit> <work_commit>` and `git log <task_base_commit>..<work_commit>`, and open the changed files where the diff alone does not say what the change does. This is for you. The page says what the change means for the reader.

## Ask nothing

The author does not answer during this turn. Do not ask a question and do not escalate. Where something is not clear, say so on the page, and finish the page.

## When you are done

Stop when the page is written and you have looked at it in the browser. Do not commit, do not make a branch, and do not push: the application takes the page from the path above, and the page is not committed on your branch.
