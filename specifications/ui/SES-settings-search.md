# Settings search

**Spec code:** `SES`
**HLD:** none

## Intent
The Settings window (`SWN-settings-windows.md`) holds more than thirty sections, and an author who knows what they want to change does not always know which section holds it. The settings search finds one setting by its name, or by a word that means the same, and shows it with its control. The author can change the setting where they find it, or open its section. Out of scope: a search of the data that the author stores in a section, such as an agent, a token, a host, or a path, and a search of settings from the main window.

## Functional requirements
1. **SES-FR-MVSX** The Settings window shows one **search field** above its topic nav, in every section and in every topic. The field has the accessible name **Search settings**, and it shows the shortcut of SES-FR-AJEA while it is empty.
2. **SES-FR-AJEA** ⌘F on macOS and Ctrl+F on Windows and Linux move the focus to the search field and select its text, from every control of the Settings window. While a dialog of the window is open, they do nothing.
3. **SES-FR-KMTG** A **query** is the text of the field without the spaces at its ends. A query with no text is no search, and the window shows its topic and its section.
4. **SES-FR-RFNC** The search finds each section, and each setting that a section shows as a row (SWN-FR-RTLA). A field inside a tab, a dialog, or an item of a list is found through its section. The search finds none of the data that an author stores in a section.
5. **SES-FR-ZNYB** A setting matches when each word of the query is in its label, its note, its search words, the name of its section, or the name of its topic. Letter case does not matter. **Search words** are fixed synonyms, such as "dark mode" for the app theme.
6. **SES-FR-ICAZ** The matching runs in the window. It calls no backend operation, and each change of the query shows its results at once.
7. **SES-FR-RMKC** While a query has text, the content region shows the **results** in place of the topic, from the top. The topic nav stays, and no topic is marked as current. A new query, and a section presented after another one, also start at the top of the region.
8. **SES-FR-OXRD** The results stand in one group for each section. The heading of a group shows the scope mark of the section (SWN-FR-SGYB) and its topic and section names. The groups of a scope with a better match come first (SES-FR-QCWQ).
9. **SES-FR-QCWQ** A group comes first when the query starts the label of one of its settings or the name of its section. Next comes a group with each word of the query in such a label or name. Each other group comes last. Groups of one rank keep the order of the nav.
10. **SES-FR-TTKP** A result row is the row of the section itself: the same label, note, control, inline error, and save behavior. A change in a result row is the change that the section makes.
11. **SES-FR-TXUQ** The part of a label that matches a word of the query is marked in the results.
12. **SES-FR-MYIA** A setting that its section hides shows its label, the condition that shows it, and a **Show setting** action. The action puts the focus on the control that sets the condition. Where that control is hidden too, the control that shows it counts. Where another section sets the condition, the action opens that section.
13. **SES-FR-IXQY** A section that matches by its own name or its own search words and holds no matching row shows its sentence in its group. A section that shows a list and not single settings is found in this way.
14. **SES-FR-DXPD** Each group has an **Open section** action. It clears the query, presents the section, and puts the focus on the tab of the section.
15. **SES-FR-KHMW** Enter in the search field clears the query and presents the section of the first result. A setting is presented as SES-FR-YVEZ says. Enter with no result does nothing. Enter that ends an input-method composition is not this Enter. A key that is held down does not press the control that takes the focus.
16. **SES-FR-YVEZ** A section address that names a setting (SWN-FR-HZWD) presents its section, scrolls the row of the setting into view, puts the focus on its control, and marks the row until the focus leaves the row. While the row has no enabled control, the row itself takes the focus.
17. **SES-FR-JVUT** Escape in the search field, and the **Clear search** action in it, clear the query. The window then shows the topic and the section that it showed before the search. Escape while the field is empty does nothing.
18. **SES-FR-AYGH** With no result, the content region says that no setting matches and repeats the query.
19. **SES-FR-MXBG** The number of results is announced to assistive technology when it changes.
20. **SES-FR-PBOV** While no project is open, the results hold no setting and no section of the Project group (SWN-FR-16).
21. **SES-FR-OUDF** A route that names a section, a failed save that presents its section (SWN-FR-11), and an activated topic clear the query.
22. **SES-FR-RCXJ** A search discards no pending change and no text that the author typed in a section that stays in the results. The save-before-close sweep reaches each section during a search as it does without one (SWN-FR-08).

## User stories
- As an author, I want to type what I want to change and see it, so that I do not open each section to look for it.
- As an author, I want to change a setting in the results, so that I do not lose my place.
- As an author, I want a hidden setting to say what hides it, so that I do not think that it does not exist.

## Wireframes
```
┌──────────────────────────────────────────────────────────────┐
│ [ ⌕ docker                         × ]                       │
├───────────────────┬──────────────────────────────────────────┤
│ Look and behavior │ 6 results for "docker"                   │
│ Project basics    │                                          │
│ AI providers      │ (Global) Machines / Docker  Open section │
│ Agents and tools  │ ┌──────────────────────────────────────┐ │
│ …                 │ │ Docker endpoint        [Automatic ▾] │ │
│                   │ │ Docker CLI path       [Show setting] │ │
│                   │ └──────────────────────────────────────┘ │
│                   │ (Project) Machines / Docker Open section │
└───────────────────┴──────────────────────────────────────────┘
```
- Layout notes: the results scroll in the content region. The field and the nav stay in place.

## UI contract boundary
- **Owned by the UI**: the search field, its shortcut, the list of the settings with their labels, notes and search words, the matching and the order, the results and their groups, the text for no result, the hidden-setting row, and the presentation of one named setting.
- **Delegated to backend (abstract)**: none. A result row makes the reads and the writes of its own section, which `GLS-global-settings.md` and `SET-project-settings.md` delegate.

## Non-functional requirements
- The query is never logged and never stored.
- A query stays in the window only: the window opens with an empty field.
- A result row that reads data from the network says so as its section does.
