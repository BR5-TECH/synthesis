# Task coverage tools

**Spec code:** `RTC`
**HLD:** FA-19

## Intent
The two tools with which a planning agent does the task coverage check of a feature. The first gives the agent the requirements of the ticket and the change requests to compare. The second takes its answer for each requirement. The application computes the result (per `../core/TCV-task-coverage.md`), so an agent cannot report that the tasks are enough and leave a requirement out.

## Functional requirements
1. **RTC-FR-QOPS** The set is two `rig` portable tools that conform to `TLC-tool-conventions.md`: `read_task_coverage` and `report_task_coverage`. The first is read-only. Each description and each parameter schema is the fixed text of the contract surface.
2. **RTC-FR-ONAT** Both tools are attached to each turn on a `factory` target and to no other turn (per `../ai/CVL-conversation-loop.md` CVL-FR-ETSC). `report_task_coverage` is not attached to an advisor turn (per CVL-FR-HNGB) or to a sub-agent.
3. **RTC-FR-YEEM** `read_task_coverage` takes the id of a feature and returns the `CoverageInput` of `../core/TCV-task-coverage.md`, with the last result of the feature as `last`: its status, whether it is old, and its requirements that are not covered: the id of each one of the ticket, and the text of each one that the agent found. `last` is null where there is none.
4. **RTC-FR-HRHR** `report_task_coverage` records the report through `record_task_coverage`. It returns the status that the application computed, the requirements that are not covered (an id, or the text of an other requirement), the unused change requests, and the items that are not judged.
5. **RTC-FR-JZCN** `report_task_coverage` posts no comment and does not end the turn. The agent then answers the author, and it can propose the changes that close the gaps.
6. **RTC-FR-BVJB** A blank evidence, a missing text that is not there, and each other rule of TCV-FR-GRJP and TCV-FR-KGXZ is the **bad report** refusal. The message lists each problem with the id of its requirement, at most 40 of them, and says how many more there are.
7. **RTC-FR-QZJV** An evidence and a missing part have at most 300 characters each, and the text of an other requirement has at most 500. A report has at most 50 other requirements. More is the **bad report** refusal.
8. **RTC-FR-FERK** Each call logs its tool name, its outcome, and its duration, on the terms of `FTL-factory-tools.md` FTL-FR-CWOF. No record holds a text.

## Contract surface

### The descriptions
> `read_task_coverage`: Read what the task coverage check of one feature compares: each requirement of its ticket with an id, and the change requests of the feature. It also gives the `basis` that your report must name, and the last result. Read the text of each change request before you judge it: with `read_change` for the kind `draft`, and with `read_file` in `openspec/changes/<id>/` for the kind `openspec`.

> `report_task_coverage`: Report the task coverage check of one feature: for each requirement, if a change request or a specification covers it. Answer every requirement of `read_task_coverage` one time. Synthesis computes the result and shows it to the author as advice. It approves nothing and blocks nothing. Your turn goes on: tell the author the result, and propose the changes that close the gaps.

### Arguments
```
read_task_coverage   { feature_id }
report_task_coverage {
  feature_id, basis,
  requirements: { id, state, sources?, evidence?, missing? }[],
  other?: { text, state, sources?, evidence?, missing? }[]
}
state = "covered" | "partial" | "not_covered" | "asks_nothing"   // TCV-FR-PVYK
```

### Output
```
read_task_coverage   → CoverageInput with last: { status, old, open: (id | text)[] } | null
report_task_coverage → { status, open: (id | text)[], unused: id[], not_judged: item_id[] }
```

### Refusals
**no open project**, **unknown feature**, **stale basis**, **bad report**.

### Side effects
`report_task_coverage` stores one result of the feature. `read_task_coverage` has none.

## Non-functional requirements
- The tools hold no rule of their own. Each one calls the operation of `../core/TCV-task-coverage.md`.
