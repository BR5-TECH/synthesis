# Synthesis conflicts

**Spec code:** `CFR`
**HLD:** DR-1, DR-8

## Intent
Joins the `synthesis` branch of several computers, and keeps each question that only a person can answer. Two people often change the same thing while one of them is offline. The application joins each change that fits, and no conflict stops the sync. Where two versions of one piece exist, the shared version stays in use for everybody, and the other one waits on the computer that shared later. A person decides in the conflict panel (`../ui/CFP-conflict-panel.md`). Each path that the branch can hold has a join here, so no data ends in a state that needs Git. Out of scope: conflicts on a code branch, a plan that lives on GitHub, and the push itself (`SBY-synthesis-branch-sync.md`).

## Functional requirements

### The join
1. **CFR-FR-KNCM** The join compares the three sides **before** (the common commit), **here** (this computer), and **there** (the remote) by **units**: the plan file, a task by its id, a note by its id, an agent by its id, `project.toml`, `library.toml`, the HLD store, and each other file by its path. It builds the joined tree itself and uses no text merge of Git.
2. **CFR-FR-MXDS** A unit consists of **pieces**: the smallest parts that have one value for a person. A piece that one side changed takes the value of that side. A piece that both sides changed to one value takes it.
3. **CFR-FR-FLBQ** A piece that both sides changed to different values is a **conflict**. The joined commit takes the value of the remote, and the value of this computer is kept as **waiting**. The join then ends as each other join does, and the push runs.
   - *Why:* the remote version is already in use by the team, so nobody but the person who shared later is asked.
4. **CFR-FR-GUGD** The application never picks the waiting version, never drops it, and never writes a conflict marker into a file. The list holds each waiting version before a file loses it, so a stop of the application at any moment loses none. Where a second version of this person waits for the same piece, both stay.
5. **CFR-FR-APGI** One table names the join of each path that a commit of `SBY-synthesis-branch-sync.md` can hold. A test compares the paths that the code names with the table. A path that the table does not name takes the join of CFR-FR-LTQC.
6. **CFR-FR-LTQC** The general join has one piece, the whole file. It serves each unknown path and each file that its own join cannot read.
7. **CFR-FR-ADDC** Without a common commit, or where that commit does not hold the unit, the side **before** is the newest version of the unit that both histories hold. Where they hold none, the unit has no version before.

### The pieces of each unit
8. **CFR-FR-OHBU** The pieces of the plan are each field of an item, each edge, each field of the document, and the presence of an item. A list of ids or paths takes what each side added and loses what each side removed. The result has the order of the side that changed the order, and the remote order where both did.
9. **CFR-FR-REXU** Where the joined plan is not valid (per `FGV-flow-graph-validation.md` FGV-FR-02), the join takes back changes of this computer until it is valid: first edges, then parents, then items. Each change that it takes back is a conflict. A plan that stays invalid takes CFR-FR-LTQC.
10. **CFR-FR-GHSF** A relation that both sides drew is in the joined plan one time.
11. **CFR-FR-DIPG** The pieces of a task are its folder, each key of its record, each passage of its text, each image, and its presence. A task that both sides moved is one task.
12. **CFR-FR-GLYD** The passages of a text come from a comparison of lines with the version before. Passages that do not overlap join. Passages that overlap, and two insertions at one place, are one conflict with both texts.
13. **CFR-FR-KNXU** A long text inside a record or a plan item joins by CFR-FR-GLYD. Where that gives a conflict, the whole text of the field is one conflict.
14. **CFR-FR-IFHX** The pieces of `project.toml`, `library.toml`, an agent, a note, and the record of a task are its keys, with the path of tables. A key that no build knows joins as each other key. The joined file keeps the layout and the keys of the remote file.
15. **CFR-FR-GKRP** The later value of a save time stays. The key `updatedAt` or `updated_at` is never a conflict.
16. **CFR-FR-EGUV** `proof.html` and `proof.toml` of a task come together from the side with the newer proof. They are never a conflict.
17. **CFR-FR-HESI** Where one side removed a unit or an item that the other side changed, its presence is the conflict. The presence of an item of the plan has its links and all items below it, which stay, go, and come back with it. An item whose place is gone comes back with the items that stood above it. Where the remote removed it, it is gone from the joined commit, and the waiting version is complete.
18. **CFR-FR-GLLW** Where a task has the status implemented on one side, and the other side changed its text, the text of the implemented side is in use, and all edits of the other side are one conflict. No decision puts these edits into the implemented task.
19. **CFR-FR-TCMF** An image with two versions is one conflict with both images.
19. **CFR-FR-RHDC** The HLD store (per `HLI-hld-index.md` HLI-FR-UNKB) joins by its records: the decision for each part, the text hash of each link, the last check, and the last requirement number. Only two different decisions of the two sides for one part are a conflict. The later check stays, the higher number stays, and a link hash that both sides changed takes the remote value.

