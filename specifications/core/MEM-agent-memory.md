# Agent memory

**Spec code:** `MEM`
**HLD:** KN-7

## Intent
What an agent remembers. Each discussion is a thread of its own, so an agent that starts a turn in one thread knows nothing of the others. This module keeps what must outlive a thread: what the author prefers, what the author decided, and facts of the project that no document states. It also keeps a short record of recent work, so the agent can say what happened elsewhere. It learns how to work better from what happened, in the dreams of `DRM-dreaming.md`. Memory that is out of date does harm, so the module gives the same weight to removal as to storage. The author sees each entry and can change or erase it. The memory is not anonymous: an entry names the people that it rests on, who wrote it, and who checked it. Its structure agrees with the Open Knowledge Format, so `OKF-okf-exchange.md` can write it to a file and read it back. Each memory belongs to one agent, and no agent reads or changes the memory of another one. The default agent (`AGR-agent-registry.md` AGR-FR-EVUC) is the one agent that has a memory. The module is built as **ports and adapters**: the rules stand in a core that knows no database, no path, and no model, because the store and the way to rank are expected to change often. Memory stays on the machine. Out of scope: a memory that a team shares, an automatic sync between computers, and the memory of the agents of implementation runs.

## Functional requirements

### Ports and adapters
1. **MEM-FR-IVWY** `AgentMemory` is the one port through which the application uses memory. The tools of `../tools/MRT-memory-tools.md`, the turn assembly of `AGC-agent-conversations.md`, `OKF-okf-exchange.md`, and the commands of this module call it, and call nothing below it.
2. **MEM-FR-XSQR** `MemoryStore` is the port that keeps entries, episodes, and events, and that **searches** them. No type of it names a database, a table, a file, a vector, or a score of one ranking method.
    - *Why:* search belongs to the store, so that a vector store, a graph store, or a remote store can replace it as a whole.
2. **MEM-FR-SKXA** `Evidence` is the port that says if the **basis** of a change holds: if a comment of the author in a discussion has these words, if the decision record has this id, or if an action with this id has a result. It also gives the person who said or decided it, the comment, and the instant.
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
8. **MEM-FR-FKIM** An entry has an id, a **scope**, a **kind**, a title, a body, a **status**, tags, sources, the id of its discussion, an optional end date and check date, a pin, its **people**, its **writer**, its **checks**, and the instants of its creation, last change, and last use.
9. **MEM-FR-ZSZR** The scope is `author` or `project`. An `author` entry is about the author and is used in each project of this machine. A `project` entry is used in its project only.
10. **MEM-FR-MWCW** The kind is `preference`, `decision`, `fact`, `practice`, or `observation`.
10. **MEM-FR-BEZT** A **practice** is a rule that the agent gives itself for its own work, such as to propose one option and not three. The agent follows it as it follows a preference. It rests on words of the author, on a decision, or on the result of an action.
10. **MEM-FR-TNXU** An **observation** is what happened in the work, such as a restart that did not help. It has the scope `project` alone, and is never an instruction. It ends 60 days after it was written or last confirmed. Only the application and a dream write one.
11. **MEM-FR-ONYW** A title has 1 to 120 characters, a body has 1 to 1000 characters, and an entry has at most 5 sources and 5 tags of 1 to 40 characters. A text outside its limit is refused with `memory_invalid`, and nothing is written.
12. **MEM-FR-PJXG** The status is `active`, `superseded`, or `retired`. Only an `active` entry is recalled.
13. **MEM-FR-ZSLS** A title or a body that looks like a credential is refused with `memory_secret`, and nothing is written. The refusal and the log do not repeat the text. An episode whose request or answer looks like a credential is not kept.

### People, writer, and checks
13. **MEM-FR-VPLM** The **people** of an entry are the persons whose words or decision it rests on. Each one is an actor of `ACI-actor-identity.md` with the id of the comment or of the decision and its instant.
13. **MEM-FR-WSUU** In a turn, a `remember` that names a basis takes the person of that basis. One with no basis takes the person of each comment of the author that the turn received. A `fact` with no basis has no people.
    - *Why:* the person who asked a question did not say what a document answers.
