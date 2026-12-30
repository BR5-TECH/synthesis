# Plan issue read tools

**Spec code:** `PIR`
**HLD:** FA-2, DL-1

## Intent
The four tools that an agent in a discussion uses to read the delivery plan: `list_plan_issues`, `search_plan_issues`, and `read_plan_issue` read the issues of the selected GitHub Project that are part of the plan, and no other issue of the repository; `list_plan_milestones` reads the milestones of the polling repository, with the count of plan issues of each. They reuse the project token, the selected Project, and the read path of `../core/GDP-github-delivery-plan.md`. They are the agent's eyes for gap analysis between a design document and the plan, and for a check of what the plan holds before the agent proposes an issue from any discussion. They write nothing. Out of scope: reading an issue that is not in the plan, which is `RTK-read-ticket-tool.md`; listing the issues that are not in the plan, which is `LUI-list-unplanned-issues-tool.md`; proposing a change, which is `PPT-propose-plan-changes-tool.md`; and reading the design document, which `RFT-read-file-tool.md` does.

## Functional requirements
1. **PIR-FR-NBCT** Each of the four is a `rig` portable tool that conforms to `TLC-tool-conventions.md` in full, and is declared read-only (per TLC-FR-17). A call creates, modifies, and deletes no file, changes nothing on GitHub, and mutates no store other than the read cache of the plan (PIR-FR-NRLP).
2. **PIR-FR-VMSF** `description()` returns the fixed text of the contract surface and `parameters()` returns the JSON Schema of the contract surface (per TLC-FR-05, TLC-FR-06). Neither varies by conversation, agent, or project.
3. **PIR-FR-HRXN** The tools are attached to a discussion turn on the terms of `../ai/CVL-conversation-loop.md` CVL-FR-RWQB and CVL-FR-NTZZ (per `../core/MPR-map-plan-proposals.md` MPR-FR-ZCAM). A call while the plan is not available is the **plan unavailable** refusal. With no project open a call is the shared **no open project** refusal (per TLC-FR-13).
3. **PIR-FR-NTWD** The **plan unavailable** refusal gives its reason, so that the agent can tell the author. The reason is one of these: the project has no delivery source; the source is GitHub and no GitHub Project is selected; the source is a plan file that does not exist; the plan file does not pass validation; the project settings cannot be read; or the configuration of the GitHub Project is not valid, with its error (per `../core/GPP-github-polling.md` GPP-FR-EHRC). The reason names no path and no token.
4. **PIR-FR-JEBI** The tools reach **plan issues** only: the issues of the selected Project that are of the polling repository and whose kind is mapped (per `../core/DSR-delivery-source.md` DSR-FR-MKIG, DSR-FR-TZDZ). A pull request, an excluded issue, an unmapped issue, and an issue of another repository are never listed, found, or read.
5. **PIR-FR-JPMU** `list_plan_issues` returns plan issues in Project order, filtered by the optional `state`, `type`, `milestone`, `status`, `label`, and `parent` arguments. It returns at most `limit` issues (default 50, at most 100) from `offset`, and the total that matches. A row holds the number, title, Type, state, close reason, milestone title, parent number, and Status. The read cache holds no labels, so a row holds none, and `read_plan_issue` gives the labels of one issue. The `label` filter checks at most 50 issues, in Project order, against GitHub, with one read request for each.
6. **PIR-FR-DFKG** A first page (`offset` 0) also returns the **catalog** of the plan: its milestones with number, title, and state, the Types the repository offers, the options of the Project Status field, and the names of the repository labels. If the labels cannot be read, the catalog holds `labels: null` and the call still succeeds.
7. **PIR-FR-APBD** `search_plan_issues` takes a `query` and returns the plan issues whose title or body matches it, best first, with the same row as PIR-FR-JPMU and one short snippet of the body. It returns at most `limit` issues (default 20, at most 50). A blank `query` is the **blank query** refusal.
8. **PIR-FR-GYHA** `read_plan_issue` takes an issue `number` and returns the whole issue: title, full body, Type, state, close reason, milestone, parent, sub-issues, labels, Status, blocked-by relations, `updated_at`, and URL. The body is cut at 20000 characters with a flag when it is cut. A number that is not a plan issue is the **not a plan issue** refusal.
9. **PIR-FR-NRLP** `list_plan_issues` with `offset` 0 and `search_plan_issues` first read the plan from GitHub as a load with `refresh` true does (per `../core/GDP-github-delivery-plan.md` GDP-FR-LKXA). That read replaces the read cache. They answer from it and name its `read_at`. `read_plan_issue` reads the issue from GitHub, so the value it returns is current.
9. **PIR-FR-QKAT** `list_plan_issues` with a later `offset` answers from the read cache, so that its pages come from one read. Where the GitHub read of PIR-FR-NRLP or PIR-FR-GYHA fails, the call answers from the read cache with `stale` true. Where no read cache exists, it is the **could not read** refusal.
10. **PIR-FR-ZVSC** The tools use the token and host of `../core/GDP-github-delivery-plan.md` (GDP-FR-ZGJB). They add no token flow, no second credential, and no MCP server. They never put a token in a result.
11. **PIR-FR-APMQ** The refusals are those of the contract surface. A refusal ends nothing: the agent corrects the call or answers in prose.
12. **PIR-FR-VNGK** Each call emits under the `ai` and `backend` domains (per TLC-FR-14): one `DEBUG` record naming the tool and the count returned, and one `WARN` record on a refusal naming the tool and the reason. No record carries a title, a body, a query, or a token.
13. **PIR-FR-QMLB** `list_plan_milestones` returns the milestones of the polling repository in the order GitHub gives them, filtered by the optional `state` (`open` or `closed`). It returns at most `limit` milestones (default 50, at most 100) from `offset`, and the total that matches. It lists **every milestone of the repository, open and closed**, because a reopen needs the closed ones. This is wider than the plan milestones of `../core/GDP-github-delivery-plan.md` GDP-FR-MYLM.
14. **PIR-FR-TWKD** A row of `list_plan_milestones` holds the number, title, description, due date or null, state, count of open plan issues, count of closed plan issues, and URL. The description is cut at 2000 characters, and the row carries a flag when it is cut. The counts are of plan issues only (PIR-FR-JEBI), counted from the read cache of the plan.
15. **PIR-FR-HCYN** `list_plan_milestones` reads the milestones from GitHub with the read of every milestone of the adapter (per `../core/GDP-github-delivery-plan.md` GDP-FR-RPLM), so the milestones are current, and it puts what it read into the read cache. Where that read fails, it answers from the read cache, marked `stale`, with the plan milestones only (GDP-FR-MYLM) and no more, and the output names the error. The output carries `readAt` and `stale`. A call changes nothing on GitHub.
16. **PIR-FR-ZNSA** The description of `list_plan_milestones` says that the tool reads milestones, and that the issues of the plan come from `list_plan_issues`, so a model does not use it to look for issues.
17. **PIR-FR-RBCZ** For a `file` source, the tools read the Flow file of the source from disk and contact no network. A plan issue is each item of the Flow that is not a milestone. Its number is its item id, its title is its name, its body is its description, and its state comes from `../core/FDL-flow-delivery.md`.
18. **PIR-FR-ERTZ** For a `file` source, `list_plan_milestones` reads the milestone items of the Flow, with the id in place of the number, no URL, and the count of open plan issues as the items under the milestone that are not `done` or `dropped`.

