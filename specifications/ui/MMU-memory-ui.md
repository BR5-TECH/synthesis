# Agent memory in the interface

**Spec code:** `MMU`
**HLD:** KN-7

## Intent
Where the author sees and controls what the default agent remembers. A discussion shows each change of memory as one quiet line at the moment it occurs, with an undo, so nothing is remembered in secret. The settings hold the whole memory: the author reads it, corrects it, confirms it, and erases it, and sees who stands behind each entry. The author can write the memory to a file and read one. Out of scope: the rules of memory, which are `../core/MEM-agent-memory.md`'s, and the form of the file, which is `../core/OKF-okf-exchange.md`'s.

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
7. **MMU-FR-ITIE** A row shows the kind, the title, the body, the tags, and the pin. It shows `Source changed` or `Source is gone` with the source where the entry has the mark `needs_check`, and says that the entry comes from a discussion where it does.
7. **MMU-FR-HESF** A row has one line of facts: who decided or said it, who saved it, and who checked it, each with the date, such as `Decided by ann on 24 Dec. Saved by Gerald. Checked by ben on 27 Dec.` A `decision` reads `Decided by`, and each other kind reads `From`.
7. **MMU-FR-GFME** The line names the present person as `you`. A missing actor reads `not recorded`. The line names the check that gives the trust, and reads `Not checked` where there is none.
7. **MMU-FR-NKTV** An imported entry says `From an import by ann on 24 Dec` in place of the line, with the names of the file in its details. A check that was made here after the import shows beside it.
7. **MMU-FR-TTMD** An active entry has the action **Confirm**, which invokes `"confirm agent memory entry"`. It is not there while the line names a check of the present person and the entry has no mark.
7. **MMU-FR-EANL** An entry whose check date came shows `Check this again` with the date.
7. **MMU-FR-DNFB** Where the present person is the local participant (per `../core/ACI-actor-identity.md` ACI-FR-BKOI), both sections say that the memory names nobody until GitHub is connected. The line links to the GitHub section of the settings.
8. **MMU-FR-NIAJ** The author can add an entry, edit it in place, pin it, and erase it. Each action applies at once. When a form or a question closes, the focus goes back to the control that opened it, or to **Add** where that control is gone.
9. **MMU-FR-MLWU** **Erase** asks for confirmation and states that it can not be undone. **Erase all** does the same for the whole section and names the count, with the replaced and forgotten entries, and the record of recent work for a project, which can stand where no entry does. The confirmation stands in place of the action. **Keep** has the focus and stands where the action was, so that a double click erases nothing, and Escape also keeps.
10. **MMU-FR-CNEW** The section **Memory** has two switches: `Gerald remembers` and `Gerald learns while nobody works with him`. The second says that this work makes model calls, and names its limits. It is disabled while the first is off.
11. **MMU-FR-QZOZ** A section with no entry shows an empty state that says what the agent remembers and that the entries stay on this computer.
12. **MMU-FR-ZNDB** An entry that breaks a limit or looks like a credential shows the reason beside its field, and the text stays in the field. Memory that is not available shows a state that names the reason in place of the list.

### Export and import
13. **MMU-FR-MMEF** Each section has the action **Export**. It opens a dialog with the count of the entries, a checkbox **Include replaced and forgotten entries** that is off, a destination, and **Export**. It says that the file holds the text of the memory and the names and GitHub account numbers of people.
14. **MMU-FR-BRWB** **Choose…** invokes `"browse for save path"`, and **Export** invokes `"export agent memory"`. A success closes the dialog, and the section names the file and the count. A failure shows its reason above the actions of the dialog, and the choices stay.
15. **MMU-FR-KTYW** Each section has the action **Import**. It opens a dialog where the author selects a `.zip` file or a folder. The dialog then shows what `"preview agent memory import"` gives. Nothing changes before **Import**.
16. **MMU-FR-CHET** The preview groups the entries: the new ones, the ones that update an entry, and the ones that are left out, each with its reason. An entry that is similar to one here says so. Each one shows its text. Each entry that can be imported has a checkbox that is on.
17. **MMU-FR-OFTM** Preferences and practices stand in a group of their own, named `Rules for Gerald`, with each checkbox off. The group says that Gerald follows these entries as instructions, and each entry names its people.
18. **MMU-FR-YCIA** Where entries are left out because their text is too long, the preview says that a folder of longer documents belongs in **Documents**.
19. **MMU-FR-BBCO** **Import** names the count of the selected entries and is disabled at zero. A success shows the counts with **Undo import**, which stays until the section closes. An undo that leaves entries says how many, and why.
20. **MMU-FR-MHPD** Each dialog closes with Escape while nothing runs, and the focus goes back to the action that opened it.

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
│                     │  Decided by ann on 24 Dec. Saved by Gerald.│
│                     │  Not checked.                              │
│                     │        [ Confirm ] [ Pin ] [ Edit ] [ ✕ ]  │
│                     │  Fact      Lab projects are throwaway      │
│                     │  ⚠ Source changed: docs/development.md     │
│                     │                    [ Pin ] [ Edit ] [ ✕ ]  │
│                     │  [ + Add ] [ Import ] [ Export ] [ Erase all ] │
└──────────────────────────────────────────────────────────────────┘
```

## UI contract boundary
- **Owned by the UI**: the memory lines, the two sections, their search and filter controls, and the confirmations.
- **Delegated to backend (abstract)**: `"list agent memory"`, `"save agent memory entry"`, `"pin agent memory entry"`, `"confirm agent memory entry"`, `"erase agent memory"`, `"list agent memory events"`, `"undo agent memory change"`, `"retire agent memory entry"`, `"load agent memory settings"`, `"save agent memory settings"`, and the event `"agent memory changed"`, all owned by `../core/MEM-agent-memory.md`; `"list agent dreams"` and the event `"agent dream ended"`, owned by `../core/DRM-dreaming.md`; `"export agent memory"`, `"preview agent memory import"`, `"import agent memory"`, and `"undo agent memory import"`, owned by `../core/OKF-okf-exchange.md`; `"browse for save path"`, `"browse for file"`, and `"browse for folder"`, owned by `../core/FSA-filesystem-access.md`; and `"load default agent"`, owned by `../core/AGR-agent-registry.md`.

## Non-functional requirements
- A memory line uses the quiet text style of the activity rows, so that it does not compete with a comment.
- Each control is operable with the keyboard, and each state has text and not colour alone.