13. **MEM-FR-NRTW** In a turn, a `remember` with no basis that replaces an entry with other people than the ones of the turn is refused with `memory_no_evidence`, except a `fact`. The basis is then the words that change it, or `entries` where the new entry rests on what the replaced ones rest on.
    - *Why:* the agent can correct a decision of one person while it talks with another one.
13. **MEM-FR-HCLY** The basis `author_words` names the person whose comment held the words first, with the newest comment of that person that holds them.
    - *Why:* a later comment can quote them.
13. **MEM-FR-NEAS** In a dream, the people are the ones of the basis. A merge keeps the people of each entry that it replaces, each one time.
13. **MEM-FR-DIZR** The **writer** of an entry is the actor that gave it its present title, body, and kind, with the instant. A change of another part changes neither. For an agent, the actor holds the model that made the call.
13. **MEM-FR-KEQC** A **check** is an actor and an instant: this actor compared the entry with what it rests on and found it true. An entry keeps the newest check of each actor. A new entry of an agent, of a dream, or of the application has none.
13. **MEM-FR-UNID** An entry that a person writes or changes in the settings has that person as its writer and as a check. A person also adds a check with `confirm_agent_memory_entry`, and nowhere else. Where `present_person()` gives nobody, that command is refused with `memory_unknown_person`.
13. **MEM-FR-YEJF** A decision or a comment of a person adds no check.
    - *Why:* the person did not read the text that the agent wrote about it.
13. **MEM-FR-LLOI** The **trust** of an entry is `person` where a person made a check, else `agent` where another actor made one, else `none`. Only a check at or after the instant of the writer counts. A check of a claimed actor (per ACI-FR-SYSQ) never counts.
    - *Why:* a check of an earlier text says nothing about the present one.
13. **MEM-FR-LXRF** The **last confirmation** of an entry is the instant of its newest check that counts, or the instant of its writer where there is none.
13. **MEM-FR-WZXS** The **check date** of an entry says when somebody must look at it again. From that instant a recall gives the entry the mark `needs_check`. The entry stays active.

### Adding
14. **MEM-FR-BMZB** `remember` first searches the active entries of the same scope for entries that are similar. Where it finds one that the call does not name in `replaces` or in `keeps`, it writes nothing and answers `similar_exists` with those entries.
    - *Why:* two entries that say different things about one subject are worse than none, and only the agent can judge if they agree.
15. **MEM-FR-ROWS** A `remember` with `replaces` writes the new entry, and gives each named entry the status `superseded` with the id of the new one, in one transaction. An id that names no active entry of that scope is refused with `memory_not_found`, and nothing is written.
16. **MEM-FR-XSWB** A `remember` whose title and body equal those of an active entry of the scope writes no second entry. It adds a check of the writer and the people of the call to that entry, and answers with it.
17. **MEM-FR-LMVB** `revise` changes the title, the body, the tags, the sources, the end date, or the check date of an active entry, sets its last change, and keeps its id.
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
25. **MEM-FR-NSWJ** A source is a specification or another project file by its path, an HLD feature by its id, a plan item by its id, a discussion by its id, or a web page by its absolute `http` or `https` address. The store keeps the fingerprint that the source had when the entry was written or last confirmed.
26. **MEM-FR-JVIH** A recall compares the fingerprint of each source of an entry with its present one. An entry with a source that changed or is gone is recalled with the mark `needs_check`, and the mark names that source. An entry about the author keeps no source, because each project reads it and a source is of one project.
26. **MEM-FR-ZHQI** The address of a web page has at most 2,000 characters and holds no user name and no password. The module makes no request to it. So its state is not known, and it causes no mark.
27. **MEM-FR-PIPK** `confirm(id, check_date?)` adds a check to an active entry, takes the present fingerprint of its sources, and sets the check date to the given one or removes it. So the mark goes. A source that is gone is removed from the entry.