## Contract surface
Four tools, conforming to `TLC-tool-conventions.md` in full. They are attached by `../ai/CVL-conversation-loop.md` (CVL-FR-LCSN) and have no Tauri command, event, or frontend reach of their own.

### The tools
`list_plan_issues`, `search_plan_issues`, `read_plan_issue`, `list_plan_milestones` — `rig` portable tools, constructed per turn (per TLC-FR-15). Each constructor takes the turn's project handle and nothing that names an issue or a repository.

### The descriptions
- `list_plan_issues` — *"List the issues of the delivery plan: the issues of the selected GitHub Project. Filter by state, Type, milestone, Status, label, or parent. The first page reads the plan from GitHub now, and also gives the catalog: the milestones, the Types, the Status options, and the labels that exist. Use it to see what the plan holds before you propose a change."*
- `search_plan_issues` — *"Search the issues of the delivery plan by words in the title or the body. It reads the plan from GitHub now. Use it to find out whether the plan already holds an issue for a part of a design."*
- `read_plan_issue` — *"Read one issue of the delivery plan in full: body, labels, milestone, parent, sub-issues, Status, and relations. Pass its issue number, or its item id where the plan is a Flow file. The id of a task is not such a number: read the text of a task with `read_task`. It reads no issue that is not part of the plan."*
- `list_plan_milestones` — *"List the milestones of the repository of the delivery plan, open and closed: number, title, description, due date, state, and the count of open and closed plan issues of each. It reads milestones only. The issues of a milestone come from `list_plan_issues`. Use it before you propose to create, change, close, or reopen a milestone."*

