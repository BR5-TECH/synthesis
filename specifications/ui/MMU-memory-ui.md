# Agent memory in the interface

**Spec code:** `MMU`
**HLD:** KN-7

## Intent
Where the author sees and controls what the default agent remembers. A discussion shows each change of memory as one quiet line at the moment it occurs, with an undo, so nothing is remembered in secret. The settings hold the whole memory: the author reads it, corrects it, and erases it. Out of scope: the rules of memory, which are `../core/MEM-agent-memory.md`'s.

## Functional requirements

### In a discussion
1. **MMU-FR-AXXS** A discussion shows one **memory line** for each memory event of a turn of that discussion, after the comment of that turn. It reads `Remembered: <title>`, `Updated: <title>`, `Replaced: <title>`, `Forgot: <title>`, or `Erased from memory`. An event that is older than the first loaded comment shows no line until the earlier comments are read.
2. **MMU-FR-TYAA** A memory line is no comment. It is not quotable, it is not counted, and it does not change the active agents. A `confirmed` event shows no line.
3. **MMU-FR-PTPH** A line whose event can be undone has the action **Undo**, which invokes `"undo agent memory change"`. The line then reads `Undone`. A refusal shows inline on the line, and the focus stays on the line.
4. **MMU-FR-PSDP** Activating the title of a line opens the Settings window on the memory section with that entry shown.
5. **MMU-FR-GPZU** The lines come from `"list agent memory events"` when a discussion opens and again on `"agent memory changed"` for that discussion. A read that fails shows no line and no error.
5. **MMU-FR-XWVQ** An answer that names memory entries (per `../core/TPL-conversation-topics.md` TPL-FR-PIQL) has the control `Used 3 memories`. It shows while the pointer or the keyboard focus is on the message, and always on a device with no pointer. It opens the list of the entries: the kind, the title, and the text, with **Edit** and **Forget**.
5. **MMU-FR-TMNT** **Edit** opens the Settings window with that entry shown. **Forget** retires the entry at once, and the row says that Gerald does not use it any more. An entry that is gone shows `This entry is not in the memory any more.`
5. **MMU-FR-EFSO** A dream (per `../core/DRM-dreaming.md`) shows as one quiet row in the Dashboard conversation, such as `Gerald went over the memory: 2 added, 2 merged, 1 new practice`. It opens the list of the changes, each with its word, its title, its reason, and **Undo**. A change that was taken back reads `Undone` and is not counted.

5. **MMU-FR-HUZG** Each operation and each section names the identity of the default agent (per `../core/AGR-agent-registry.md` AGR-FR-KILA), which `"load default agent"` gives. A change of the memory of another owner updates nothing here.

### In Settings
6. **MMU-FR-FFHM** The section **Memory** of the Global group lists the entries about the author. The section **Project memory** of the Project group lists the entries of the open project. Each has a search field and a filter for the status, with `Active` as the default.
7. **MMU-FR-ITIE** A row shows the kind, the title, the body, the date of the last confirmation, and the pin. It shows `Source changed` or `Source is gone` with the source where the entry has the mark `needs_check`, and says that the entry comes from a discussion where it does.
8. **MMU-FR-NIAJ** The author can add an entry, edit it in place, pin it, and erase it. Each action applies at once. When a form or a question closes, the focus goes back to the control that opened it, or to **Add** where that control is gone.
9. **MMU-FR-MLWU** **Erase** asks for confirmation and states that it can not be undone. **Erase all** does the same for the whole section and names the count, with the replaced and forgotten entries, and the record of recent work for a project, which can stand where no entry does. The confirmation stands in place of the action. **Keep** has the focus and stands where the action was, so that a double click erases nothing, and Escape also keeps.
10. **MMU-FR-CNEW** The section **Memory** has two switches: `Gerald remembers` and `Gerald learns while nobody works with him`. The second says that this work makes model calls, and names its limits. It is disabled while the first is off.
11. **MMU-FR-QZOZ** A section with no entry shows an empty state that says what the agent remembers and that the entries stay on this computer.
12. **MMU-FR-ZNDB** An entry that breaks a limit or looks like a credential shows the reason beside its field, and the text stays in the field. Memory that is not available shows a state that names the reason in place of the list.

## Wireframes

```
│ Gerald   ✦                                                    │
│ The export keeps the page width of the editor.                │
│ ↳ Remembered: Exports keep the editor page width   [ Undo ]   │
```

```
┌─ Settings · Project ─────────────────────────────────────────────┐
│ Project memory    ◂ │  Project memory                            │
│                     │  What Gerald keeps about this project.     │
│                     │  It stays on this computer.                │
│                     │  [ Search…            ] [ Active ▾ ]       │
│                     │                                            │
│                     │  Decision  Exports keep the page width     │
│                     │  Confirmed 24 Dec · from a discussion      │
│                     │                    [ Pin ] [ Edit ] [ ✕ ]  │
│                     │  Fact      Lab projects are throwaway      │
│                     │  ⚠ Source changed: docs/development.md     │
│                     │                    [ Pin ] [ Edit ] [ ✕ ]  │
│                     │                        [ + Add ] [ Erase all ]│
└──────────────────────────────────────────────────────────────────┘
```

## UI contract boundary
- **Owned by the UI**: the memory lines, the two sections, their search and filter controls, and the confirmations.
- **Delegated to backend (abstract)**: `"list agent memory"`, `"save agent memory entry"`, `"pin agent memory entry"`, `"erase agent memory"`, `"list agent memory events"`, `"undo agent memory change"`, `"retire agent memory entry"`, `"load agent memory settings"`, `"save agent memory settings"`, and the event `"agent memory changed"`, all owned by `../core/MEM-agent-memory.md`; `"list agent dreams"` and the event `"agent dream ended"`, owned by `../core/DRM-dreaming.md`; and `"load default agent"`, owned by `../core/AGR-agent-registry.md`.

## Non-functional requirements
- A memory line uses the quiet text style of the activity rows, so that it does not compete with a comment.
- Each control is operable with the keyboard, and each state has text and not colour alone.
