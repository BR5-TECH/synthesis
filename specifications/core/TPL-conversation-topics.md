# Conversation topics

**Spec code:** `TPL`
**HLD:** FA-14, KN-7

## Intent
The author has one conversation with the default agent for the full life of a project, and it moves from one subject to the next with no break. A **topic** is a label on a part of that stream. It is never a thread, and the author never makes, names, or closes one by hand. The agent names the topic with each answer, in a part of the answer that the author does not see. This module stores the topics, keeps what is still open, and gives the open topics to each turn, so that no decision that somebody expects is lost. A label is help and no gate: a missing or a wrong label never delays or refuses an answer. Out of scope: the threads on documents and tasks, which stay discussions of their own and carry the same labels, and the marks of the Dashboard (per `CTL-conversation-timeline.md`).

## Functional requirements
1. **TPL-FR-TQOE** A **topic** has an id, a title of at most 80 characters, its discussion, the instant of its first and of its last comment, a state, what it waits for, an outcome of one line, and the reasons for which the agent raised it again.
2. **TPL-FR-FOUI** The state is `open` while a decision is expected, `decided`, `no_decision` for a talk that needs none, or `dropped` where the author does not need the decision any more.
3. **TPL-FR-PIQL** An answer of the default agent carries at most one **topic tag**: `<topic>` around one JSON object with `id` or `title`, `state`, and optional `waits_for`, `outcome`, `raised_for`, `settles`, and `used`. The first tag of a body counts.
4. **TPL-FR-EUOU** Before a comment of an agent is stored, each topic tag is cut from its body, also a tag that cannot be read and a tag with no end. No stored body, no spoken part, no history of a turn, and no external agent receives the tag.
5. **TPL-FR-WSFI** The stored comment carries `topic_id`, the id of its topic. A tag with a known `id` labels the comment with that topic. A tag with a `title` alone takes the open topic of the same discussion with the same title, else it opens a new topic.
5. **TPL-FR-FQML** An element `<settles>` or `<used>` outside code whose content starts a JSON list or object is a field that the model wrote as a tag of its own. It is cut on the terms of TPL-FR-EUOU, and it sets and settles nothing. The live text does not show it (per `../ai/LVT-live-text.md` LVT-FR-CFLE).
6. **TPL-FR-MQGE** Only the answer of the default agent sets a label. A tag of another agent is cut and read by nobody.
7. **TPL-FR-WILW** An answer with no tag, or with a tag that is not valid, is stored and delivered as each other answer. It takes the topic of the last labelled comment of its discussion where that one is less than 4 hours old, and no topic otherwise. The turn is not repeated for it.
   - *Why:* the label helps the author later, and no author waits for a label now.