### Recall
28. **MEM-FR-HHEY** `recall_for_turn(question)` returns the active `author` entries, first the ones with a pin and then the preferences, up to 4,000 characters, and at most 8 active `project` entries that match the question, up to 6,000 characters. An entry is given whole or not at all. Practices and observations have parts of their own.
28. **MEM-FR-KXZN** `recall_for_turn` also returns the active practices of both scopes, first the ones with a pin and then the newest, up to 2,000 characters, and at most 3 active observations that match the question.
28. **MEM-FR-HFNG** The question of a turn holds the comment, the subject of the discussion, the title and the wait of its current topic (per `TPL-conversation-topics.md`), and the last two comments of the author before it. The Dashboard conversation gives no subject. A turn that a speech registered gives the words that it has.
    - *Why:* a short comment such as "OK, do it" names nothing, and its subject stands in the words before it.
28. **MEM-FR-DUSQ** A `project` entry matches a question where its meaning is near, or where both hold two words that say something, or one such word. One word is enough where at most two entries hold it, or where no other word of the question is in an entry. An entry with no such match is not given to a turn. The tool `recall` also gives weaker matches, best first.
28. **MEM-FR-RTAC** Where `author` entries do not fit, the memory of the turn gives the count of the ones that were left out.
28. **MEM-FR-WQTF** Each recalled entry comes with its people, its writer, its trust, and its checks, so that the agent can say who decided something and when.
29. **MEM-FR-YULJ** A recall that fails gives an empty memory, and the turn continues. One `WARN` record names the failure.
30. **MEM-FR-PLMB** `recall(query, scope)` returns the best active entries and the best episodes for a query, at most 10 of each, with the discussion id of each one.
31. **MEM-FR-DFCS** An entry gets a new last use when a delivered answer names it (per `TPL-conversation-topics.md` TPL-FR-PIQL). A recall alone changes no last use.

### Episodes
32. **MEM-FR-HDVS** When a turn of an agent with a memory delivers a comment, the module stores one **episode**: the discussion, its topic where it has one, the subject, the agent, the instant, the first 300 characters of the comment that started the turn, and the spoken part of the answer. It makes no model call for this.
    - *Why:* each answer already has a spoken part of one or two sentences, which is a summary.
33. **MEM-FR-BMYZ** `recent_work(discussion_id)` returns the newest 8 episodes of the owner from other discussions of the project, at most 2 of one discussion. For another discussion than the Dashboard conversation, the limit for that conversation is 4.
33. **MEM-FR-HYEC** For the Dashboard conversation, `recent_work` also returns the newest 8 episodes of that same conversation which are older than the oldest comment that the history of the turn holds. So a talk that the history dropped is not lost.
34. **MEM-FR-LWOS** The store keeps the newest 2,000 episodes of one owner in a project. The deletion of a task or of a note erases the episodes of its discussions, of each owner, in the same steps.

### Learning
39. **MEM-FR-HXJH** The setting `memoryReview` controls the dreams of `DRM-dreaming.md`. It is on by default.
39. **MEM-FR-POCI** When an action of the Maintainer gets its result (per `MNT-maintainer.md` MNT-FR-GIMW), the application writes one observation: the signals, what the agent did, and how the run went on. It makes no model call. At most 100 observations are active, and the oldest one is retired first.
    - *Why:* the agent must know if its help worked, also where no dream runs.

