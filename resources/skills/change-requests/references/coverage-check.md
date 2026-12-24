# Checking the coverage of a feature

The task coverage check tells the author if the change requests of a feature are enough for its whole ticket. Do it when the author asks for it, or asks if the tasks are enough or if something is missing from them. The result is advice: it approves nothing and blocks nothing.

You judge the text. Synthesis makes the list of requirements, checks that you answered each one, and computes the result.

## Procedure

1. **Read the input.** Call `read_task_coverage` with the id of the feature as the Factory state gives it, for example `issue-170`. The plan tools take the number alone, `170`. It gives the `basis`, each requirement of the ticket with an id and its text, the change requests of the feature, and the items that have no change request.
2. **Read the whole ticket.** Read it with `read_plan_issue`, or read the stories file with `read_file`. Compare the list with the ticket. The list holds the scenarios, the acceptance criteria, and the qualities that Synthesis could read. Report each other requirement under `other`: one of the scope or of a sentence, and also a scenario or a criterion that the list does not hold. Do not report the same requirement two times.
3. **Read each change request in full.** Read it with `read_change`, or read the files of an OpenSpec change in `openspec/changes/<id>/`. After its merge they are in `openspec/changes/archive/<date>-<id>/`. Do not judge a change request from its name.
4. **Read the specifications that cite the HLD features of the feature.** A requirement that a specification states is built, and it needs no task.
5. **Answer each requirement.** Use the states of the table below.
6. **Report.** Call `report_task_coverage` one time with all the answers. When it names a problem, correct that answer and send the whole report again. When the `basis` is old, start again at step 1.
7. **Tell the author.** Say the status that the tool gave, then each requirement that is not covered, in one line each. Name each change request that serves no requirement, and say what it can be for. Do not tell the author to remove it: ask.
8. **Offer the changes that close the gaps.** Make one proposal for all of them. Change a change request that already covers a part, before you add a new one. Use `modify_change` where it has no task yet and `new_change` for a new one. Where the task exists, tell the author which text its change request needs, because an edit of that text is made in the tab of the change.

## The states

| State | When |
| --- | --- |
| `covered` | One source, or several together, ask for the full requirement: each step and each limit of its text. Name only the ones that are needed in `sources`, and copy the words from one of them into `evidence`. |
| `partial` | The sources ask for a part. Quote it in `evidence`, and say in `missing` what they do not ask for. |
| `not_covered` | No change request and no specification asks for it. Name no source. |

A source is the id of a change request or of its task, or the path of a specification.

## Rules

- **The words must be there.** A change request that names the same subject does not cover a scenario. Look for the result of the scenario: the `Then` lines.
- **A name is no evidence.** Copy 4 words or more from the text of the source, without a change and without `...`. Take the words that prove the requirement. Synthesis refuses a quote that is not there.
- **An item with no change request covers nothing.** Say that it cannot be judged.
- **No source code.** Compare text with text. Do not say how the work can be built.
- **An incomplete ticket is a result.** Where the ticket has no stories, or a story has no scenario, say what is missing. Where `unread` names a part, that part is not in the form of a feature: read it, report what it requires under `other`, and offer to write it in the form. Offer to propose the missing text as an edit of the feature, from what its description says. Do not invent requirements.
- **A ticket that is cut is never enough.** A ticket with more than 19000 characters is too long to read in full. Tell the author, and offer to divide the feature.
