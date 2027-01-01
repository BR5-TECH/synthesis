# Conflict panel

**Spec code:** `CFP`
**HLD:** DR-1, DR-8

## Intent
The one place where the author decides about two versions of the same thing on the `synthesis` branch. It lists every open conflict of the project, whatever its data is, as a question in plain words, and it shows both versions as a person sees them and not as a file. It stands beside the Dashboard conversation, so the author can decide with a click or in words, and it is complete with no AI model. It is for a person who works on one project with others and does not want to use Git for it. Out of scope: how versions join and are kept (`../core/CFR-synthesis-conflicts.md`).

## Functional requirements

### Where it is
1. **CFP-FR-OJZC** The panel is a thing of the Dashboard side (per `DSD-dashboard-side.md` DSD-FR-CBFB) and also has a tab of its own. It opens from the synthesis status control (per `SSC-synthesis-status-chrome.md`), from its entry in what waits (per `INB-decision-inbox.md`), and from a decision card. It never opens by itself.
2. **CFP-FR-GDMT** The side and the tab show one state. A decision in one of them is a decision in both.

### The list
3. **CFP-FR-RXVD** The panel shows each conflict as one row in the order of the backend, with its question, the place of the thing, and at the trailing edge the answer of the agent, or "needs your answer". One row at most is open, and the first open conflict is open at first.
4. **CFP-FR-REKF** The header names the other person where all conflicts are with one: "4 conflicts with Anna". Otherwise it says "4 conflicts". After a decision it says how many are left, and at the end "No conflicts left".
5. **CFP-FR-DNOL** While conflicts are open, one line says that everybody uses the shared version, that the version of the author waits until the decision, and how many other changes joined with no conflict.
6. **CFP-FR-VIUZ** After a decision, the row closes and shows the chosen value and **Undo**, and the next open conflict opens. Focus goes to the question of that conflict, or to the header after the last one. The open row comes into view with its buttons where they fit.
7. **CFP-FR-XMAB** **Decide later** closes the row and changes nothing. The conflict stays in the list.
8. **CFP-FR-PUSD** The foot says how many are decided. While at least one open conflict has an answer of the agent, it offers one button that takes them all: "Use the 3 answers of Gerald". **Close** at the end removes the decided rows and closes the panel.

### One conflict
9. **CFP-FR-FNXT** Each conflict has a question of its piece in the words of `../core/PVC-product-vocabulary.md`, for example "When is Refunds due?" and "Does Refund receipt stay in the plan?". A conflict of the HLD store asks "Does “Export” need a ticket?", with the values "No ticket" and "A gap". A passage with an answer of the agent takes the question of the agent. Without one it says "You and Anna changed the same passage".
10. **CFP-FR-STJB** Above the question stand the type of the thing and its place, for example "Map, feature Refunds", "Settings → Runs → Implementation", or "HLD part Export". The place is a link that opens the thing in its tab, where one shows it.
11. **CFP-FR-JBAB** Below it stands one row for each version: the person, the time, and "in use" or "waits"; the value; and one button that takes it. The version before stands above them where it helps to compare. The version of this computer is named "You".
12. **CFP-FR-SQKZ** A button names what it does with the value where the value is short, for example "Use 15 March" or "Keep it". Otherwise it says "Use mine" or "Use Anna’s".
13. **CFP-FR-SQJW** Where the piece is a text, a date, a number, a time, or a name, the author can also give a value of their own. A time is given in minutes. It is checked as in the place where the value normally stands.
14. **CFP-FR-UFXZ** Where the backend answers that a conflict was renewed, the row stays open with the present value, and one line says that the value changed in the meantime.
15. **CFP-FR-JMXC** A refused decision shows its reason in the row. Both versions stay on the screen.
16. **CFP-FR-PYKA** For a task that is not shared, or that has other edits that are not shared, the row says that the answer changes only the text of the author, and that nothing is shared.

