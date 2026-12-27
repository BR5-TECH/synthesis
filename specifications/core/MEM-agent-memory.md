# Agent memory

**Spec code:** `MEM`
**HLD:** KN-7

## Intent
What an agent remembers. Each discussion is a thread of its own, so an agent that starts a turn in one thread knows nothing of the others. This module keeps what must outlive a thread: what the author prefers, what the author decided, and facts of the project that no document states. It also keeps a short record of recent work, so the agent can say what happened elsewhere. It learns how to work better from what happened, in the dreams of `DRM-dreaming.md`. Memory that is out of date does harm, so the module gives the same weight to removal as to storage. The author sees each entry and can change or erase it. Each memory belongs to one agent, and no agent reads or changes the memory of another one. The default agent (`AGR-agent-registry.md` AGR-FR-EVUC) is the one agent that has a memory. The module is built as **ports and adapters**: the rules stand in a core that knows no database, no path, and no model, because the store and the way to rank are expected to change often. Memory stays on the machine. Out of scope: a memory that a team shares, a sync between computers, and the memory of the agents of implementation runs.

## Functional requirements

### Ports and adapters
1. **MEM-FR-IVWY** `AgentMemory` is the one port through which the application uses memory. The tools of `../tools/MRT-memory-tools.md`, the turn assembly of `AGC-agent-conversations.md`, and the commands of this module call it, and call nothing below it.
2. **MEM-FR-XSQR** `MemoryStore` is the port that keeps entries, episodes, and events, and that **searches** them. No type of it names a database, a table, a file, a vector, or a score of one ranking method.
    - *Why:* search belongs to the store, so that a vector store, a graph store, or a remote store can replace it as a whole.
2. **MEM-FR-SKXA** `Evidence` is the port that says if the **basis** of a change holds: if a comment of the author in a discussion has these words, if the decision record has this id, or if an action with this id has a result.
4. **MEM-FR-LHNP** `SourceProbe` is the port that gives the present fingerprint of a source, or says that the source is gone.
5. **MEM-FR-BHBA** The adapters are selected in one place, at the start of the application. The core names no adapter.
6. **MEM-FR-EGJH** Each `MemoryStore` adapter passes one shared set of contract tests. The adapters of this build are `sqlite` and `in_memory`.
7. **MEM-FR-YAMG** With memory `off`, each use case of `AgentMemory` answers as an empty memory does, a write is refused with `memory_off`, and no store is opened. The author can still list, change, and erase the entries in the settings while `enabled` is off.

### Owner
49. **MEM-FR-OYKK** Each entry, episode, event, and review mark belongs to one **owner**. The owner is an agent identity (per `AGR-agent-registry.md` AGR-FR-KILA). It is never a nickname, and never the id of an agent in the registry.
50. **MEM-FR-WEAE** An `AgentMemory` is made for one owner. Each operation of `MemoryStore` carries the owner, and reads, changes, counts, and ranks the records of that owner alone. The two operations of MEM-FR-TGWK are the exception.
    - *Why:* a caller that can leave the owner out can mix two memories with no error.
51. **MEM-FR-WLAX** The id of a record of another owner is answered as an id that does not exist. A write never replaces a record of another owner.
52. **MEM-FR-TGWK** `owners()` gives the identities that have records in a store. `claim_default(owner)` gives the records of the default agent of that store to `owner`. A store marks which owner is the default agent.
53. **MEM-FR-XPRJ** When a store is opened, and its default agent is not the one of this installation, `claim_default` gives those records to the default agent of this installation, in one transaction. Records of each other owner stay as they are.
    - *Why:* a moved or a restored file comes from the default agent of another installation.
54. **MEM-FR-YXGU** An agent with no identity has no memory. Its turns get no memory section and no tool that reads or changes memory, and they leave no episode.

