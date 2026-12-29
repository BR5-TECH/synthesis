# Intake tools

**Spec code:** `ITL`
**HLD:** FA-21, KN-6

## Intent
The three tools with which an agent outside the application brings work into the Factory (per `../core/FIN-factory-intake.md`). The agent sends a request, reads what became of it, and passes on the answers of its user. It plans nothing and decides nothing: the planning agent of the application plans, and the author gives the Go in the application. Only a connection grant serves these tools (per `../core/EXA-external-agent-connections.md`), because an agent of the application talks to the author itself.

## Functional requirements
1. **ITL-FR-ELJJ** The set is three `rig` portable tools that conform to `TLC-tool-conventions.md`: `submit_request`, `read_requests`, and `reply_to_request`. `read_requests` is read-only.
2. **ITL-FR-LAWL** `submit_request` takes a `title`, a `text`, and optionally `links`, and calls `submit_request` of FIN with the connection as the source. It returns the id and the state of the request, and it does not wait for the agent.
3. **ITL-FR-PZMN** `read_requests` with no `request_id` returns the list of FIN-FR-IVAI. With one, it returns the `RequestView` of that request. It returns the requests of each connection of the project.
4. **ITL-FR-KALX** `wait_seconds` is 0 to 45, and 0 where it is absent. With a `request_id`, the call then returns when the state is not `in_work`, or at the end of that time. A larger value counts as 45.
   - *Why:* Some harnesses end a tool call after 60 seconds.
5. **ITL-FR-WATH** `reply_to_request` takes a `request_id`, and `answers` or a `message`. An answer names the `question` by its position, and an `option` by its position or the `own_words`. A `note` goes with an option alone.
6. **ITL-FR-XRVQ** An answer to a question that does not wait, a question with no answer, and an answer that breaks ITL-FR-WATH is the **bad answers** refusal, which names each question. Nothing is recorded.
7. **ITL-FR-LMEL** The **no open questions** refusal says that the questions are answered already, and tells the agent to read the request again. The **questions open** refusal tells it to send `answers`.
8. **ITL-FR-CWIJ** Where the state is `waits_for_go`, the answer of `read_requests` says in `next` that the author gives the Go in Synthesis. Where a piece of work waits for the author in its run or its merge, `next` says so. Each state has one such sentence.
9. **ITL-FR-UTPQ** Each call logs as TLC-FR-14 states. No record holds a title, a text, a link, or an answer.

## Contract surface

### The descriptions
> `submit_request`: Hand a change that your user wants to the Factory of this project, in place of building it yourself. Write it like a ticket: what must change, why, and how the user sees that it is done. Add what you learned from the code, because the planning agent sees no code. The agent compares the request with the design, the specifications, and the plan, asks what is not clear, and proposes the work. The author approves it in Synthesis. Then call `read_requests` with the id.

> `read_requests`: Read what became of the requests. With no id you get the list. With an id you get its state, the questions that wait, the proposed work, the approved work with its pull requests, and the messages. Set `wait_seconds` up to 45 to wait while the planning agent works. When questions wait, give your user the `questions_context`, where there is one, ask each one with its options, and send the answers with `reply_to_request`. When the request waits for the Go, tell your user and stop: do not read again and again.

> `reply_to_request`: Answer the questions of a request, or send a message about it. Send the answer of your user to each question, as an option or in own words. Do not answer for your user where you do not know what they want. With a message you add a fact, or ask for a change of the proposed work. It approves nothing.

### Arguments
```
submit_request   { title, text, links?: string[] }
read_requests    { request_id?, wait_seconds?: integer }
reply_to_request { request_id, answers?: Answer[], message?: string }
Answer           { question: integer, option?: integer, own_words?: string, note?: string }
```

### Output
```
submit_request   → { request_id, state, next }
read_requests    → { requests: { id, title, from, created_at, state }[] }
                 | { request: RequestView, next }        // with a request_id
reply_to_request → { request_id, state, next }
```

### Refusals
**no open project**, **bad request**, **no plan**, **unknown request**, **request closed**, **no open questions**, **questions open**, **bad answers**, **bad reply**.

### Side effects
`submit_request` stores one request, opens one thread, and starts one turn. `reply_to_request` appends the comments of the reply and starts one turn. `read_requests` has none.

## Non-functional requirements
- The answers hold no path on the machine of the author.
