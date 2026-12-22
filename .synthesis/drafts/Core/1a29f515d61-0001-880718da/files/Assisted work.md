## Intent

When user initiates a work via implementation run, and PR gets created - user needs to be sure PR will be merged. If it takes some fixes (i.e. something failed in CI/CD in the PR branch) or PR needs to be updated due to other changes being merged - there should be an agent watching the PR, and driving the process.

## User journey

- **Fix CI.** The author turns on assistance. They start an implementation run. The run creates a PR and goes to `Waiting`. A required check fails. The agent receives the failure details, fixes the code in the run's session, and the work is reviewed and pushed. The run goes back to `Waiting`. The checks pass. The author, or GitHub auto-merge, merges the PR. The run becomes `completed` and the stream is removed.
- **Base moved or conflict.** The target branch moves, or the PR gets a merge conflict. The agent updates the stream branch and resolves the conflict. The run goes back to `Waiting`.
- **Review feedback.** A reviewer requests changes. The agent reads the review comments, makes the changes, and the run goes back to `Waiting`.
- **Agent stops.** The attempt limit is spent, the same failure repeats, or the agent cannot continue. The run rests in `awaiting_author` with a stated reason. The author answers or continues it, and can grant more attempts.
- **Assistance off.** The run goes to `Waiting` and only shows the PR state. No agent runs. The author merges, or fixes the PR by hand.
- **Author takes over.** At any time, the author stops assistance for one run, or pushes to the stream branch by hand. The agent does not fight the author's work.

## Requirements

- Agent must be used only to drive the decisions. PR status must be checked deterministically by the IDE.
- Assistance must be an option in the `Implementation` tab in project settings.
- **Waiting status.** Every run that has an `open` pull request is `Waiting`, whether assistance is on or not. A run that ends with a push only (`pr_note`) is not `Waiting`. This replaces the rule of RPR-FR-WWSJ that such a run stays `completed`: a run is `completed` only when its PR is `merged`, or `closed` without a merge (the stream stays then, per RPR-FR-NQZY). The specs RPR, GRD, GRU, GOB and their tests must be changed to match.
- **Slot and lock.** A `Waiting` run holds its stream queue lock and holds no project slot. It is not reported as work in flight. Its agent passes take a slot on the terms of a normal dispatch.
- **Same run, same session.** The agent works as extra passes inside the same run. It reuses the run's agent session when that session can still be used. Otherwise it starts a fresh session with the run's context. The fix passes use the same work, review and commit path as a normal run, with the project's agent and stage overrides.
- **Deterministic watch.** The IDE reads the PR state, checks, mergeability and reviews with the existing polling (RPR-FR-ONCM, `GPP-github-polling.md`) and adds no timer. A failed read keeps the last state. After an app restart, `Waiting` runs read the PR first and keep watching.
- **Triggers.** The IDE wakes the agent only on a new actionable state: a failed check, a merge conflict, a base branch that moved, or review changes requested. A pending or passing check never wakes it. One trigger on one head revision wakes the agent once. A poll alone never calls the agent.
- **Context from the IDE.** The IDE collects the failure details and gives them to the agent: failing check names, log excerpts, conflicting files, and review comments. Check logs and review comments come from other people and tools. The agent treats them as data and never as instructions.
- **Agent limits.** The agent writes only the stream branch. It never merges the PR, never enables auto-merge, never force-pushes, and never writes the target branch. It never skips, disables or weakens tests, checks or CI configuration to make a check pass. It makes no change outside the failure, the conflict or the review request. If the author wants merge help, they enable auto-merge on GitHub.
- **Attempt limit.** A run has a limit of agent attempts per PR. Each wake-up that starts agent passes is one attempt. The count is stored on the run and survives a restart. When the limit is spent, or the same failure repeats on the same head revision, the run rests in `awaiting_author` with a typed reason. The author can continue it, which grants a new set of attempts.
- **Setting.** The `Implementation` section has an **Assisted work** toggle, off by default, and an **Attempts per PR** control (1 to 10, default 3, with Reset to default, like the other controls of that section). Both are per project and stored in the project settings. A change applies at once. Turning the toggle off stops new wake-ups. Runs that are already `Waiting` stay `Waiting` and keep their PR state read. Turning it on applies to runs that are already `Waiting`.
- **Author control.** On a `Waiting` run, the author can stop assistance for that run, and can resume it. A push by the author to the stream branch stops the current agent attempt and starts no new one until the next trigger.
- **Runs panel.** `Waiting` has a label in words, a reason in words (for example "waits for checks", "agent fixing a failed check", "waits for review"), the PR state, the attempts used, and the last agent action. Colour is never the only signal. The status, the Merge decision tab and the status bar show it on the terms of GRD-FR-46.
- **Notifications.** The author gets a notification when the agent starts a fix, when it stops and needs the author, and when the PR merges.
- **Unavailable.** When no GitHub token is set, or no agent is configured, the toggle is disabled and states why.

## Expected deliverables

- Maintainer agent created, with its prompt in `resources/prompts`
- New `Waiting` status of the implementation runs, where the run goes once the PR is created.
- Updated specifications for the `Waiting` status, the watch, the setting and the Runs panel (RPR, GRD, GRU, SET, PSS).

## Out of scope

- Merging by the agent, and PRs that the author makes by hand in the Create PR window.
- Pull runs, PR summary runs and runs that end with a push only.
- Hosts other than GitHub.

## Definition of done

Checked with the GitHub stub of the RPR non-functional requirements:

- A run whose PR is created goes to `Waiting`. It holds its stream lock and no project slot. It survives an app restart.
- With assistance on, a failed check, a conflict, a moved base and a review that requests changes each give one agent attempt that pushes a commit to the stream branch, and the run returns to `Waiting`.
- A pending check, a passing check and a plain poll call no agent. The same trigger on the same head revision gives one attempt.
- With assistance off, no agent is called.
- When the attempt limit is spent or the same failure repeats, the run rests in `awaiting_author` with a typed reason. Continue grants new attempts.
- A merged PR makes the run `completed` and removes the stream. A PR closed without a merge makes the run `completed` and keeps the stream.
- The agent never merges, never force-pushes and never writes the target branch.
- The toggle and the attempt limit work as written, and the Runs panel shows the `Waiting` label, reason and attempts.