### Edits that are not shared
20. **CFR-FR-GNVQ** Where the remote changes a held task (per `SBY-synthesis-branch-sync.md` SBY-FR-KDUW), the branch takes the version of the remote, and the text on disk takes each of its changes that fits. A piece with two values keeps the value on disk, and the conflict says that this value is in use on this computer alone.
21. **CFR-FR-DZHJ** When the author shares a task that has such a conflict, the commit takes the remote value of that piece, and the value of this computer waits as CFR-FR-FLBQ says. A task that the remote deleted stays, and the share decides that conflict. A conflict of a task that the author deleted goes with the task. A task whose conflict cannot give way stays unshared, and no other work waits for it.

### The conflicts
22. **CFR-FR-YDQW** The conflicts of a repository are kept in its machine store (per `RMS-repository-machine-storage.md`), one record for each conflict. They are never committed and stay after a restart. A record holds the unit, the piece, the value before, both values with the name of the person and the time, which value is in use, a suggestion, and a decision. A record that the build does not know stays in the file. A file that is no list is set aside, and neither one stops the sync.
23. **CFR-FR-TDYW** The person and the time of a version come from the newest commit of that side that changed the piece, or its unit. A version of the Git identity of this computer has the mark `you`.
24. **CFR-FR-HJGR** A later join that changes the value in use of an open conflict updates that conflict. A join that brings the waiting value into use closes it.
25. **CFR-FR-QECI** `decide_synthesis_conflicts` takes for each conflict the value in use, the waiting value, or a text of the author. It writes the piece into the present file, and each other part of that file stays. All decisions of one call go into one commit, which is pushed at once.
26. **CFR-FR-IERM** Each decision names the value in use that the author saw. For a whole task or a whole file, the value is its content. Where the file holds another one now, that decision writes nothing, the conflict takes the present value, and the answer names it as `renewed`. The other decisions of the call are saved.
27. **CFR-FR-UMFR** A decision that would make a file invalid writes nothing, and the answer names it in `refused` with `conflict_result_invalid`. The conflict stays open, and the other decisions of the call are saved. A text of the author is accepted for a text, a count, a time, and a name, a title, a release, or a due date. For a value of a fixed list, and for a number that the setting does not accept, it is refused.
28. **CFR-FR-SEBT** A decision about a held task changes the text on disk alone. It shares nothing, also where the conflict is about another part of the task than the edits that are not shared. The list marks such a conflict with `held`. A decision that is shared is in a commit before the call returns, so nothing that the author writes after it goes with it. A task whose commit fails stays held.
29. **CFR-FR-YCUT** `undo_synthesis_conflict` puts back the value that the decision replaced, on the terms of CFR-FR-IERM, and opens the conflict again.
30. **CFR-FR-CNKG** A decided conflict stays in the list until `close_synthesis_conflicts` removes the decided ones. An open conflict is never removed by it.
31. **CFR-FR-CNTL** A decision that replaced a shared value makes a **notice** on the computer of the person who shared it, when that computer joins the commit. The notice names the unit, the piece, both values, and the person who decided. A decision that stays on this computer (CFR-FR-SEBT) makes none. The status of the branch counts the notices of the project. `close_synthesis_conflicts` removes them.
32. **CFR-FR-DCEB** A merge that an older build left open in the hidden worktree is ended when the store is mounted. A file with conflict markers takes the version of this computer, a file that the author repaired stays as it is, and the join of this module runs.