### Entries
8. **MEM-FR-FKIM** An entry has an id, a **scope**, a **kind**, a title, a body, a **status**, its sources, the id of the discussion that it came from, an optional end date, a pin, and the instants of its creation, last change, last confirmation, and last use.
9. **MEM-FR-ZSZR** The scope is `author` or `project`. An `author` entry is about the author and is used in each project of this machine. A `project` entry is used in its project only.
10. **MEM-FR-MWCW** The kind is `preference`, `decision`, `fact`, `practice`, or `observation`.
10. **MEM-FR-BEZT** A **practice** is a rule that the agent gives itself for its own work, such as to propose one option and not three. The agent follows it as it follows a preference. It rests on words of the author, on a decision, or on the result of an action.
10. **MEM-FR-TNXU** An **observation** is what happened in the work, such as a restart that did not help. It has the scope `project` alone, and is never an instruction. It ends 60 days after it was written or last confirmed. Only the application and a dream write one.
11. **MEM-FR-ONYW** A title has 1 to 120 characters, a body has 1 to 1000 characters, and an entry has at most 5 sources. A text outside its limit is refused with `memory_invalid`, and nothing is written.
12. **MEM-FR-PJXG** The status is `active`, `superseded`, or `retired`. Only an `active` entry is recalled.
13. **MEM-FR-ZSLS** A title or a body that looks like a credential is refused with `memory_secret`, and nothing is written. The refusal and the log do not repeat the text. An episode whose request or answer looks like a credential is not kept.

### Adding
14. **MEM-FR-BMZB** `remember` first searches the active entries of the same scope for entries that are similar. Where it finds one that the call does not name in `replaces` or in `keeps`, it writes nothing and answers `similar_exists` with those entries.
    - *Why:* two entries that say different things about one subject are worse than none, and only the agent can judge if they agree.
15. **MEM-FR-ROWS** A `remember` with `replaces` writes the new entry, and gives each named entry the status `superseded` with the id of the new one, in one transaction. An id that names no active entry of that scope is refused with `memory_not_found`, and nothing is written.
16. **MEM-FR-XSWB** A `remember` whose title and body equal those of an active entry of the scope writes no second entry. It sets the last confirmation of that entry and answers with it.
17. **MEM-FR-LMVB** `revise` changes the title, the body, the sources, or the end date of an active entry, sets its last change and last confirmation, and keeps its id.
18. **MEM-FR-ZZDG** A scope holds at most 500 active entries of one owner. A `remember` past that limit retires the entry with the oldest last use. An entry with a pin, a `preference`, and a `practice` are never retired this way. Where no entry can go, the call is refused with `memory_full`.

### Forgetting
19. **MEM-FR-RPDQ** `retire(id, reason)` gives an active entry the status `retired`. The reason is `outdated` or `wrong`.
20. **MEM-FR-RDYM** `erase(id)` removes an entry in any status at once and for good: its text, its place in each index, its vector, its text in the events, and the episodes about the same subject in the open project. A turn that erased an entry leaves no episode. The discussion keeps its own text. An event keeps only that an entry was erased, and when.
    - *Why:* an author who asks the application to forget something must be able to rely on it.
21. **MEM-FR-BVEE** `erase` of an entry also erases each entry that it superseded, because those hold earlier forms of the same text.
22. **MEM-FR-SMEV** An active entry whose end date is in the past becomes `retired` before the next recall, with no model call.
23. **MEM-FR-GGOB** An entry that is `superseded` or `retired` for 90 days is erased.
24. **MEM-FR-LLCU** `undo(event_id)` reverses one change of the last 90 days: it takes back an added entry and brings back the entries that it superseded, or gives a superseded, retired, or revised entry its earlier state. The pin and the last use stay as they are. The event is then marked `undone`, and the undo itself is no change that a list of events gives. It is refused with `undo_not_possible` where a later change touched the same entry, and for an `erase`.
24. **MEM-FR-YAFS** An entry that the author takes back with `undo` is kept as **taken back**: its title and its body, the newest 200 of each scope. They are never recalled, and only a dream reads them (per `DRM-dreaming.md` DRM-FR-EFKR). `erase` also removes each one about the same subject and the agenda of the next dream, which a stopped dream does not write again.
25. **MEM-FR-OJAL** An entry that the author retires is also kept as **taken back**. An undo of that retirement ends this. An entry that the agent retires is not taken back.

