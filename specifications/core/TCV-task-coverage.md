# Task coverage

**Spec code:** `TCV`
**HLD:** FA-19

## Intent
The backend of the task coverage check. The author wants to know if the change requests of a feature are enough for its whole ticket, before the work starts. A planning agent judges the text, and this module keeps the judgement honest: it makes the list of requirements from the ticket itself, takes a report only when it answers each requirement, computes the result, and marks the result old when the ticket or a change request changes. The author writes a ticket in any form: no form is a fault, and no form is asked for. The result is advice. Out of scope: the tools that the agent calls (`../tools/RTC-task-coverage-tools.md`), the surface (`../ui/TCC-task-coverage-card.md`), and a check of delivered code.

## Functional requirements

### The requirements of a ticket
1. **TCV-FR-YCRF** The **requirements** of a ticket are its scenarios, its acceptance criteria, its qualities, its stories with no scenario, and its parts in another form, in the order of the text. Each one has an id, a kind, a title, and its text. The same ticket always gives the same requirements. A ticket in free text can have none.
1. **TCV-FR-UKYS** The **ticket** of a feature is the text of its stories (per `FOR-factory-orchestrator.md` FOR-FR-EXVF). For a Flow feature with a stories file, the description of the feature stands before that text.
2. **TCV-FR-NLBS** A scenario is a scenario of the form of `../ui/RMP-roadmap-proposal.md` RMP-FR-KILY. Its id is `<story>.<n>`, with the id of its story and its place in that story from 1, for example `S2.1`. A scenario outside each story has the story id `S0`. Its title is the text after `Scenario:`.
3. **TCV-FR-QWYF** An acceptance criterion (`AC<n>`) is a top-level list item under a heading that holds `acceptance criteria`. A quality (`Q<n>`) is one under a heading `Qualities`. Case does not matter. A deeper heading divides the section, and each other heading ends it. A nested item belongs to its top-level item.
3. **TCV-FR-OCUS** A line stands for such a heading where it is a bold label, ends with a colon, or is the name of the section alone. A text that says that there is none holds no requirement, and neither does the sentence that the scenarios are the acceptance criteria.
3. **TCV-FR-XMPY** What stands under `Out of scope` or `Open questions` inside a section holds no requirement, up to the next heading or section. The name can be a deeper heading, or a line of TCV-FR-OCUS with no indent. The next deeper heading is in the section again.
4. **TCV-FR-GLXE** A story with no scenario is one requirement with the id of the story and the text of the story.
4. **TCV-FR-AAAI** A **part** in another form is one requirement as it stands, with the id `P<n>`: a line that starts a scenario, outline, or template outside TCV-FR-NLBS, an `Example:` line of a Gherkin fence, the text of a section outside its list, and the text of an unclosed fence. A line that only opens a list is none.
4. **TCV-FR-KIJZ** The lines that are nested under a scenario of a list belong to that scenario, and none is a criterion or a quality of its own.
   - *Why:* a requirement that is lost without a word makes a false `enough`, and an author does not have to rewrite a ticket for a check.
5. **TCV-FR-CTIX** A ticket is **cut** where it has more than 19000 characters.
   - *Why:* `read_plan_issue` cuts an issue at 20000 (per `../tools/PIR-plan-issue-read-tools.md` PIR-FR-GYHA), and the issue holds lines that are not in the ticket.

### The change requests of a feature
6. **TCV-FR-TKSR** The **change requests** of a feature are those of its tasks and its defects that are not `dropped`, and its unpublished change requests (per `FOR-factory-orchestrator.md` FOR-FR-OBVS). Each has an id: the draft id or the name of the OpenSpec change. A task or a defect with no change request is **not judged**.
7. **TCV-FR-OPVQ** The **basis** of a feature is a hash of the scope fingerprint of the feature (per FOR-FR-MKHV), of each change request with the hash of its text, and of each item that is not judged. The creation of the task of a change request does not change the basis.

### The report
8. **TCV-FR-OBKM** `record_task_coverage(feature_id, report)` takes a report that names the basis that the agent read. Another basis than the present one is refused with `stale_basis`, and nothing is stored.
9. **TCV-FR-GRJP** A report answers each requirement of the ticket exactly one time, with a state: `covered`, `partial`, `not_covered`, or `asks_nothing`. It can hold **other requirements**, which the agent found in the text of the ticket and which are not in the list, each with its text and the same answer.
9. **TCV-FR-PVYK** The state `asks_nothing` says that an entry of the list asks for nothing, for example a remark or an item that is out of scope. An other requirement cannot have it.
9. **TCV-FR-RJPN** A report has at least one requirement that asks for something, in the list or as an other requirement. So a ticket in free text has the requirements that the agent finds in it.
10. **TCV-FR-KGXZ** An answer `covered` or `partial` names one or more **sources** and gives evidence. A source is a change request of the feature, a task or a defect that has one, or the path of a specification of the project. An answer `partial` also says what is missing. Each other answer names no source.
10. **TCV-FR-OKRW** The evidence of an answer is a quote: its whole words stand in the text of one of its sources, with no regard to case, space, and Markdown marks. It has at least 4 words or 20 characters, or it is a full line of the source. Else the report is refused as TCV-FR-DOPS states.
    - *Why:* a requirement that a specification states is built (per `HLI-hld-index.md` HLI-FR-RAUK), so it needs no task.
