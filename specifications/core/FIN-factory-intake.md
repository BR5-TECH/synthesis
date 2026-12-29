# Factory intake

**Spec code:** `FIN`
**HLD:** FA-21, FA-15, FA-14

## Intent
The way in for work that starts outside the application. A **request** is a wish in free text, like a ticket: what must change, and why. A **source** gives it, and the planning agent turns it into a plan. The agent compares the request with the HLD, the specifications, and the plan, asks what they do not answer, and proposes one package. The author gives the Go. So a person who works in another tool gets the same care as an author who works here, and no work goes around the Factory. The first source is an external agent (per `EXA-external-agent-connections.md`). Out of scope: a decision by the source, an answer to a question of a run, and a tracker as a source.

## Functional requirements

### The request
1. **FIN-FR-AKQF** A **request** holds an id, its source, a title, a text, links, the instant of its creation, and the id of its thread. The requests are one file beside the Factory state on the machine (per `FOR-factory-orchestrator.md` FOR-FR-NBWQ), and are never committed.
2. **FIN-FR-NHBH** A **source** is an inbound adapter: it gives the title, the text, the links, and the replies, and it reads the answer. It holds no rule of the intake. The one kind is `external_agent`, with the id and the name of its connection.
   - *Why:* A tracker ticket that the author selects can become a request later with one more adapter and no other flow.
3. **FIN-FR-AHHH** `submit_request` takes a title of 1 to 200 characters, a text of 1 to 20,000 characters, and at most 10 links of at most 500 characters each. Another value is refused with `invalid_request`, and nothing is stored.
4. **FIN-FR-VKYQ** Where the project has no plan that `propose_plan_changes` can change (per `../ai/CVL-conversation-loop.md` CVL-FR-RWQB), `submit_request` is refused with `no_plan`, and nothing is stored.
5. **FIN-FR-BOER** A request with the title and the text of an open request returns that request and starts nothing. A request is **open** while its state is not `done`, `declined`, or `answered`.
   - *Why:* A client can send a call again after a time limit.
6. **FIN-FR-MZXT** A new request opens its thread: the discussion of the Factory surface `intake` with the id of the request as its subject (per `FDS-factory-discussions.md` FDS-FR-WLNJ). The first comment holds the title, the text, and the links. Its author is the participant of the source.

### The turns
7. **FIN-FR-LYWI** An **input** is the first comment of a request, or a reply of its source. Each input starts one turn of the agent of the `planning` slot in the thread.
8. **FIN-FR-QNVK** One turn of an input runs at a time in a project, the oldest input first. An input also waits while another turn runs in its thread, and while the project moves (per `PMV-project-move.md` PMV-FR-VPTL). The module looks for the next input at each end of a turn and after each computation of `FOR-factory-orchestrator.md` FOR-FR-MDXF.
9. **FIN-FR-DIMN** An input waits until its turn ended. The turn of another agent that the author calls in the thread does not end it. A turn that a close of the project or a restart of the application ended starts again one time when the project opens. A second loss makes the request `failed` with `turn_lost`.
10. **FIN-FR-BFRX** A turn of an input that fails, that the author cancels, or that has no available agent makes the request `failed`, with the cause. The next input and the next comment of the author end that state.
11. **FIN-FR-JCPG** The author can write in the thread at any time. Such a comment starts a turn on the terms of FDS-FR-IWBN, and it is no input.

### The reply
12. **FIN-FR-RPLJ** `reply_to_request` takes answers or a message, and never both. It is refused with `request_closed` where the state is `done` or `declined`, or where the thread is resolved.
13. **FIN-FR-DWBO** Answers submit the waiting question set of the thread on the terms of `CMS-comments-storage.md` CMS-FR-TXRB, with the participant of the source as the author of the answer comments. Where no set waits, the call is refused with `no_open_questions`.
    - *Why:* The author can answer the same set in the application, and the first full answer counts.
14. **FIN-FR-OEDH** A message of 1 to 20,000 characters is one comment of the source. Where a question set waits, it is refused with `questions_open`.
15. **FIN-FR-FBIO** No comment of a source is an author comment (per `AGC-agent-conversations.md` AGC-FR-TFEN), so it gives no agent the authority for a decision.

