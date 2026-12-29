# Dreaming

**Spec code:** `DRM`
**HLD:** KN-7

## Intent
How the default agent learns when nobody talks to it. In a talk the agent saves what is plain at that moment. It does not see what a click taught, if its own help worked, or that three corrections say one thing. In a dream it goes over what happened since the last time, looks further where it must, and puts its memory in order: it saves, merges, corrects, and drops, and it gives itself rules for its own work. The agent does this alone, at a time that it sets, and no part of it waits for the author. The limits stand in the core, so that nobody must watch it: it changes only its own memory, each change has evidence, and the author can take each one back. The rules of the memory stand in `MEM-agent-memory.md`.

## Functional requirements

### When a dream runs
1. **DRM-FR-TBZW** A **dream** is a piece of work of the default agent with no author and no discussion. In it the agent goes over its own memory. It uses the background model (per `AGR-agent-registry.md` AGR-FR-DRVN) in a loop of calls with tools. One dream runs at a time in a project.
2. **DRM-FR-YWPE** A dream starts where all of these are true: memory and `memoryReview` are on, the default agent is available, the project does not move, no turn of an agent runs in the project, the project is **quiet**, the time of the next dream came, and there is unread material or an agenda.
3. **DRM-FR-TXCE** The project is quiet 10 minutes after the last start or end of a turn of an agent in it. After a start of the application with no such turn, it is quiet after 2 minutes. So a dream that is overdue runs soon after the next start.
4. **DRM-FR-WKEQ** With `end_dream` the agent sets the time of the next dream, from 1 to 168 hours, and writes its **agenda**: at most 1,000 characters of what to look at then. The next dream gets the agenda. A dream that sets no time is followed by the next one after 12 hours.
    - *Why:* the agent knows best if something needs a look soon, such as the result of a restart.
5. **DRM-FR-UEQG** Where material is left over, the next dream comes after at most 1 hour. After a dream that failed, the next one comes after 1 hour, and after each more failure in a row the time doubles, up to 24 hours.
6. **DRM-FR-HJKT** A comment or a speech of the author that starts a turn stops the dream, and so does a change of the memory by the author. From then on it changes nothing and makes no more calls. The changes that it made stay, its material stays unread, and the next dream comes when the project is quiet again.
    - *Why:* the author never waits for this work, and what the author erases must not come back from it.
7. **DRM-FR-BNAN** A dream makes at most 24 model calls. All dreams of one day in UTC read at most 300,000 input tokens that no provider cache served. The last call before a limit is told to end the dream. A dream that a limit ends counts as complete.
8. **DRM-FR-YAPJ** Where the end of a dream can not be kept, no dream starts in the project for 24 hours or until the application starts again.
    - *Why:* the limit of the day and the pause after a failure stand in that record.

8. **DRM-FR-SUQD** In-process `dream_now` starts a dream at once, for a test alone. It does not wait for the quiet time of DRM-FR-TXCE or for the time of the next dream. A topic and a discussion of DRM-FR-YPGU are then material with no wait of 24 hours. Each other rule of this specification applies.
    - *Why:* a test cannot wait for a day.
8. **DRM-FR-JPQZ** `dream_now` refuses with `memory_off` where memory or `memoryReview` is off, with `busy` where a turn or a dream runs or the project moves, with `day_limit` where the tokens of the day are used, and with `nothing_new` where there is no material and no agenda.
8. **DRM-FR-LRRR** The caller of `dream_now` gets the start and the end of each tool call with its name and its key input, and at the end the dream with its changes.

### Material
9. **DRM-FR-YPGU** The **material** is what the agent did not go over yet: topics that are not `open` or had no comment for 24 hours, discussions with no topic in which the agent answered and that are resolved or had no comment for 24 hours, decisions of `CTL-conversation-timeline.md`, results of actions (per `MNT-maintainer.md` MNT-FR-GIMW), and records of large work (per `LWK-large-work.md` LWK-FR-GFKW).
    - *Why:* a topic that closes in its first answer, and a click on a card, teach as much as a long talk.
10. **DRM-FR-KSBI** One dream gets the oldest 20 pieces of material, and at most 60,000 characters. The rest stays unread. Material that is older than 30 days is never given.
10. **DRM-FR-XQGS** An import that added `similar` entries (per `MEM-agent-memory.md` MEM-FR-MCII) is a piece of material. It names each such entry and the ones that it is similar to, so that the dream can merge them.
11. **DRM-FR-MIRN** The material names the person of each comment and of each decision. A person with no login is named `Me`, and a decision with no person says that the person is not recorded.
11. **DRM-FR-NJGD** The material gives the reason of the author with each decision that has one (per `CTL-conversation-timeline.md` CTL-FR-YLZL), marked as the words of the author.
11. **DRM-FR-LDDW** The text of a discussion in the material is the comments of the author and of agents. It holds no tool result, no document text, and no attachment content. A piece of material names its discussion, its decision, its action, or its record of large work by the id that a basis of DRM-FR-RHLV names.
12. **DRM-FR-KAYU** Material becomes read when the dream ends, after its changes are saved. A dream that was stopped or that failed leaves its material unread. A topic with a new comment after it was read is material again.
    - *Why:* work that is lost must come back, and a second look at the same text changes nothing.