### Import
39. **MEM-FR-ZVCV** `import(scope, entries, selected)` adds entries of a file in one transaction. `check_import(scope, entries)` gives the same outcome for each entry and changes nothing. Only a person can import. A selected entry whose outcome is no longer the one that the person saw is left out.
39. **MEM-FR-GPIU** The outcome is `unchanged` where an active entry has the same id or the same title and body and the text is equal. It is `newer` where an active entry has the same id, another text, and an earlier writer instant, and `older` where that instant is not earlier.
39. **MEM-FR-MCII** Each other entry is `new`, or `similar` where an active entry is about the same subject. Both are added. A `newer` entry replaces the text, the people, the writer, the checks, and the tags of the present one, and leaves its pin.
39. **MEM-FR-OLNR** An entry is `skipped` with its reason: a limit of MEM-FR-ONYW, a credential, an `observation` for the scope `author`, no place left in the scope, or an id whose entry here is not active. An import retires no entry to make place.
39. **MEM-FR-RNVR** Each actor of an imported entry is claimed (per ACI-FR-SYSQ). The entry also keeps the person who imported it, the instant, and the id of the import.
39. **MEM-FR-ZFNQ** An imported entry loses the id of a discussion that is not in this project, also as a source. An imported entry about the author keeps no source.
39. **MEM-FR-IQFF** `undo_import(import_id)` reverses each change of one import that no later change and no confirmation touched, and answers with the count of the ones that stay. It keeps no entry as taken back.
    - *Why:* one import can hold more entries than the list of MEM-FR-YAFS.

### Who can change memory
40. **MEM-FR-GNEB** Only these change a memory: a turn of the owner that a comment of the author started, a turn of the owner that took a comment of the author while it ran, a dream of the owner that was not stopped, the observations of the application, and a command of the author. Each other write is refused with `memory_not_allowed`, such as in a turn of a sub-agent.
41. **MEM-FR-EZGH** An agent reads its own memory alone. A sub-agent has the memory of the agent that it runs as: it gets no memory section, and it can call `recall`. An external agent of `EXA-external-agent-connections.md` reads no memory.
42. **MEM-FR-HKGQ** Each change makes one event: its id, the instant, the change, the entry, the state before it, its actor, the cause (`agent`, `dream`, `application`, `author`, `import`, or `expired` for the end date of the entry), and the turn, the dream, or the import. A change emits `"agent memory changed"`.
42. **MEM-FR-AVKD** The event of a change of a dream also holds the reason and the basis of the change. `erase` removes the reason with the text of the entry. An event of an earlier build can have the cause `review`.
43. **MEM-FR-VXCR** Each operation logs its name, its scope, its outcome, and counts through `LGC-logging.md`. No record holds a title, a body, a query, or an episode.

### SQLite adapter
44. **MEM-FR-UGWD** The adapter keeps the `author` entries in `app_data_dir()/memory.sqlite`, and the `project` entries and the episodes in `memory.sqlite` in the repository store of `RMS-repository-machine-storage.md`. Both files have one schema.
45. **MEM-FR-RHGJ** A file with an earlier schema version is migrated in one transaction. A file with a later version, and a file that can not be read, is left as it is and makes memory unavailable. The adapter never deletes or replaces a file.
    - *Why:* the vector store of `EMB-embeddings-index.md` can be built again from its sources, and memory can not.
45. **MEM-FR-BKNM** The migration of a file whose records have no owner gives its entries, its events, its review marks, and the episodes of the default agent to the default agent. It removes the episodes of each other agent. Their discussions stay.
45. **MEM-FR-SQGB** The migration of a file with no writers gives each entry the actor of the event that last wrote it. An event of the author gives a writer that is not recorded. A confirmation after the last writing becomes a check of the owner. The people of each such entry are not recorded.
45. **MEM-FR-YNEV** An event of an earlier build has no actor, and its earlier state has no people, no writer, and no checks. It can still be undone.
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
  confirm(id, check_date?, writer)  -> MemoryEntry
  check_import(scope, entries)      -> Outcome[]
  import(scope, entries, selected, person) -> { import_id, added, updated, left_out }
  undo_import(import_id)            -> { undone, stayed }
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
Evidence       { said(basis) -> { person, at, discussion_id, comment_id } | none }                          // driven port
SourceProbe    { fingerprint(source) -> string | gone }          // driven port
```

### Records

```
MemoryEntry {
  id, scope,                 // "author" | "project"
  kind,                      // "preference" | "decision" | "fact" | "practice" | "observation"
  title, body,
  tags,                      // string[]
  status,                    // "active" | "superseded" | "retired"
  superseded_by,             // string | null
  sources: { kind, ref }[],  // kind: "file" | "hld_feature" | "plan_item" | "discussion" | "url"
  discussion_id,             // string | null
  expires_at,                // RFC 3339 UTC | null
  check_at,                  // RFC 3339 UTC | null: the check date
  pinned,                    // bool
  people: { actor, at, comment_id?, decision_id? }[],
  writer: { actor, at },     // actor: Actor of `ACI-actor-identity.md` | null
  checks: { actor, at }[],
  imported,                  // { by, at, import_id } | null
  created_at, updated_at, confirmed_at, used_at   // confirmed_at: MEM-FR-LXRF
}
Outcome     { id, outcome, reason? }   // "new" | "similar" | "newer" | "older" | "unchanged" | "skipped"
Recalled    { entry: MemoryEntry, trust, checked, needs_check: { kind, ref, state }[], check_due }
              // trust: "person" | "agent" | "none"; checked: the check that gives the trust | null; state: "changed" | "gone"; check_due: bool
