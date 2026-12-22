## Intent

The conversation agent gets a way to work with the milestones of the delivery plan: list them, propose new ones, propose changes to them, and propose to close or reopen them. It works on the same terms as the plan issue tools: it only proposes, the author accepts or rejects each row on the review card, and nothing reaches GitHub before the author accepts the row. The agent can plan a milestone and the issues of that milestone in one batch.

Users: authors and architects who plan delivery in a discussion. Scope: GitHub milestones of the polling repository of the selected GitHub Project. Out of scope: a milestone write with no review, a delete of a milestone, and milestones of a Flow file source.

## User journey

- User asks the agent, in a discussion, to plan delivery. The agent calls `list_plan_milestones` and `list_plan_issues`, and sees the milestones with their state, due date, and issue counts.
- The agent proposes one batch. For example: a `create_milestone` row `m1`, and `create_issue` rows that use `milestone_row` `m1`. The review card shows the rows. An issue row waits while its milestone row waits.
- User accepts the milestone row. The milestone is created on GitHub. User then accepts the issue rows, and they use the real milestone.
- User asks the agent to change a milestone (title, description, due date), to close it, or to reopen it. The agent proposes a `modify_milestone` row. The row shows each changed field as before and after.
- User asks the agent to close a milestone that holds open plan issues. The agent cannot propose it. It tells the user which issues are open, and can propose rows that close those issues in the same batch.
- If the milestone changed on GitHub after the proposal, accept fails with `changed_on_tracker`. The row shows the error and changes nothing.

## Requirements

- **Availability.** The new tool and rows follow the attachment rules of the existing plan tools (PIR-FR-HRXN, PPT-FR-DDSX, MPR-FR-ZCAM): attached while the delivery source is a GitHub Project with a `valid` configuration, and to no turn otherwise. They use the project token and the read and write path of `GDP-github-delivery-plan.md`. No new token flow, no MCP server.
- **Read tool `list_plan_milestones`.** A fourth read-only tool in the shape of `PIR-plan-issue-read-tools.md`. Arguments: optional `state` (`open` or `closed`), `limit` (default 50, at most 100), `offset`. A row holds: number, title, description (cut at 2000 characters with a flag), due date or null, state, count of open and count of closed plan issues in the milestone, and URL. It lists **every milestone of the polling repository, open and closed**, because a reopen needs closed ones. This is wider than GDP-FR-MYLM (plan milestones only), so the tool reads milestones from GitHub (paged REST) and counts plan issues from the read cache. When the GitHub read fails, it answers from the read cache, marked `stale`, with plan milestones only, and says so. It returns `readAt` and `stale`. It has the refusals `no open project` and `plan unavailable` of PIR. It declares no side effect.
- **Write rows.** `propose_plan_changes` gets two new ops. `create_milestone` carries a non-blank `title`, and optionally `description` and `due` (`YYYY-MM-DD`). `modify_milestone` carries `number` and at least one of `title`, `description`, `due` (`null` removes it), and `state` (`open` or `closed`). Both count toward the 20 rows of a call and follow the rules of `updates` (change, add, withdraw). A `change` update cannot change the `op` of a row.
- **Row refusals.** Typed and retryable, in the style of PPT: blank title; a `title` that another milestone of the repository has, or that another `create_milestone` row of the proposal has (GitHub refuses duplicate titles); a `number` that is no milestone of the repository; a bad `due` format; and a row that changes nothing against the milestone as it stands (this includes `state` equal to the current state).
- **Close rule.** A `modify_milestone` row with `state` `closed` is refused while a plan issue of the milestone is open. At proposal time, an issue that a row of the same proposal closes (`close_reason`) counts as closed. At accept time the check is made again against GitHub. It fails with a typed error that names the open issues, writes nothing, and the row shows the error. The write does not close issues and does not remove them from the milestone.
- **Reopen.** `state` `open` on a closed milestone reopens it, through the GitHub REST milestone update. Where GitHub refuses, the row fails with the typed error. The milestone returns to the plan on the next read.
- **`milestone_row`.** `create_issue` and `modify_issue` rows get the optional `milestone_row`: the `key` of an earlier `create_milestone` row of the same proposal. A row gives `milestone` or `milestone_row`, never both. Another key is a typed refusal. The existing `milestone` (exact title of a plan milestone, or `null`) stays unchanged.
- **Row dependency.** A row with `milestone_row` follows the dependency rules of the **Row dependency** requirement of the Roadmap planning change: it shows that it waits for its milestone, the author can accept it only after the milestone row is accepted and created, and then it uses the real milestone. Where the milestone row is rejected, failed, or withdrawn, the dependent row cannot be accepted and shows the reason. Accept creates the milestone through the GitHub path (`create_item` with the kind `milestone`) first, and then the issue with the `milestone_id` of the created milestone.
- **Stale writes.** A `modify_milestone` row records the milestone's `updated_at` and the value before of each changed field, read from GitHub in the same call as for issues (GDP-FR-PBSD). Accept fails with `changed_on_tracker` where the milestone changed.
- **Review card.** A `create_milestone` row shows title, description, and due date. A `modify_milestone` row shows each changed field as before and after, and for a close it shows the count of closed and open plan issues. Per-row Accept and Reject, state, typed error, and keyboard rules are those of the card (`MPV-map-proposal-review.md`).
- **Logging.** The same rule as PPT-FR-DGAA and PIR-FR-VNGK: counts and reasons, no title, description, or milestone name in a record.
- **Descriptions.** The fixed description of `propose_plan_changes` names the new ops, `milestone_row`, and the close rule, so a model plans a milestone before its issues in one batch. The description of `list_plan_milestones` says that it reads milestones, and that issues come from `list_plan_issues`.

## Expected deliverables

- The tool `list_plan_milestones`, built into the application, with its fixed description and parameter schema.
- The ops `create_milestone` and `modify_milestone`, and `milestone_row`, in the `propose_plan_changes` tool, with their validation and refusals.
- Backend path that applies an accepted milestone row through the GitHub adapter: create, update, close, and reopen of a milestone, with the open-issue check and the `updated_at` check.
- Support for milestone rows and the milestone dependency in the proposal store and the review card.
- Tests for: the close refusal with open issues, a close in the same batch as the issue closes, reopen, a duplicate title, `milestone_row` with a rejected milestone row, and a stale milestone.

## Specifications to update

- `specifications/tools/PIR-plan-issue-read-tools.md`: the fourth tool `list_plan_milestones`, its arguments, output, and description (the spec now says three tools).
- `specifications/tools/PPT-propose-plan-changes-tool.md`: ops `create_milestone` and `modify_milestone`, `milestone_row`, new refusals, the fixed description, the arguments and `PlanRowArg`, and the read-request budget.
- `specifications/core/GDP-github-delivery-plan.md`: a milestone state edit (close and reopen) with the open-issue check, a read of all repository milestones (GDP-FR-MYLM stays for the plan), a reopen in the adapter (GDP-FR-UPXR), and the typed errors for open issues and a duplicate milestone title.
- `specifications/core/MPR-map-plan-proposals.md`: the milestone ops in a proposal, the dependency on a `create_milestone` row, and the order of apply.
- `specifications/ui/MPV-map-proposal-review.md`: the display of milestone rows and the waiting state of a row that waits for its milestone.
- `specifications/tools/TLC-tool-conventions.md`: only where its list of declared tools needs the new read-only tool. 