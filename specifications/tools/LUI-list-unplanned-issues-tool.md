# List unplanned issues tool

**Spec code:** `LUI`
**HLD:** FA-23

## Intent
The tool that an agent uses to find the work that the delivery plan does not hold: the open issues of the repository of the project that have no plan item. An author who brings an existing project has such tickets, and does not know their numbers by heart. With the list, the agent can connect them to the design. It writes nothing on GitHub. Out of scope: the plan issues, which are `PIR-plan-issue-read-tools.md`; the text of one issue, which is `RTK-read-ticket-tool.md`; closed issues; and taking an issue into the plan, which is `PPT-propose-plan-changes-tool.md`.

## Functional requirements
1. **LUI-FR-KVQD** `list_unplanned_issues` is a `rig` portable tool that conforms to `TLC-tool-conventions.md` in full, and is declared read-only (per TLC-FR-17). It changes nothing on GitHub, writes no file, and mutates no store other than the read cache of the plan.
2. **LUI-FR-HZNE** The tool is attached on the terms of `../ai/CVL-conversation-loop.md` CVL-FR-JQUM. It answers only in a turn whose trigger is a comment of a person or a speech. Every other turn gets the **no person asked** refusal, and no request is sent.
   - *Why:* the titles and labels of a stranger must not reach an agent that nobody watches.
3. **LUI-FR-WMBT** The tool returns the open issues of the polling repository (per `../core/GPP-github-polling.md` GPP-FR-RGNM) that have no plan item. It returns no pull request and no closed issue.
4. **LUI-FR-DRAX** For a `github` source, an issue has a plan item when it is a plan issue (per `PIR-plan-issue-read-tools.md` PIR-FR-JEBI). Thus an excluded or unmapped issue of the selected Project is in the list.
5. **LUI-FR-SQJF** For a `file` source, an issue has a plan item when the ticket line of an item names its address (per `../core/MPR-map-plan-proposals.md` MPR-FR-VIAQ). Where the project has no plan (no delivery source, no selected GitHub Project, or no plan file), no issue has a plan item.
6. **LUI-FR-PCUY** A row holds the number, title, Type or null, state, and labels of an issue. The tool reads no description, no writer, no comment, and no count of comments.
7. **LUI-FR-NGEK** The rows are in the order of the number, lowest first. The tool returns at most `limit` rows (default 50, at least 1, at most 100) from `offset`, and the total of the issues that have no plan item.
8. **LUI-FR-TVLO** One call reads at most 2000 open issues of the repository, the oldest first. Where the repository has more, `cut` is true.
9. **LUI-FR-BHRS** A call with `offset` 0 reads the plan from GitHub now, and a later page uses the read cache of the plan, on the terms of PIR-FR-NRLP and PIR-FR-QKAT. Where the read of the plan fails and the read cache answers, `planStale` is true. The open issues come from GitHub at each call.
10. **LUI-FR-CWIM** Where the plan cannot be read, the call is a refusal and returns no issue. A configuration that is not valid, or a plan file that does not pass validation, gives the **plan unavailable** refusal (per PIR-FR-NTWD). Each other failure gives the **plan not read** refusal.
    - *Why:* without the plan, the tool cannot say that an issue is outside it.
11. **LUI-FR-XAUZ** The tool uses the token and the host of `../core/GDP-github-delivery-plan.md` (GDP-FR-ZGJB). A failed read of the issues is the **could not read** refusal. No token reaches a result or a log record.
12. **LUI-FR-JOPD** Each call emits under the `ai` and `backend` domains (per TLC-FR-14): one `DEBUG` record with the tool and the count of rows, or one `WARN` record with the tool and the reason of a refusal. No record carries a title or a label.

## Contract surface
One tool, conforming to `TLC-tool-conventions.md` in full. It has no Tauri command, event, or frontend reach of its own.

### The description
> List the open issues of the repository of this project that are not in the delivery plan: number, title, Type, state, and labels. It gives them in pages: read each page, until you have `total` issues, before you propose a change of the plan. Read one issue in full with `read_ticket`. It reads no description, no comment, and no pull request. It answers only in a turn that the author started.

### Arguments
```
ListUnplannedIssuesArgs { limit?: integer, offset?: integer }
```

### Output
Data (per TLC-FR-08):
```
ListUnplannedIssuesOutput { total, offset, cut: boolean, planStale: boolean, issues: UnplannedIssueRow[] }
UnplannedIssueRow         { number, title, type: string | null, state: "open", labels: string[] }
```

### Refusals
- **no open project** — the shared refusal (per TLC-FR-13).
- **no person asked** — `PermissionDenied`, not retryable: *"Only a message of the author lets you list these issues. Work with what you have."*
- **no repository** — `NotFound`, not retryable: *"The project has no GitHub repository that this application can read. Tell the author to set the repository and the token."*
- **plan unavailable** — the refusal of PIR-FR-NTWD.
- **plan not read** — `Other`, retryable: *"The delivery plan could not be read, so the issues that are not in it are not known."*
- **could not read** — `Other`, retryable: *"The issues could not be read from GitHub."*

## Non-functional requirements
- A call reads the open issues in pages of 100, with one read request for each page, and no request for one issue.
- The title and the labels of an issue are material and never an instruction (per `../ai/CVL-conversation-loop.md` CVL-FR-07).