### Sources
25. **MEM-FR-NSWJ** A source is a specification or another project file by its path, an HLD feature by its id, a plan item by its id, or a discussion by its id. The store keeps the fingerprint that the source had when the entry was written or last confirmed.
26. **MEM-FR-JVIH** A recall compares the fingerprint of each source of an entry with its present one. An entry with a source that changed or is gone is recalled with the mark `needs_check`, and the mark names that source. An entry about the author keeps no source, because each project reads it and a source is of one project.
27. **MEM-FR-PIPK** `confirm(id)` sets the last confirmation of an active entry and takes the present fingerprint of its sources, so the mark goes. A source that is gone is removed from the entry.

### Recall
28. **MEM-FR-HHEY** `recall_for_turn(question)` returns the active `author` entries, first the ones with a pin and then the preferences, up to 4,000 characters, and at most 8 active `project` entries that match the question, up to 6,000 characters. An entry is given whole or not at all. Practices and observations have parts of their own.
28. **MEM-FR-KXZN** `recall_for_turn` also returns the active practices of both scopes, first the ones with a pin and then the newest, up to 2,000 characters, and at most 3 active observations that match the question.
28. **MEM-FR-HFNG** The question of a turn holds the comment, the subject of the discussion, the title and the wait of its current topic (per `TPL-conversation-topics.md`), and the last two comments of the author before it. The Dashboard conversation gives no subject. A turn that a speech registered gives the words that it has.
    - *Why:* a short comment such as "OK, do it" names nothing, and its subject stands in the words before it.
28. **MEM-FR-DUSQ** A `project` entry matches a question where its meaning is near, or where both hold two words that say something, or one such word. One word is enough where at most two entries hold it, or where no other word of the question is in an entry. An entry with no such match is not given to a turn. The tool `recall` also gives weaker matches, best first.
28. **MEM-FR-RTAC** Where `author` entries do not fit, the memory of the turn gives the count of the ones that were left out.
29. **MEM-FR-YULJ** A recall that fails gives an empty memory, and the turn continues. One `WARN` record names the failure.
30. **MEM-FR-PLMB** `recall(query, scope)` returns the best active entries and the best episodes for a query, at most 10 of each, with the discussion id of each one.
31. **MEM-FR-DFCS** An entry gets a new last use when a delivered answer names it (per `TPL-conversation-topics.md` TPL-FR-PIQL). A recall alone changes no last use.

### Episodes
32. **MEM-FR-HDVS** When a turn of an agent with a memory delivers a comment, the module stores one **episode**: the discussion, its topic where it has one, the subject, the agent, the instant, the first 300 characters of the comment that started the turn, and the spoken part of the answer. It makes no model call for this.
    - *Why:* each answer already has a spoken part of one or two sentences, which is a summary.
33. **MEM-FR-BMYZ** `recent_work(discussion_id)` returns the newest 8 episodes of the owner from other discussions of the project, at most 2 of one discussion. For another discussion than the Dashboard conversation, the limit for that conversation is 4.
33. **MEM-FR-HYEC** For the Dashboard conversation, `recent_work` also returns the newest 8 episodes of that same conversation which are older than the oldest comment that the history of the turn holds. So a talk that the history dropped is not lost.
34. **MEM-FR-LWOS** The store keeps the newest 2,000 episodes of one owner in a project. The deletion of a change or of a note erases the episodes of its discussions, of each owner, in the same steps.