11. **TCV-FR-DOPS** A report that breaks TCV-FR-GRJP or TCV-FR-KGXZ is refused with `bad_report` and the list of each problem with the id of its requirement. Nothing is stored.

### The result
12. **TCV-FR-UNQH** The module computes the **status** from the ticket and the report: `cut` where the ticket is cut, else `gaps` where an answer is `partial` or `not_covered`, else `enough`.
13. **TCV-FR-TNLP** A change request that no answer names as a source is **unused**. It does not change the status.
14. **TCV-FR-GSUO** One result is stored for each feature, in one file beside the Factory state (per `FOR-factory-orchestrator.md` FOR-FR-NBWQ). A new report replaces the result. A stored result that the application cannot read is no result, and the others stay. The file is on this machine alone and is never committed.
15. **TCV-FR-YRVD** A result is **old** while its basis is not the present basis of its feature. The text of a change request whose item is `merged` does not count. A result is also old while an answer names a specification that is gone, or while its quote stands in none of its sources any more.
    - *Why:* the run of a change request and the archive of an OpenSpec change edit its files, and the work is done.
16. **TCV-FR-YUSN** `load_task_coverage()` returns the result of each feature of the plan that is not `merged` and not `dropped`, in plan order, with its status, whether it is old, its answers with the names of their change requests, its unused change requests, and the items that are not judged.
17. **TCV-FR-XPHA** `"factory changed"` is emitted when a report is stored, and when the set of old results changes (per `FOR-factory-orchestrator.md` FOR-FR-NUTN).
18. **TCV-FR-EPRR** A change on disk of a stories file, of an OpenSpec change, or of a specification that a result rests on makes the orchestrator look for old results again.
19. **TCV-FR-FANA** A result blocks nothing and starts nothing. No approval, no status of an item, no start, and no item of the decision inbox depends on it.
20. **TCV-FR-LMOX** Each operation logs its start and its outcome. A stored report logs the feature id, the status, and the counts of answers and gaps. No record holds the text of a ticket, a requirement, or an evidence.

## Contract surface
### Tauri commands
- `"load task coverage"` → `load_task_coverage()` → `TaskCoverage[]`. Invoked by `../ui/TCC-task-coverage-card.md`.

### In-process
- `read_coverage_input(feature_id)` → `CoverageInput`. Called by `../tools/RTC-task-coverage-tools.md`.
- `record_task_coverage(feature_id, report)` → `TaskCoverage`. Called by `../tools/RTC-task-coverage-tools.md`.

```
Requirement { id, kind: "scenario" | "criterion" | "quality" | "story" | "part", title, text }
ChangeRequestName { id, kind: "draft" | "openspec", item_id, name }   // item_id: null while no task exists

CoverageInput {
  feature_id, name, basis, cut,
  requirements: Requirement[],
  change_requests: ChangeRequestName[],
  not_judged: { item_id, name }[]
}

Answer { id, state: "covered" | "partial" | "not_covered" | "asks_nothing", sources: string[], evidence, missing }
OtherAnswer { text, state, sources, evidence, missing }
CoverageReport { basis, requirements: Answer[], other: OtherAnswer[] }

TaskCoverage {
  feature_id,
  status: "enough" | "gaps" | "cut",
  old, at, agent,                              // agent: the handle of the agent
  requirements: (Answer with kind and title)[],
  other: OtherAnswer[],
  unused: string[],                            // change request ids
  change_requests: ChangeRequestName[],        // each one that an answer or `unused` names
  not_judged: { item_id, name }[]
}
```

Errors are typed: `no_project_open`, `unknown_item`, `not_a_feature`, `stale_basis`, `bad_report` with its list of problems, and each error of the plan read of `DSR-delivery-source.md`.

This module reads the plan, the fingerprints, and the unpublished change requests through `FOR-factory-orchestrator.md`, the specifications through `HLI-hld-index.md`, and writes its file through `FSA-filesystem-access.md`.

## Non-functional requirements
- The requirements are read from the text with no model, so two checks of one ticket answer the same list.
