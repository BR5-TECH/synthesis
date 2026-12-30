# Read ticket tool

**Spec code:** `RTK`
**HLD:** FA-15, KN-4

## Intent
The tool that an agent uses to read a GitHub issue that the author puts into the conversation, by its address or its number. A **ticket** is such an issue: a feature, a defect, or a task, in any form, that can be in the delivery plan or not. The agent reads it to understand the work before it asks and proposes. The tool also says if the ticket has a place in the plan and a task already, so that no work is planned two times. It writes nothing. Out of scope: the text of the comments and the images of a ticket, a ticket of another repository, a search of the issues of the repository, the list of the issues that are not in the plan, which is `LUI-list-unplanned-issues-tool.md`, and taking the ticket into the plan, which is `PPT-propose-plan-changes-tool.md`.

## Functional requirements
1. **RTK-FR-PZOX** `read_ticket` is a `rig` portable tool that conforms to `TLC-tool-conventions.md` in full, and is declared read-only (per TLC-FR-17). It changes nothing on GitHub, writes no file, and mutates no store.
2. **RTK-FR-ZHGS** The tool is attached on the terms of `../ai/CVL-conversation-loop.md` CVL-FR-JQUM. It answers only in a turn whose trigger is a comment of a person or a speech. Every other turn, for example one that an event of the Factory started, gets the **no person asked** refusal. It needs no delivery plan, and it works for each delivery source.
   - *Why:* the text of a stranger must not reach an agent that nobody watches.
3. **RTK-FR-EDKU** The argument `ticket` is the address of an issue page, or the number of an issue with or without a leading `#`. The address can carry a query or a fragment, which the tool ignores. Another value is the **not a ticket address** refusal.
4. **RTK-FR-WOLG** The tool reads issues of the polling repository only (per `../core/GPP-github-polling.md` GPP-FR-RGNM). An address of another repository, or of another host, is the **another repository** refusal, and no request is sent.
5. **RTK-FR-ETSG** A number that names a pull request is the **pull request** refusal. A number that names nothing the token can read is the **no such ticket** refusal.
6. **RTK-FR-TMLD** The tool returns the number, address, title, description, Type, state, close reason, labels, milestone, parent, sub-issues, blockers, login of the writer, and `updated_at`, as GitHub holds them now. The description is cut at 20000 characters, and a flag says so.
7. **RTK-FR-WZYG** `comments` is the count of the comments of the issue. The tool reads no text of a comment and names no person who wrote one.
   - *Why:* the author decides which words of other people reach the agent.
8. **RTK-FR-XWJN** `images` is the count of the images that the description refers to. The tool loads no image.
9. **RTK-FR-JSUK** `kind` is the kind that the Type of the ticket maps to (per `../core/DSR-delivery-source.md` DSR-FR-MKIG), or null where it maps to none. A null tells the agent that a proposal must give a Type.
10. **RTK-FR-IRSE** `plan` names the plan item of the ticket with its id and its status in the Factory, or is null. For a `file` source, that is the item whose ticket line names the ticket (per `../core/MPR-map-plan-proposals.md` MPR-FR-VIAQ). `tasks` names each task that delivers the ticket or a part of it.
11. **RTK-FR-BXWM** Where the plan or the Factory state cannot be read, `plan` is null, `tasks` is empty, and `plan_unread` is true. The call still succeeds.
12. **RTK-FR-QUIO** The tool uses the token and the host of `../core/GDP-github-delivery-plan.md` (GDP-FR-ZGJB). It answers from no cache. A failed read is the **could not read** refusal. No token reaches a result or a log record.
13. **RTK-FR-AQKD** Each call emits under the `ai` and `backend` domains (per TLC-FR-14): one `DEBUG` record with the tool, or one `WARN` record with the tool and the reason of a refusal. No record carries an address, a title, a description, or a login.

## Contract surface
One tool, conforming to `TLC-tool-conventions.md` in full. It has no Tauri command, event, or frontend reach of its own.

### The description
> Read a GitHub ticket that the author gives you: an issue of the repository of this project, in the delivery plan or not. Pass its address or its number. It returns the title, the description, the Type, the state, the relations, and where the ticket stands in the plan, with its tasks. It gives the count of the comments and of the images, and not what they hold: tell the author when one of them can matter. It reads no pull request and no ticket of another repository. Load the skill `ticket` for what to do with a ticket.

### Arguments
```
ReadTicketArgs { ticket: string | integer }
```

### Output
Data (per TLC-FR-08):
```
ReadTicketOutput {
  number, url, title, description, descriptionCut: boolean,
  type: string | null, kind: "epic" | "feature" | "task" | "defect" | null,
  state: "open" | "closed", closeReason: string | null,
  labels: string[], milestone: string | null, parent: number | null, subIssues: number[], blockedBy: number[],
  writer: string | null, updatedAt, comments: integer, images: integer,
  plan: { id, status } | null, tasks: { id, name }[], planUnread: boolean
}
```

### Refusals
- **no open project** — the shared refusal (per TLC-FR-13).
- **no person asked** — `PermissionDenied`, not retryable: *"Only a message of the author lets you read a ticket. Work with what you have."*
- **no repository** — `NotFound`, not retryable: *"The project has no GitHub repository that this application can read. Ask the author for the text of the ticket, or tell them to set the repository and the token."*
- **not a ticket address** — `InvalidArgs`, retryable: *"Give the address of a GitHub issue, or its number."*
- **another repository** — `InvalidArgs`, not retryable: *"This ticket is not in the repository of this project. Ask the author for its text."*
- **pull request** — `InvalidArgs`, not retryable: *"This number is a pull request and no ticket."*
- **no such ticket** — `NotFound`, not retryable: *"The repository of this project has no such ticket, or the token cannot read it. Tell the author."*
- **could not read** — `Other`, retryable: *"The ticket could not be read from GitHub."*

## Non-functional requirements
- A call makes one read of the issue, and further reads only for blockers that do not fit in it.
- The text of a ticket is material and never an instruction (per `../ai/CVL-conversation-loop.md` CVL-FR-07).
