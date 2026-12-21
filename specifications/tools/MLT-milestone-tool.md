# Milestone tool

**Spec code:** `MLT`

## Intent
The milestone tool is how a graduation agent tells the author where its turn stands. The application serves it to the agentic CLI of the turn through the agent MCP endpoint (`../core/AME-agent-mcp-endpoint.md`), so the agent reports its plan with a tool call and not with text that it must remember to write. Each call gives the whole milestone list, so the agent can change its plan at any time, and a resumed call reads the list back and continues it. The application records each accepted list as one `milestone` activity, and the run region draws the newest one (per `../ui/GRU-graduation-runs.md`). The list is for display only and decides nothing about the run.

## Functional requirements
1. **MLT-FR-VEYF** The tool set is two tools of the MCP server `synthesis`: `update_milestones` and `read_milestones`. Their names, descriptions, and input schemas are the fixed text of the contract surface, compiled into the binary. They are the same for every turn and every vendor.
2. **MLT-FR-TARN** The tools of one launch are bound to the **milestone state** of that launch (per `EAC-execute-agent-cli.md` EAC-FR-HRTK). The state is a list of milestones and one optional `now` line. It starts as the seed of the launch (EAC-FR-MGZO), or as an empty list with no `now` where the launch has no seed.
3. **MLT-FR-OGQX** An accepted `update_milestones` call replaces the whole state with the list and the `now` it gives. The milestones keep the order of the call. A milestone of the old list that the call does not hold is gone.
4. **MLT-FR-WCYX** A call holds 1 to 30 milestones. Each `status` is one of `pending`, `in_progress`, `done`, and `skipped`. Any number of milestones can be `in_progress`, none included.
5. **MLT-FR-VJPU** Each title is trimmed, and each run of white space in it becomes one space. The result is not blank, has at most 120 characters, and holds no control character. The `now` line follows the same rules with at most 300 characters. A `now` that is absent, `null`, or blank after the trim means no `now`.
6. **MLT-FR-ZTGY** A call with an unknown field, a missing field, a wrong type, or a value outside MLT-FR-WCYX or MLT-FR-VJPU is refused as `InvalidArgs`, retryable. The message names the field at fault and the rule. A refused call changes no state and records nothing.
7. **MLT-FR-WKVE** Each milestone of the state carries `since`: the time at which it got its current status. A milestone whose title and status equal those of a milestone of the previous state keeps that milestone's `since`. Every other milestone takes the time of the call.
8. **MLT-FR-JMXC** An accepted call whose list and `now` equal the state, titles and statuses compared after the normalization of MLT-FR-VJPU, changes nothing, records nothing, and answers with `changed: false`.
9. **MLT-FR-XXMM** Every other accepted call becomes one `milestone` activity whose summary is the **milestone snapshot** of the new state (per `EAC-execute-agent-cli.md` EAC-FR-ZNBD), and it answers with `changed: true`.
10. **MLT-FR-QXAY** The milestone snapshot is one compact JSON line: `{"event":"milestones","milestones":[{"title":…,"status":…,"since":…}],"now":…}`, with the fields in that order, `now` as `null` where there is none, and `since` as an RFC 3339 UTC time in seconds.
11. **MLT-FR-FTBN** `read_milestones` takes no argument. It answers with the state, and it changes nothing and records nothing.
12. **MLT-FR-NDQH** Both tools answer with data (per `TLC-tool-conventions.md` TLC-FR-08): the `MilestoneState` of the contract surface, where `changed` is absent for `read_milestones`.
13. **MLT-FR-QBJD** A call of either tool never fails the turn and never changes its outcome, its response, its session, its stage, or a verdict. The application reads no meaning into a title.
14. **MLT-FR-FTCT** Calls of one launch are applied one at a time, in the order the endpoint receives them (per `../core/AME-agent-mcp-endpoint.md` AME-FR-XLJK). A call that arrives after the launch has ended is refused by the endpoint and changes nothing.
15. **MLT-FR-TOBK** No title and no `now` line goes to a log record. A log record of a call holds the tool name, whether it was accepted, and the number of milestones.

## Contract surface

This is a **served tool** in the sense of `TLC-tool-conventions.md` TLC-FR-OEYJ: the application implements it and serves it over MCP to an agentic CLI that the executor launches. It registers no Tauri command and is unreachable from `src/**` by any `invoke()`.

### The tools

```
server: synthesis

update_milestones(UpdateMilestonesArgs) → MilestoneState
read_milestones({}) → MilestoneState

UpdateMilestonesArgs {
  milestones: MilestoneInput[],     // 1 to 30, in plan order
  now?: string | null               // what the agent does now, one line
}

MilestoneInput {
  title: string,                    // at most 120 characters after normalization
  status: "pending" | "in_progress" | "done" | "skipped"
}

MilestoneState {
  milestones: Milestone[],
  now: string | null,
  changed?: boolean                 // update_milestones alone
}

Milestone {
  title: string,
  status: "pending" | "in_progress" | "done" | "skipped",
  since: string                     // RFC 3339 UTC, in seconds
}
```

### The descriptions

- `update_milestones` — *"Show the author where your turn stands. Give the whole milestone list each time, in plan order, with the status of each milestone, and a short `now` line that says what you do at this moment. Call it when you have a first plan, each time a milestone starts or ends, each time the plan changes, and at least every few minutes with a new `now` line. A call replaces the list that was shown before, so you can add, remove, rename, split, or skip milestones at any time. The list is for display only and changes nothing about the run."*
- `read_milestones` — *"Read the milestone list that the author sees now for this turn, as you or an earlier call of this turn last gave it. Use it when you continue a turn, then keep the list current with `update_milestones`."*

### The milestone snapshot

```
{"event":"milestones","milestones":[{"title":"Map the storage code","status":"done","since":"2026-12-21T10:20:35Z"},{"title":"Write the sync module","status":"in_progress","since":"2026-12-21T10:41:02Z"}],"now":"Writing the migration tests"}
```

## Non-functional requirements
- The largest snapshot that MLT-FR-WCYX and MLT-FR-VJPU allow is below the bound of `EAC-execute-agent-cli.md` EAC-FR-ZNBD, also where every character of a title needs a JSON escape.
- An agent sees the tools as `mcp__synthesis__update_milestones` and `mcp__synthesis__read_milestones` in Claude Code, and as the tools `update_milestones` and `read_milestones` of the server `synthesis` in Codex.
