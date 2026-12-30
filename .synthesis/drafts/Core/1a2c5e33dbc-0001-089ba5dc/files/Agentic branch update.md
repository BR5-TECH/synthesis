## Intent
An implementation agent cannot get new code from the target branch during its run, also when the author asks through steering. Give the agent a safe way to do this.

## Requirements
- Task runs and OpenSpec apply runs on a stream, with their assisted work passes, give the agent a tool that asks for an update of the run's branch. The agent uses it when the author asks for it in steering, or when it needs new code from the target.
- Only work turns have the tool. A review turn never changes the files that it checks. When the author asks for an update during a review turn, the run gives the message to a work turn, also when the review verdict is ready.
- The request ends the turn. The application then fetches the recorded target branch of the run from `origin`, merges it into the run's working copy, and continues the run. It continues the same agent session where it can.
- The agent cannot select the source. In an assisted work pass, the source is the present base branch of the pull request, as for the updates that such a pass already does.
- An update does not spend a review pass. A run can update more than once.
- The application merges. It never rebases and never force-pushes.
- The agent gets no GitHub token, no Git credential, and no Git write access.
- The update works when the run holds uncommitted work, and loses none of it. A conflict with this work, or between commits, is not a failure.
- The update makes no commit. The merge becomes part of the commit of the run, after the review. That commit records the merged target commit as a parent, also when the run has no other change.
- The application never commits an unresolved conflict.
- An application stop, a pause or a discard during an update leaves no partly done merge. A stop or a pause loses no work.
- The agent resolves merge conflicts. It uses the applicable skills of the repository. The application adds no skill of its own. With no applicable skill, the agent still resolves the conflicts.
- A failed fetch or merge leaves the branch and the files as they were, and tells the agent why. The reason holds no credential.
- With nothing new on the target, nothing changes and the agent is told so.
- The review checks the conflict resolutions. The review and the proof of delivery do not count changes that came from the target as work of the run.
- The run timeline shows each update and its result.
- The update works with local execution and with remote execution.
- The author's **Update stream** action keeps its present rules.

## Out of scope
- Direct runs, pull runs, OpenSpec rework runs and PR summary runs.
- A2A and ACP agents.
- A button for the author.

## Specifications
Update each specification that this changes. This includes GRB-FR-PADR and GRB-FR-CYWM, which today allow only the author to start an update and give no agent a tool for it.

## Acceptance checks
- The author writes "pull main" in steering. The files of the run then hold the changes of the target, and the run continues. After the commit of the run, the branch holds the new commits of the target.
- A conflicting change ends with a resolved merge that the review checked.
- Uncommitted work from before the update is still there after it.
- With no network, the run continues on unchanged files, and the agent knows that the update failed.
- The author writes "pull main" during a review turn. The review changes no file, and a work turn then does the update.
- With nothing new on the target, no file and no commit changes, and the agent is told so.
- A second update in the same run brings the newer target commits and keeps the earlier resolutions.