# Conversation timeline

**Spec code:** `CTL`
**HLD:** FA-11, FA-14

## Intent
The backend of the memory line of the Dashboard. An author who returns after a day or after a year asks "when did we decide that?", and must not scroll through a year of talk for the answer. This module keeps a **decision record**: one entry for each decision that the author made in the project, on whatever surface. It joins these entries with the topics (per `TPL-conversation-topics.md`) into one timeline of days, with one mark for each subject of a day. It also serves the conversation in parts, because the one conversation of a project never ends and must stay fast. The module records what the author decided, and it decides nothing. Out of scope: the actions of the agent (per `MNT-maintainer.md`), and the history of the plan items (per `FBR-factory-brief.md`).

## Functional requirements
1. **CTL-FR-YFYC** The **decision record** of a project is the append-only log `comments/decisions.jsonl` of the repository machine store. Each entry holds an id, the instant, the kind, the outcome, the subject with its name, the words of the decision, and, where they exist, the ids of the inbox item, the comment, the discussion, and the topic.
1. **CTL-FR-TTEN** An entry holds the **person** who decided, as an actor of `ACI-actor-identity.md`. The core reads it with `present_person()` when it writes the entry. An entry with no person is not recorded (per ACI-FR-HRKN), and this delays no decision.
2. **CTL-FR-JIAA** The kinds are `answer`, `go`, `start`, `approve`, `merge`, `send_back`, `restart`, `discard`, `edits`, `plan`, `queue`, `focus`, `follow_up`, `limit`, `resume`, `topic`, and `drift`. The answers to one question set of a discussion are one `answer` about the project. The creation of tasks is a `plan`.
3. **CTL-FR-XMCN** An entry is written after the operation of the author succeeded, from the desktop and from a remote client alike. An agent, the merge rule, an automatic start, and the Maintainer write no entry.
4. **CTL-FR-YXNG** One act of the author writes one entry. A Go writes one entry of the kind `go`, and none for the approvals, tasks, and starts that it caused. An acceptance of several edits of one document writes one entry with their count. An acceptance of recommendations of the inbox writes one entry for each item. A rejection of several rows of one plan proposal writes one entry with their count. One call of `decide_drift` (per `DRF-drift-checks.md` DRF-FR-OKNP) writes one entry of the kind `drift` about the project, and none for the edits of the HLD.
5. **CTL-FR-BIEO** The entry states what was done and not what was asked: the count of items that a Go approved and started, the count of edits that were accepted, and the counts of a `drift`: the differences, the changed places of the HLD, the work, and the kept ones. It holds no text of a difference. An act that changed nothing writes no entry.
6. **CTL-FR-WDIJ** The **words** of an entry are one line that the core makes from fixed texts, the name of the subject, and the answer, for example `You merged Card vault` or `You answered: 24 hours`. The answer is cut at 120 characters.
6. **CTL-FR-YLZL** An entry with the outcome `refused` holds the **reason** of the author where the author gave one: their own text, with no space around it, cut at 1,000 characters. The words of the entry do not repeat it. A text with no character is no reason, and an entry with another outcome holds none.
    - *Why:* the reason is what the default agent learns from, so it keeps the words of the author (per `DRM-dreaming.md` DRM-FR-NJGD).