### The view of each kind
17. **CFP-FR-YKPU** One table maps each kind of piece and each field to its view. A kind that the table does not have takes the view of CFP-FR-ULSH, so the panel never shows a conflict with no view.
18. **CFP-FR-DNUX** Dates stand on one line in their order: the date before, both versions, and the due date of the milestone or the release that holds the item.
19. **CFP-FR-CMQD** The place of an item shows two small trees with the parents and the nearest neighbors, one for each version, with the item marked.
20. **CFP-FR-UDKF** Links that cannot stay together show each side as the two items and the direction, and the question asks which one comes first.
21. **CFP-FR-PIPB** A thing that one side removed shows what the other side changed in it and how many items of the plan are below it, and offers **Keep it** and **Remove it**.
22. **CFP-FR-VFJH** A text shows each version as rendered text with the changed words marked against the version before. The mark is not colour alone for a screen reader. The surrounding text stands above and below it in a muted tone.
23. **CFP-FR-HWOK** Two images stand side by side at one scale, each with its button.
24. **CFP-FR-USVT** Edits of a task that is implemented already offer **Make a new task**, which creates a task with the edited text, and **Remove the edits**.
25. **CFP-FR-ULSH** Any other file shows its path, the lines that differ in the source code type, and both buttons. A file that is no text shows its size in place of the lines.

### The agent
26. **CFP-FR-WJFO** A suggestion stands between the question and the versions, with the mark of the agent, the answer, and the reason. Its version has the accent and the primary button. A joined text is a version of its own, named "Both", with the name of the agent.
27. **CFP-FR-UYYQ** Where the agent gave a reason and no answer, the reason stands there and no version has the accent.
28. **CFP-FR-EDFF** While the turn of the agent about these conflicts runs, a row with no suggestion says that the agent reads. Each button works in that time.
29. **CFP-FR-FHKX** With no usable model, no row has a suggestion, no text names an agent, and **Discuss** is not there.
30. **CFP-FR-YMCK** **Discuss** puts the conflict in the composer of the Dashboard conversation as its subject and moves the focus there.

### Notices, keyboard, and reports
31. **CFP-FR-MCEG** A notice stands in the list as a row with the name of the person, the thing, and the value now. It offers **Open** and no decision.
32. **CFP-FR-OBDO** Each row is one stop in the tab order. Enter and Space open it. `Escape` in an open row closes the row first. Each decision and each renewed row is announced once in a polite live region.
33. **CFP-FR-DBKE** Each decision, undo, and failure logs the kind of the unit and of the piece through `src/logging.ts`, with no name and no value.

## Wireframes
```
│ 4 conflicts with Anna                                     ↗  ✕ │
│ Everybody uses the shared version. Yours waits until you       │
│ decide. 14 other changes joined with no conflict.              │
│ ────────────────────────────────────────────────────────────── │
│ FTR  Map, feature Refunds                                      │
│ When is Refunds due?                                           │
│ ◆ 15 March. Refunds waits for the mail provider ...            │
│        ○──────────■──────────◆──────────|                      │
│      15 Feb     You 28 Feb  Anna 15 Mar  Beta 31 Mar           │
│ Anna   10:42, in use   15 March               [Use 15 March]   │
│ You    11:05, waits    28 February         [Use 28 February]   │
│ Decide later   Discuss   Another date…                         │
│ ────────────────────────────────────────────────────────────── │
│ Does Refund receipt stay in the plan?          ◆ keep it       │
│ Map, Refunds                                                   │
│ ────────────────────────────────────────────────────────────── │
│ 0 of 4 decided                  [Use the 3 answers of Gerald]  │
```
- Layout notes: a row of a version has the columns person, value, and button. The value takes the free width and wraps. In a column narrower than 520 pixels, two sides that stand beside each other stand one above the other. The accent marks the suggested version and nothing else.

## UI contract boundary
- **Owned by the UI**: the questions and the words of each piece, the views and their table, which row is open, the values that the author types and their check, focus, and the live region.
- **Delegated to backend (abstract)**: defined by `../core/CFR-synthesis-conflicts.md`.
  - `"list synthesis conflicts"`
  - `"decide synthesis conflicts"`
  - `"undo synthesis conflict"`
  - `"close synthesis conflicts"`
  - `"read synthesis conflict image"`
  - The event `synthesis-conflicts-changed` is consumed.

## Non-functional requirements
- The panel follows both themes and passes WCAG AA for text and for the marks of changed words.