### Learning
39. **MEM-FR-HXJH** The setting `memoryReview` controls the dreams of `DRM-dreaming.md`. It is on by default.
39. **MEM-FR-POCI** When an action of the Maintainer gets its result (per `MNT-maintainer.md` MNT-FR-GIMW), the application writes one observation: the signals, what the agent did, and how the run went on. It makes no model call. At most 100 observations are active, and the oldest one is retired first.
    - *Why:* the agent must know if its help worked, also where no dream runs.

### Who can change memory
40. **MEM-FR-GNEB** Only these change a memory: a turn of the owner that a comment of the author started, a turn of the owner that took a comment of the author while it ran, a dream of the owner that was not stopped, the observations of the application, and a command of the author. Each other write is refused with `memory_not_allowed`, such as in a turn of a sub-agent.
41. **MEM-FR-EZGH** An agent reads its own memory alone. A sub-agent has the memory of the agent that it runs as: it gets no memory section, and it can call `recall`. An external agent of `EXA-external-agent-connections.md` reads no memory.
42. **MEM-FR-HKGQ** Each change makes one event: its id, the instant, the change, the entry, the state before it, the cause (`agent`, `dream`, `application`, `author`, or `expired` for the end date of the entry), and the turn or the dream. A change emits `"agent memory changed"`.
42. **MEM-FR-AVKD** The event of a change of a dream also holds the reason and the basis of the change. `erase` removes the reason with the text of the entry. An event of an earlier build can have the cause `review`.
43. **MEM-FR-VXCR** Each operation logs its name, its scope, its outcome, and counts through `LGC-logging.md`. No record holds a title, a body, a query, or an episode.

### SQLite adapter
44. **MEM-FR-UGWD** The adapter keeps the `author` entries in `app_data_dir()/memory.sqlite`, and the `project` entries and the episodes in `memory.sqlite` in the repository store of `RMS-repository-machine-storage.md`. Both files have one schema.
45. **MEM-FR-RHGJ** A file with an earlier schema version is migrated in one transaction. A file with a later version, and a file that can not be read, is left as it is and makes memory unavailable. The adapter never deletes or replaces a file.
    - *Why:* the vector store of `EMB-embeddings-index.md` can be built again from its sources, and memory can not.
45. **MEM-FR-BKNM** The migration of a file whose records have no owner gives its entries, its events, its review marks, and the episodes of the default agent to the default agent. It removes the episodes of each other agent. Their discussions stay.
46. **MEM-FR-YZAK** The adapter ranks with a full-text index. While embeddings work for the project (per `EMB-embeddings-index.md` EMB-FR-WQGF), it also ranks with vectors of the entries, and fuses the two lists by Reciprocal Rank Fusion. A failure of the vector part gives the full-text result.
47. **MEM-FR-FANF** An erased text is not in the file after the erase: the adapter overwrites deleted content, and keeps no write-ahead log that holds it.
48. **MEM-FR-DXMS** A project move takes the project file (per `PMV-project-move.md` PMV-FR-OMFV). The project memory then belongs to the default agent of the destination (MEM-FR-XPRJ). The author file stays on its computer.

## Contract surface

### Ports

```
AgentMemory of one owner {            // driving port
  recall_for_turn(question)         -> { author: Recalled[], project: Recalled[], practices: Recalled[],
                                          observations: Recalled[], left_out }
  mark_used(ids)                    -> ()
  recall(query, scope?)             -> { entries: Recalled[], episodes: Episode[] }
  recent_work(discussion_id)        -> Episode[]
  remember(draft, writer)           -> Remembered | similar_exists
  revise(id, change, writer)        -> MemoryEntry
  retire(id, reason, writer)        -> MemoryEntry
  confirm(id, writer)               -> MemoryEntry
  erase(id, writer)                 -> ()
  undo(event_id)                    -> ()
  note_turn(episode)                -> ()
  observe(draft, basis)             -> MemoryEntry
  dreams(limit)                     -> Dream[]      // of `DRM-dreaming.md`
}

MemoryStore {                         // driven port
  apply(owner, changes)             // one transaction; writes the events too
  get(owner, id), list(owner, filter)
  search(owner, query, limit, match)  // best first; match: "any" | "sure"
  search_episodes(owner, query, limit), recent_episodes(owner, limit)
  mark_used(owner, ids, at)
  owners()                          // identity[]
  claim_default(owner)
}
Evidence       { holds(basis) -> bool }                          // driven port
SourceProbe    { fingerprint(source) -> string | gone }          // driven port
```

