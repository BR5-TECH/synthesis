## Intent

If a run did not give the result the author wanted, the author needs a simple way to intervene. After a run rests, its region in the Runs panel offers two more actions: **Follow-up task** and **Open terminal**. **Follow-up task** creates a draft that later runs on top of the same run, in the same branch and worktree. **Open terminal** opens a terminal, or an agentic CLI, on that branch and worktree. The author can then correct the work by hand or with an agent, or ask for more work, without leaving the IDE.

## User journey

- As an author, when a run has stopped with a result that is not right, I press **Follow-up task** on the run. A new draft opens. I write the next task and press **Implement**. The start dialog already points at the place where the first run worked, so the new run continues on top of it.
- As an author, when I want to look at or fix the work myself, I press **Open terminal** on the run and choose **Host shell**. A terminal tab opens in the IDE, in the checkout of that run.
- As an author, when I want an agent to continue by hand, I press **Open terminal** and choose **Agent CLI**. An interactive session of the agent that the run used opens in a terminal tab, in the checkout of that run.
- As an author, when a button cannot work for a run, I see the button disabled and I read the reason in words on it.

## Requirements

- **Where the buttons show.** **Follow-up task** and **Open terminal** show in the action row of a run's region in the Runs panel, beside **Open change** and **Refresh pull request**. They show for a run in a resting state: completed, blocked, interrupted, awaiting author, discarded or failed. They do not show for a queued run, or for a run that does agent work (`working` or `reviewing`). They show for stream runs and for direct runs. The action row stays a foot bar that is always visible (GRU-FR-OZAR).
- **Follow-up task.** Pressing it creates a new empty draft. The draft is not prefilled with run context. It remembers the place of the run, and the start dialog uses that place as its preselected choice when the author starts the draft. The button itself starts no run.
  - For a stream run, the preselected choice is the stream of the run. The new run joins the queue of that stream, so it works in the same branch and working copy.
  - For a direct run, the preselected choice is **Work directly** in the worktree of the run. The existing checks of a direct start still apply: that worktree must be active, on its branch, and clean at the start. The button does not check that the worktree is clean. A refusal comes from the start, with its existing typed error.
  - The author can change the choice in the start dialog before the start.
- **Open terminal.** Pressing it opens a menu with two entries: **Host shell** and **Agent CLI**.
  - **Host shell** opens a terminal tab in the IDE, with a shell on the host, on the terminal target of the run. The tab opens and takes focus, as for any new terminal (`TRM-terminals.md`).
  - **Agent CLI** opens an interactive session of the agentic CLI of the vendor that the run used, on the same target. There is no vendor choice. The entry is disabled, with the reason, when that vendor is not an available Agent CLI for the target (for example an API vendor, or a vendor that is not verified).
  - The terminal target is the stream for a stream run, and for a direct run on a stream's working copy. For a direct run on an ordinary worktree, it is that worktree. The terminal works in the checkout of the run, never in another one.
  - On Windows, the terminal surface is not offered, so **Open terminal** is not rendered (`TRM-terminals.md` TRM-FR-DQYZ).
- **Disabled states.** A button stays in place and is disabled, with its reason in words, when its target cannot take the action. The cases are: the stream was removed (for example after its pull request merged); the working copy or worktree is gone; for a direct run, the worktree of the run is not the active worktree (**Follow-up task** only). The author is never left to guess why a button does nothing. A button is never hidden for these cases.
- **Accessibility.** The buttons, the menu and the reasons work by keyboard alone. Every state and reason is carried in words and in accessible semantics, not by colour alone (GRU-FR-NBRO).
- **Fit with current rules.** The Runs panel still starts no run. **Follow-up task** creates a draft and starts nothing. The author starts the run from the draft, in the start dialog, as today (RUN-FR-09, GRU-FR-GLSO).

## Expected deliverables

- The two buttons in the action row of a resting run, with the visibility, behaviour and disabled states above.
- A draft that remembers the place of the run it follows, and a start dialog that preselects that place: the run's stream, or **Work directly** in the run's worktree.
- The **Open terminal** menu with **Host shell** and **Agent CLI**, using the existing terminal sessions.
- The specifications that this change touches are updated to say the new rule, at least those of the Runs panel and graduation runs, the terminals, the start dialog and the new draft. The two rules that say the Runs panel offers no way to start work state that **Follow-up task** only creates a draft.
- Definition of done: for a stream run and for a direct run in each resting state, the author can see both buttons; **Follow-up task** opens a draft whose start dialog preselects the correct place; **Host shell** and **Agent CLI** open a focused terminal tab in the checkout of the run; and each disabled case shows its reason in words.