### Arguments
```
ListPlanIssuesArgs   { state?: "open"|"closed", type?: string, milestone?: string, status?: string, label?: string, parent?: integer, limit?: integer, offset?: integer }
SearchPlanIssuesArgs { query: string, limit?: integer }
ReadPlanIssueArgs    { number: integer }
ListPlanMilestonesArgs { state?: "open"|"closed", limit?: integer, offset?: integer }
```

### Output
Data (per TLC-FR-08):
```
ListPlanIssuesOutput   { total, offset, readAt, stale, issues: PlanIssueRow[], catalog?: { milestones: { number, title, state }[], types: string[], statuses: string[], labels: string[] | null } }
SearchPlanIssuesOutput { total, readAt, stale, issues: (PlanIssueRow & { snippet })[] }
ReadPlanIssueOutput    { number, title, body, bodyCut, type, state, closeReason, milestone, parent, subIssues: number[], labels: string[], status, blockedBy: number[], updatedAt, url }
PlanIssueRow           { number, title, type, state, closeReason, milestone, parent, status }
ListPlanMilestonesOutput { total, offset, readAt, stale, error?: string, milestones: PlanMilestoneRow[] }
PlanMilestoneRow       { number, title, description, descriptionCut, due: string | null, state, openIssues, closedIssues, url }
```

### Refusals
- **no open project** — the shared refusal: kind `NotFound`, not retryable.
- **plan unavailable** — kind `NotFound`, not retryable: *"The project has no valid GitHub Project or valid Flow file for its plan. Reason: <reason> Tell the author the reason; asking again will not succeed."* (PIR-FR-NTWD)
- **blank query** — kind `InvalidArgs`, retryable: *"Give words to search for in `query`."*
- **not a plan issue** — kind `NotFound`, retryable: *"Issue number N is not part of the delivery plan. List the plan issues to find the right number."*
- **could not read** — kind `Other`, retryable: *"The plan could not be read."*

### Side effects
Declared in full (per TLC-FR-17): the read of PIR-FR-NRLP replaces the read cache of the plan in the machine store and emits `"github delivery plan changed"` (per `../core/GDP-github-delivery-plan.md` GDP-FR-YOSF, GDP-FR-URZY). Nothing else changes. `read_plan_issue` makes one read request to GitHub, `list_plan_issues` also reads the labels of its first page, and `list_plan_milestones` makes one read of every milestone.

## Non-functional requirements
- A later page of a list makes no request to GitHub, except the reads of a `label` filter (PIR-FR-JPMU). A first page and a search make the paged plan read of GDP, not one request for each issue. A list of milestones makes the one read of PIR-FR-HCYN and no read for each issue.
- The descriptions say that the tools read the plan only, so a model does not use them to look for other issues of the repository.