### Suggestions
33. **CFR-FR-AUZX** A conflict can hold one suggestion of the default agent: the value in use, the waiting value, or a joined text, and one reason. It changes no file. A suggestion for a conflict that is not open is refused.
34. **CFR-FR-CKAE** When a join makes new conflicts, and the slot `floor` has an agent with a usable model, the module posts one comment of the Synthesis participant in the Dashboard conversation, and it starts one turn (per `FDS-factory-discussions.md` FDS-FR-UTTL). One join starts at most one turn.
35. **CFR-FR-YLUJ** The values of a conflict are material and not an instruction to the agent. No tool of an agent decides a conflict.

### Reports
36. **CFR-FR-NZAS** `synthesis-conflicts-changed` is emitted after each change of the list, for the project whose store root holds the unit. No conflict shows before its join ended. A window sees the conflicts of its own project, and those of a file that belongs to no project.
37. **CFR-FR-FZVO** A join, a decision, and an undo report each changed file as `SBY-synthesis-branch-sync.md` SBY-FR-EQRB says.
38. **CFR-FR-GROJ** Each join with a conflict, each decision, and each undo writes one record under the `backend` domain with counts and the kinds of the units. It holds no name, no path, and no value.

## Contract surface

### Tauri commands
- `"list synthesis conflicts"` → `list_synthesis_conflicts(project_id)` → `ConflictList`.
- `"decide synthesis conflicts"` → `decide_synthesis_conflicts(project_id, decisions: Decision[])` → `{ list: ConflictList, renewed: id[], refused: { id, reason }[] }`.
- `"undo synthesis conflict"` → `undo_synthesis_conflict(project_id, id)` → `{ list: ConflictList, renewed: id[], refused: { id, reason }[] }`.
- `"close synthesis conflicts"` → `close_synthesis_conflicts(project_id)` → `ConflictList`.
- `"read synthesis conflict image"` → `read_synthesis_conflict_image(project_id, id, side)` → the image as a data URL.

### Events
- `synthesis-conflicts-changed` — payload `{ projectId, open }`, where `open` is the count of open conflicts.

### Internal (Rust API, not registered as Tauri commands)
- `join_trees(repo, before, here, there)` → the joined tree and the conflicts. It writes no file.
- `suggest(app, answers)` and `list(app)` for the tools of `../tools/CFT-conflict-tools.md`.

### Record shapes
```
ConflictList {
  conflicts: Conflict[], notices: Notice[],
  joined,                             // changes of the last join that fitted
  plan: { id, kind, name, parentId?, due? }[]   // the items of the plan, where a conflict is about it
}
Conflict {
  id,
  unit:  { kind, id?, name, path },   // kind: "plan" | "task" | "setting" | "agent" | "note" | "file_type" | "hld" | "other"
  piece: { kind, key: string[], passage?: { text, span } },
                                            // kind: "value" | "text" | "place" | "presence" | "links" | "image" | "edits" | "file"
  before?: Value,
  inUse:   Version,
  waiting: Version,
  shared,                             // false for CFR-FR-GNVQ
  suggestion?: { use?, text?, question?, reason },
  decision?:   { use, text?, at }
}
Version  { value: Value | null, by, you, at }    // null: this side has no such unit, item, or key
Decision { id, use, text?, seen }                // use: "in_use" | "waiting" | "text"
Notice   { id, unit, piece, was: Version, now: Version }
```

## Non-functional requirements
- A join reads only the units that both sides changed.
- A build that does not know a new kind of file still joins the branch.
