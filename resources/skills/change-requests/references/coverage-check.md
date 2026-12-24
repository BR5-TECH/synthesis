# Checking the coverage of a feature

The task coverage check tells the author if the change requests of a feature are enough for its whole ticket. Do it when the author asks for it, or asks if the tasks are enough or if something is missing from them. The result is advice: it approves nothing and blocks nothing.

You judge the text. Synthesis makes the list of requirements, checks that you answered each one, and computes the result.

## Procedure

1. **Read the input.** Call `read_task_coverage` with the id of the feature as the Factory state gives it, for example `issue-170`. The plan tools take the number alone, `170`. It gives the `basis`, each requirement of the ticket with an id and its text, the change requests of the feature, and the items that have no change request.
2. **Read the whole ticket.** Read it with `read_plan_issue`, or read the stories file with `read_file`. Take the ticket in the form that the author chose. The list holds the scenarios, the acceptance criteria, and the qualities, each story with no scenario, and each part in another form (`P1`, `P2`). Compare the list with the text, and report each requirement that it does not hold under `other`. A ticket in free text has an empty list: find what it asks for, and report each thing under `other`. Do not report the same requirement two times.
3. **Read each change request in full.** Read it with `read_change`, or read the files of an OpenSpec change in `openspec/changes/<id>/`. After its merge they are in `openspec/changes/archive/<date>-<id>/`. Do not judge a change request from its name.
4. **Read the specifications that cite the HLD features of the feature.** A requirement that a specification states is built, and it needs no task.
5. **Answer each requirement.** Use the states of the table below.
6. **Report.** Call `report_task_coverage` one time with all the answers. When it names a problem, correct that answer and send the whole report again. When the `basis` is old, start again at step 1.
7. **Tell the author.** Say the status that the tool gave, then each requirement that is not covered, in one line each. Name each entry that you gave `asks_nothing`, so that the author can correct you. Name each change request that serves no requirement, and say what it can be for. Do not tell the author to remove it: ask.
8. **Offer the changes that close the gaps.** Make one proposal for all of them. Change a change request that already covers a part, before you add a new one. Use `modify_change` where it has no task yet and `new_change` for a new one. Where the task exists, tell the author which text its change request needs, because an edit of that text is made in the tab of the change.

## The states

| State | When |
| --- | --- |
| `covered` | One source, or several together, ask for the full requirement: each step and each limit of its text. Name only the ones that are needed in `sources`, and copy the words from one of them into `evidence`. |
| `partial` | The sources ask for a part. Quote it in `evidence`, and say in `missing` what they do not ask for. |
| `not_covered` | No change request and no specification asks for it. Name no source. |
| `asks_nothing` | The line is in the list, but it asks for nothing: a remark, a link, an example, or an item that the author put out of scope. Name no source. |

A source is the id of a change request or of its task, or the path of a specification.

## Rules

- **The words must be there.** A change request that names the same subject does not cover a scenario. Look for the result of the scenario: the `Then` lines.
- **A name is no evidence.** Copy 4 words or more from the text of the source, without a change and without `...`. Take the words that prove the requirement. Synthesis refuses a quote that is not there.
- **An item with no change request covers nothing.** Say that it cannot be judged.
- **No source code.** Compare text with text. Do not say how the work can be built.
- **Any form of ticket is good.** A ticket is good when a reader understands it and it agrees with the HLD feature that it cites. Do not ask for stories, scenarios, or another form, and do not call a ticket incomplete. Do not invent requirements.
- **You can offer, and not require.** Where the text is hard to understand, or does not agree with the HLD, say so in one line and offer one time to improve it. When the author does not take the offer, continue with the ticket as it is.
- **A ticket that is cut is never enough.** A ticket with more than 19000 characters is too long to read in full. Tell the author, and offer to divide the feature.