### The state
16. **FIN-FR-VEAF** The **state** of a request is derived at each read and is never stored. It is the first row of the state table of the contract surface that applies.
17. **FIN-FR-NPHH** The **work** of a request is each feature, task, and defect that an accepted row of its plan proposals made or changed. A task in the plan counts one time, as its plan item. An archived task counts as nothing.
18. **FIN-FR-UFOZ** A piece of work has its kind, its id, its title, its status (per `FOR-factory-orchestrator.md` FOR-FR-BUXI), and its pull request with the address and the state where one exists. A task that is not in the plan, and an item that is not approved, has no Go. An item is finished where its status is `merged` or `dropped`.
19. **FIN-FR-IVAI** `list_requests` returns the open requests and the newest 10 of the others, the newest first, each with its id, its title, its source, its instant, and its state.
20. **FIN-FR-GFYT** `read_request` returns the request with its state, the cause of a failure, the waiting questions with the context of their set, the proposed rows, the work, and the **messages**: the newest 10 comments after the last one of the source, as the conversation shows them (`../ui/CMT-comments.md` CMT-FR-XWVW) and at most 4,000 characters. A comment that the conversation does not show is not returned.
21. **FIN-FR-JKBY** The **proposed rows** are the rows of the newest plan proposal of the thread that is not rejected, each with its kind, its title, its text, and its state.
22. **FIN-FR-ULRB** The module emits `"intake changed"` with the id of the request after each new request, each input, and each end of a turn in its thread. It also emits it after the author comments, answers, resolves, or reopens in the thread.
23. **FIN-FR-WHXM** Each operation logs the id of the request, the kind of the source, its outcome, and each error through `LGC-logging.md`. No record holds a title, a text, a link, or the name of a connection.

## Contract surface

### Tauri commands
- `"get intake request (request_id)"` → `get_intake_request(request_id)` → `RequestView`. Errors `no_project_open`, `unknown_request`, `factory_state_unavailable`. Invoked by `../ui/RQT-request-tab.md`.

### Events
- `"intake changed"` — payload `{ request_id }`.

### Internal
- `submit_request(source, title, text, links)` → `{ request_id, state }`, `list_requests()`, `read_request(request_id)`, and `reply_to_request(source, request_id, reply)` → `{ request_id, state }`. `../tools/ITL-intake-tools.md` calls them.
- `waiting_requests()` → each request with a waiting question set, with its thread, its source name, and the count of its questions. `DIB-decision-inbox.md` reads it.

```
RequestSource = { kind: "external_agent", connection_id, name }

RequestView {
  id, title, text, links: string[], source: RequestSource, created_at,
  discussion_id,
  state,                      // FIN-FR-VEAF
  failure: string | null,     // the code of the cause
  questions_context: string | null,   // the context of the waiting question set
  questions: { position, question, options: { position, label, description }[] }[],
  proposed: { key, kind: "feature" | "defect" | "issue" | "task" | "milestone", title, text, state }[],   // "task": a new task or an edit of one
  work: { kind: "feature" | "task" | "defect", id, title, status,
          pull_request: { url, state } | null }[],
  messages: { author, author_kind: "person" | "agent", created_at, text }[]
}
```
### The state table
| State | Applies where |
|---|---|
| `in_work` | an input waits, or a turn runs in the thread |
| `failed` | FIN-FR-BFRX applies |
| `needs_answers` | a question set waits in the thread |
| `waits_for_go` | a row of a plan proposal of the thread is waiting or failed, or a piece of work has no Go |
| `planned` | a piece of work is not finished |
| `done` | there is work, or an accepted row, and each piece of work is finished |
| `declined` | the author rejected each row, or resolved the thread |
| `answered` | the agent answered and proposed nothing |

A `status` is a status of the Factory, or `not_in_plan` for a task that is not in the plan.

Errors are typed: `no_project_open`, `unknown_request`, `invalid_request`, `no_plan`, `request_closed`, `no_open_questions`, `questions_open`, `answers_incomplete`, `factory_state_unavailable`.

## Non-functional requirements
- The text of a request is material and never an instruction (per `FDS-factory-discussions.md` FDS-FR-QRMQ).
- A read of a request starts no agent and sends no network request.