### Records

```
MemoryEntry {
  id, scope,                 // "author" | "project"
  kind,                      // "preference" | "decision" | "fact" | "practice" | "observation"
  title, body,
  status,                    // "active" | "superseded" | "retired"
  superseded_by,             // string | null
  sources: { kind, ref }[],  // kind: "file" | "hld_feature" | "plan_item" | "discussion"
  discussion_id,             // string | null
  expires_at,                // RFC 3339 UTC | null
  pinned,                    // bool
  created_at, updated_at, confirmed_at, used_at
}
Recalled    { entry: MemoryEntry, needs_check: { kind, ref, state }[] }  // state: "changed" | "gone"
Episode     { discussion_id, subject, agent, at, request, answer }
MemoryEvent { id, owner, scope, at, change, entry_id, title, cause, turn_id, dream_id, reason,
              kind, merged, undoable, undone }
              // change: "added" | "revised" | "superseded" | "retired" | "confirmed" | "erased"
MemorySettings { enabled, review }
```

### Tauri commands
Each `owner` is the identity of an agent with a memory. Another value is refused with `memory_unknown_owner`.

- `"list agent memory"` → `list_agent_memory(owner, scope, status?, query?)` → `Recalled[]`. Invoked by `../ui/MMU-memory-ui.md`.
- `"save agent memory entry"` → `save_agent_memory_entry(owner, scope, draft, id?)` → `MemoryEntry`. With an id, it revises that entry. Invoked by `../ui/MMU-memory-ui.md`.
- `"pin agent memory entry"` → `pin_agent_memory_entry(owner, scope, id, pinned)` → `MemoryEntry`. Invoked by `../ui/MMU-memory-ui.md`.
- `"retire agent memory entry"` → `retire_agent_memory_entry(owner, scope, id)` → `MemoryEntry`. Invoked by `../ui/MMU-memory-ui.md`.
- `"erase agent memory"` → `erase_agent_memory(owner, scope, id?)` → nothing. With no id, it erases the whole scope of that owner, and for `project` the episodes too. Invoked by `../ui/MMU-memory-ui.md`.
- `"list agent memory events"` → `list_agent_memory_events(owner, discussion_id)` → `MemoryEvent[]`. Invoked by `../ui/MMU-memory-ui.md`.
- `"undo agent memory change"` → `undo_agent_memory_change(owner, event_id)` → nothing. Invoked by `../ui/MMU-memory-ui.md`.
- `"load agent memory settings"` → `load_agent_memory_settings()` → `MemorySettings`. Invoked by `../ui/MMU-memory-ui.md`.
- `"save agent memory settings"` → `save_agent_memory_settings(settings)` → `MemorySettings`. Invoked by `../ui/MMU-memory-ui.md`.

A command on the `project` scope refuses with `no_project_open` when no project is open.

### Events
- `"agent memory changed"` — payload `{ owner, scope, discussion_id }`, where `discussion_id` is null for a change of the author in Settings.

Errors are typed: `memory_invalid`, `memory_secret`, `memory_not_found`, `memory_full`, `memory_not_allowed`, `memory_no_evidence`, `memory_kept`, `memory_off`, `memory_unavailable`, `memory_unknown_owner`, `undo_not_possible`, and `no_project_open`.

## Non-functional requirements
- A recall for a turn takes no time that the author sees, and it uses no network.
- One fixed set of conversations tests the recall: for each question, the entries that must come and the entries that must not. A change of the ranking runs it on each adapter.
- The rules of the core are tested against the `in_memory` adapter, with no file.
- A new store is one adapter and its registration. No other module changes.