Episode     { discussion_id, subject, agent, at, request, answer }
MemoryEvent { id, owner, scope, at, change, entry_id, title, actor, cause, turn_id, dream_id, import_id, reason,
              kind, merged, undoable, undone }
              // change: "added" | "revised" | "superseded" | "retired" | "confirmed" | "erased"
MemorySettings { enabled, review }
```

### Tauri commands
Each `owner` is the identity of an agent with a memory. Another value is refused with `memory_unknown_owner`.

- `"list agent memory"` → `list_agent_memory(owner, scope, status?, query?)` → `Recalled[]`. Invoked by `../ui/MMU-memory-ui.md`.
- `"save agent memory entry"` → `save_agent_memory_entry(owner, scope, draft, id?)` → `MemoryEntry`. With an id, it revises that entry. Invoked by `../ui/MMU-memory-ui.md`.
- `"pin agent memory entry"` → `pin_agent_memory_entry(owner, scope, id, pinned)` → `MemoryEntry`. Invoked by `../ui/MMU-memory-ui.md`.
- `"confirm agent memory entry"` → `confirm_agent_memory_entry(owner, scope, id)` → `MemoryEntry`. Invoked by `../ui/MMU-memory-ui.md`.
- `"retire agent memory entry"` → `retire_agent_memory_entry(owner, scope, id)` → `MemoryEntry`. Invoked by `../ui/MMU-memory-ui.md`.
- `"erase agent memory"` → `erase_agent_memory(owner, scope, id?)` → nothing. With no id, it erases the whole scope of that owner, and for `project` the episodes too. Invoked by `../ui/MMU-memory-ui.md`.
- `"list agent memory events"` → `list_agent_memory_events(owner, discussion_id)` → `MemoryEvent[]`. Invoked by `../ui/MMU-memory-ui.md`.
- `"undo agent memory change"` → `undo_agent_memory_change(owner, event_id)` → nothing. Invoked by `../ui/MMU-memory-ui.md`.
- `"load agent memory settings"` → `load_agent_memory_settings()` → `MemorySettings`. Invoked by `../ui/MMU-memory-ui.md`.
- `"save agent memory settings"` → `save_agent_memory_settings(settings)` → `MemorySettings`. Invoked by `../ui/MMU-memory-ui.md`.

A command on the `project` scope refuses with `no_project_open` when no project is open.

### Events
- `"agent memory changed"` — payload `{ owner, scope, discussion_id }`, where `discussion_id` is null for a change of the author in Settings.

Errors are typed: `memory_invalid`, `memory_secret`, `memory_not_found`, `memory_full`, `memory_not_allowed`, `memory_no_evidence`, `memory_kept`, `memory_off`, `memory_unavailable`, `memory_unknown_owner`, `memory_unknown_person`, `undo_not_possible`, and `no_project_open`.

## Non-functional requirements
- A recall for a turn takes no time that the author sees, and it uses no network.
- One fixed set of conversations tests the recall: for each question, the entries that must come and the entries that must not. A change of the ranking runs it on each adapter.
- The rules of the core are tested against the `in_memory` adapter, with no file.
- A new store is one adapter and its registration. No other module changes.
