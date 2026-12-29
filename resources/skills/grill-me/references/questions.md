# Good questions

## The sides to look from

Go through each side, and keep only the questions whose answer changes what is built. A side with nothing to ask stays out.

| Side | What to find |
| --- | --- |
| Result | What is different for the user when the work is done, and how the author sees that it works. |
| Moment of use | Who uses it, when, how often, and what they do just before and just after. |
| The idea itself | If a smaller change, an existing part, or no change gives the same result. |
| Scope | What stays out, and what must come together with it. |
| Failure | What the user sees when it does not work: offline, slow, refused, half done, done two times. |
| What exists | What changes for people who use it today, for stored data, and for a rule that a specification states. |
| Security and data | What can leak, who can do it, and which data leaves the computer. |
| Cost | What it costs to build and to run, and if the author pays that each day or one time. |

A request often names a solution. Ask for the problem behind it when the solution is not the only way: "Do you need a refresh at start, or a list that is correct when you open it?"

## One question

- Ask one thing. Use the words of the product, and not names from a document that the author did not read.
- Give two or three options that are really different. "Yes" and "no" are good options only when both have a real effect.
- Say in the description of each option what the author gets and what they pay for it.
- Do not ask what every author answers in the same way, for example if errors must be handled.

## The context

The author reads the `context` above the questions. Write two or three short sentences, and then at most four lines. Do not repeat the questions.

- **First round:** what the request changes today, the specifications and the plan items that it touches by name, and an earlier decision that it contradicts.
- **Later round:** what the last answers changed, what the work touches now, and what is settled.

## Example: one round

The author writes: "The export takes too long. Can we do it in the background?"

Context:

> Today the export blocks the window until the file is written. A background export changes the rule in the specification **Document export** that only one export runs at a time. No open task touches it.

1. **What is too long for you: the wait, or not knowing how long it takes?** Options: the wait; no progress; both. This is the challenge: a progress bar can be enough.
2. **What must happen when you close the project during an export?** Options: finish it; ask me; stop it.
3. **How do you want to know that the file is ready?** Options: a line in the status bar; a notification; both.

The author selects "the wait", "ask me", and "a line in the status bar". Nothing is open and the work did not grow, so the proposal comes now.

## Example: the work grows

The same author answers the second question in own words: "Finish it, also when I quit the application."

This answer touches more than the export. Work that continues after the application ends needs a process that stays, and the specification **Quit** says that no work of a project continues after a quit. So a second round follows.

Context:

> An export that continues after a quit is larger than the rest of this work. It contradicts the specification **Quit**, which ends all work of a project. Settled: the wait is the problem, and the status bar shows the result.

1. **Is an export after a quit worth its own feature?** Options: background export now, and after a quit later; both now; continue the export at the next start.

The options of this question were not known in the first round. That is why it was not asked there.