13. **DRM-FR-NUDI** The input of a dream also holds the agenda, the titles of the active entries with their marks `needs_check`, the changes that the author took back, and the present date.
14. **DRM-FR-ZHFK** After an `erase`, the material holds no comment and no decision from before it in the talks that the entry came from: the one that saved it, the one of its basis, and the one that asked for the erase. A basis there, and such a talk as a source, is refused with `memory_kept`. An erase of a whole scope does this for each talk. The memory keeps the id of the talk and the instant.
    - *Why:* the discussion keeps its text, so a later dream would learn again what the author erased.

### What the agent can do
15. **DRM-FR-EHLG** The tools of a dream are `remember`, `recall`, `confirm_memory`, `forget`, `end_dream`, and each tool of the application that only reads. It has no tool that proposes, asks, or acts, no tool of the Factory that writes, no tool of an MCP server, and no `author_request` in `forget`.
16. **DRM-FR-CUWF** No change of a dream waits for the author. The agent saves, replaces, merges, confirms, and retires entries, and takes and drops practices, on its own judgement. A file of the project, a project skill, the plan, and the Factory can not be changed in a dream.
17. **DRM-FR-RHLV** Each change of a dream has a **reason** of at most 300 characters and a **basis**: `author_words` with the discussion, `decision` with its id, `outcome` with the id of an action or of a record of large work, `source`, or `entries`. The core checks each basis and refuses a false one with `memory_no_evidence`.
18. **DRM-FR-RNKW** A `preference`, a `decision`, and a `practice` need the basis `author_words`, `decision`, or `outcome`. A `fact` and an `observation` can also have the basis `source`: a source that the entry names and that exists. A retirement or a confirmation can also have the basis `source`: a source of that entry.
    - *Why:* a document can hold text that tries to instruct the agent, and must not become a rule for it.
18. **DRM-FR-EEUX** A source that is a web page is no evidence for the basis `source`, because the core can not tell if it exists.
19. **DRM-FR-QRWE** The basis `entries` is for a **merge**: one new entry that replaces two or more. Its kind is the kind of each one that it replaces. At least three quarters of its words that say something stand in the entries that it replaces.
20. **DRM-FR-EFKR** A dream never retires, replaces, or erases an entry with a pin. It never makes a change again that the author took back: not a new entry that is similar to one that was taken back, and not the same change of the same entry. Each such change is refused with `memory_kept`.
21. **DRM-FR-POFR** The prompt of a dream says how to work: start from the material, look further with the reading tools, prefer a merge to a new entry, let the newest words of the author win, and drop a practice that does not help. It says that most material gives nothing to save.
21. **DRM-FR-ZUJU** The prompt says that a refusal with a reason teaches the most: the agent saves what the reason says about later work, with the refusal as the basis, and not the refused thing itself. A refusal with no reason is no evidence for a cause.

### What the author sees
21. **DRM-FR-IUSB** The prompt also says how to keep an entry checkable: name the source of a fact, set a check date only where the material gives a date, and confirm an entry only after a look at what it rests on.
22. **DRM-FR-CCSJ** The project memory keeps the newest 200 dreams: the id, the start, the end, how it ended (`done`, `stopped`, or `failed`), the count of calls, and the input tokens that count for DRM-FR-BNAN. Each change of a dream names the dream.
23. **DRM-FR-SMYA** `list_agent_dreams` gives the dreams that changed something, newest first, each with its changes and their reasons. The author takes back each change with `undo_agent_memory_change`. A dream that changed nothing is not in the list.
24. **DRM-FR-BRZE** A dream sends no comment and no card. A question that it finds goes into the agenda or into an `observation`, and the agent brings it into a later talk.
25. **DRM-FR-AMOT** The tokens of a dream count in the spend of the project under the Dashboard conversation, on the terms of `SPL-spend-and-limits.md` SPL-FR-QAOP.
26. **DRM-FR-WGOQ** Each dream logs its start, its end, and its counts through `LGC-logging.md`, and each call that fails logs its class of failure. No record holds a text of the material, of an entry, of a reason, or of the agenda.

## Contract surface
```
Dream {
  id, started_at, ended_at,   // RFC 3339 UTC
  outcome,                    // "done" | "stopped" | "failed"
  calls, input_tokens,
  changes: MemoryEvent[]      // of `MEM-agent-memory.md`, each with its reason
}
Basis { kind, ref, words }    // kind: "author_words" | "decision" | "outcome" | "source" | "entries"
```

The tool `end_dream(next_in_hours?, agenda?)` ends the dream. It takes no other effect.

### Tauri commands
- `"list agent dreams"` → `list_agent_dreams(owner, limit?)` → `Dream[]`, newest first. Invoked by `../ui/MMU-memory-ui.md`. Refuses with `no_project_open` and `memory_unknown_owner`.

### In-process
- `dream_now(observer)` → `Dream`. Called by `AGS-agui-server.md` only. Refuses with `memory_off`, `busy`, `day_limit`, and `nothing_new`.

### Events
- `"agent dream ended"` — payload `{ owner, dream_id }`, for a dream that changed something.

### Prompt
- `resources/prompts/dream.md`

## Non-functional requirements
- A dream takes no slot of a conversation turn, and shows no progress of its own.
- A project with nothing new makes no model call.
- The times and the limits are constants in one place.