8. **TPL-FR-FACI** A comment of the author has the topic of the answer that follows it. This is derived on each read and is not stored.
9. **TPL-FR-APXU** The changes of the topics of a project are the append-only log `comments/topics.jsonl` of the repository machine store. The module folds it to the topics, and skips a line that it cannot read. The log is never committed.
10. **TPL-FR-IBZE** The state, the title, the wait, and the outcome of the newest tag replace those of the topic. A topic that is `decided` or `dropped` becomes `open` again where the agent labels a comment with it and the state `open`. A label from another discussion leaves the topic in its own discussion.
11. **TPL-FR-KSGE** A tag can carry `settles`: at most 5 entries with the `id` of another topic and its `outcome`. Each one that is `open` becomes `decided` with that outcome, because the author decided it in words. An entry with no outcome, or with an id of no open topic, changes nothing and does not make the tag invalid.
11. **TPL-FR-SFUZ** `used` holds the ids of the memory entries that the answer rests on, at most 10 (per `MEM-agent-memory.md` MEM-FR-DFCS). The stored comment carries them as `used_memory`. A value that is no list of ids counts as none.
11. **TPL-FR-OWUG** A decision of the author on a comment that has a topic settles that topic: it becomes `decided`, and its outcome is the words of the decision (per `CTL-conversation-timeline.md` CTL-FR-WDIJ). An answer to a question set settles the topic of its comment on the same terms.
12. **TPL-FR-TLWQ** A decision does not settle a topic while the same comment, or a later comment of the topic, holds another decision that waits.
13. **TPL-FR-QHKG** `drop_conversation_topic(topic_id)` moves an `open` topic to `dropped`. Only the author calls it. The standing question set of its discussion is removed with it, where the set belongs to the topic. A set belongs to the topic that it was recorded with, and where it has none, to the open topic with the newest comment of its discussion.
14. **TPL-FR-UYFW** `list_open_topics()` returns the `open` topics of the project with their discussion, the oldest first. A topic of a discussion that is resolved, or whose target is gone, is not returned.
15. **TPL-FR-PIBR** The input of a turn of the default agent has a `topics` section. In the Dashboard conversation it holds the open topics of the project, at most 20 and the newest first, and the last 8 topics that were settled in it. In another discussion it holds the topics of that discussion.
16. **TPL-FR-IHPI** Each entry of the section states the id, the title, the state, the place, what the topic waits for, the outcome, and each earlier reason for which it was raised.
17. **TPL-FR-ENQO** The agent raises an open topic where the work needs its decision or where the author returns to its subject. The answer then carries `raised_for` with one short reason. The prompt tells the agent not to raise a topic two times for one reason.
18. **TPL-FR-NCRT** The base prompt describes the topic tag in one short part, for the default agent alone. It tells the agent that a new day is no new topic, that another question is a new topic, that `settles` closes the other topics that the author decided, that `settles` and `used` are fields of the one object and no tags, that a talk that needs no decision has the state `no_decision`, and that the author must not read about labels.
19. **TPL-FR-HMRZ** Each change of a topic emits `"conversation topics changed"`.
20. **TPL-FR-POYV** A topic that leaves the state `open`, and a topic with no comment for 24 hours, is material of the next dream of the agent (per `DRM-dreaming.md` DRM-FR-YPGU).
21. **TPL-FR-ZJQX** Each operation logs its outcome and its counts through `LGC-logging.md`. A tag that cannot be read logs one `WARN` record with the kind of the fault. No record holds a title, a wait, an outcome, or a reason.
22. **TPL-FR-TAVS** Each operation refuses with `no_project_open` when no project is open, and logs the refusal.

## User stories
- As an author, I want my agent to know which decisions are still open, so that I do not lose one between two subjects.
- As an author, I want to change the subject with no ceremony, so that I talk as I talk with a colleague.
- As an author, I want the agent to bring an open question back when the work needs it, so that I decide at the moment when it matters.

## Contract surface
### Tauri commands
- `"list open topics"` → `list_open_topics()` → `Topic[]`. Invoked by `../ui/DSH-dashboard.md`.
- `"drop conversation topic (topic_id)"` → `drop_conversation_topic(topic_id)` → `Topic`. Errors `unknown_topic`, `topic_not_open`. Invoked by `../ui/DCC-decision-cards.md` and `../ui/DSH-dashboard.md`.

### In-process
- `take_topic_tag(body)` → `{ body, tag }`. Called by `CMS-comments-storage.md` on the write path of an agent comment.
- `settle_topic(topic_id, outcome)` → nothing. Called by `CTL-conversation-timeline.md`.
- `topics_for_turn(discussion_id)` → the text of the `topics` section. Called by `AGC-agent-conversations.md`.

### Events
- `"conversation topics changed"` — payload `{}`.

```
Topic {
  id,             // "tp-" and a random part
  title,          // at most 80 characters
  state,          // "open" | "decided" | "no_decision" | "dropped"
  discussion_id,
  place,          // null for the Dashboard conversation, else the words of the place, such as a file path
  started_at,     // RFC 3339 UTC, its first comment
  last_at,        // RFC 3339 UTC, its last comment
  first_comment_id,
  last_comment_id,
  waits_for,      // string | null
  outcome,        // string | null
  raised          // { at, reason }[]
}
```

Errors are typed: `no_project_open`, `unknown_topic`, `topic_not_open`.

## Non-functional requirements
- The label costs no model call of its own. It is a part of the answer that the turn writes anyway.
- An older build that does not know `topic_id` reads the comments with no error.