7. **CTL-FR-LZIM** A failure to write an entry never fails or delays the decision. It logs one `WARN` record.
8. **CTL-FR-AXKT** An undo of a decision (per `PCP-prompt-change-proposals.md` PCP-FR-NTEQ), an undo of each answer of one `drift` (per `DRF-drift-checks.md` DRF-FR-KNXC), and an approval that is taken back, append one entry with the outcome `undone` that names the first one. The timeline and the conversation show neither of the two.
9. **CTL-FR-FCTC** The input of a decision names the discussion and the comment where the author decided, where there is one, and holds the reason of CTL-FR-YLZL. An entry with no discussion belongs to the surface that made it.
10. **CTL-FR-AOWA** An entry whose comment has a topic settles that topic on the terms of `TPL-conversation-topics.md` TPL-FR-OWUG.
11. **CTL-FR-XVQH** `load_conversation_timeline()` returns the days on which the Dashboard conversation has a comment or the decision record has an entry, the oldest first, each with its first comment and its marks in order of time.
12. **CTL-FR-WHEW** A **mark** stands for one group (CTL-FR-GRPW) on one day: each group with an entry on that day, and each topic that is open or has no entry, on the day of its last comment. The topics are those of the Dashboard conversation and the `decided` ones of other discussions.
12. **CTL-FR-GRPW** Each decision entry has a **group**, a key with a title, so that the decisions about one subject stand together. It is the first that exists of: the topic of the entry, the topic with the same title as its subject, and its work (CTL-FR-NUFE). It is derived on each read and is not stored.
12. **CTL-FR-NUFE** The **work** of an entry is the name of its item or of the task of its run. A feature with exactly one task in the plan is the same work as that task. The work of a file is its path. An entry about the project is a group of its own, titled by its words.
12. **CTL-FR-CYOA** The core reads the plan for CTL-FR-NUFE from this machine alone, and makes no request for it. Where it cannot read the plan, a feature is a group of its own.
12. **CTL-FR-MSRB** The kind of a mark is `open` on the day of the last comment of an open topic. Otherwise it is `decided` where the mark holds a decision or its topic is `decided`, and `talk` for each other one. A `dropped` topic is a `talk`, and its entry stands in no mark.
12. **CTL-FR-IXTQ** A mark holds the title of its group, the detail of a topic that is open or undecided, and its decisions in order of time. Its instant is the newest of its decisions and of the last comment of a topic that is open or has no decision. It names the newest comment of these, else the first one of its topic on that day.
13. **CTL-FR-AOVV** The first day of the timeline has the line `The project started`, but not where an older Dashboard conversation of the project stands on this machine. The line that opens the conversation (per `FDS-factory-discussions.md`) counts as no comment.
14. **CTL-FR-FJVM** An entry for a comment that no longer exists has no place to go to. A conversation older than the decision record has the marks of its days with no decision.
15. **CTL-FR-TXES** `read_discussion_page(discussion_id, before?, around?, limit)` returns at most `limit` comments of a discussion in order of time, with the count of the earlier and of the later ones. `before` gives the comments before one comment, `around` those near one comment, and neither gives the newest. `limit` is at most 200.
16. **CTL-FR-EMMK** `list_decisions(from, to)` returns the entries between two instants, each with its group (CTL-FR-GRPW), so that the conversation and the timeline show the same groups.
17. **CTL-FR-JQRS** A new entry emits `"conversation timeline changed"`. A change of a topic of the Dashboard conversation emits it too.
18. **CTL-FR-UKEF** Each operation logs its outcome, its duration, and its counts through `LGC-logging.md`. No record holds the words of an entry, a reason, a name, or a title.
19. **CTL-FR-BRKM** Each operation refuses with `no_project_open` when no project is open, and logs the refusal.

## User stories
- As an author, I want each decision that I made to have a place in time, so that I can go back to why it was made.
- As an author who also decides on other tabs, I want those decisions to be there too, so that the Dashboard tells the full story of the project.

## Contract surface
### Tauri commands
- `"load conversation timeline"` → `load_conversation_timeline()` → `TimelineDay[]`. Invoked by `../ui/TLN-dashboard-timeline.md`.
- `"read discussion page (discussion_id, before, around, limit)"` → `read_discussion_page(discussion_id, before?, around?, limit)` → `{ discussion, comments, earlier, later }`. Errors `unknown_discussion`, `unknown_comment`. Invoked by `../ui/DSH-dashboard.md`.
- `"list decisions (from, to)"` → `list_decisions(from, to?)` → `DecisionEntry[]`. Invoked by `../ui/DSH-dashboard.md`.

### In-process
- `record_author_decision(entry)` → nothing. Called by the operation of each kind of CTL-FR-JIAA.

### Events
- `"conversation timeline changed"` — payload `{}`.

```
DecisionEntry {
  id, at, kind, outcome,      // outcome: "done" | "refused" | "undone"
  subject,                    // { kind: "item" | "run" | "file" | "milestone" | "topic" | "project", ref, name }
  words,                      // CTL-FR-WDIJ
  reason?,                    // CTL-FR-YLZL
  by?,                        // Actor of `ACI-actor-identity.md` (CTL-FR-TTEN)
  inbox_id?, discussion_id?, comment_id?, topic_id?, undoes?,
  group                       // { key, title }, derived for `"list decisions (from, to)"` and never stored (CTL-FR-GRPW)
}

TimelineDay { date, first_comment_id, marks }   // date: local date of the machine; first_comment_id: null on a day with decisions alone
Mark {
  kind,                       // "decided" | "open" | "talk"
  title, detail, at,
  comment_id,                 // or null (CTL-FR-FJVM)
  entry_id, topic_id,         // the newest decision, and the topic; one of the two, or both
  decisions,                  // { entry_id, at, words, comment_id }[], the oldest first; empty for a topic alone
  discussion_id               // of a topic that was decided in another discussion
}
```

`refused` is the outcome of a decision against a proposal: a reject or a dismiss.

Errors are typed: `no_project_open`, `unknown_discussion`, `unknown_comment`.

## Non-functional requirements
- The record and the conversation stay on the machine, as each other discussion does.
- The timeline of a project with 5000 marks is ready with the Dashboard, with no separate wait.
