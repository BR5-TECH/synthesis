# Dashboard timeline

**Spec code:** `TLN`
**HLD:** FA-11, FA-14

## Intent
A thin vertical line of marks at the left of the Dashboard conversation. It is the work log of the project and the way back through a talk that never ends: each day has one mark for each subject that the author and the agents discussed, and a click goes there. All topics of one task share its mark, and a decision alone has none, so the line stays short after a busy day. It takes almost no room, has no words at rest, and shows them on hover. It belongs to the Dashboard alone. No document tab has it. Out of scope: a list of topics to manage, a list of decisions, and a search of its own.

## Functional requirements
1. **TLN-FR-EKXS** The timeline floats at the leading edge of the page of `DSH-dashboard.md`, in the middle of the height between the project line and the foot. It has no ground and no border, and the space around it is that of the page.
2. **TLN-FR-OMJA** It shows the days and marks of `"load conversation timeline"` from top to bottom: the number of the day, the month under the first day of each month, `Today` for the current day, and one mark for each subject that was discussed on the day (per `../core/CTL-conversation-timeline.md` CTL-FR-WHEW). An approval, a merge, or another decision adds no mark.
3. **TLN-FR-AZGJ** A subject with a decision is a filled blue mark, a subject with an open topic is a blue outline, and a talk that needs no decision is a short grey dash. The mark of the place that the author reads now has a ring.
4. **TLN-FR-MWFH** Hover and focus on a mark show its title and its detail. Hover and focus on a day show the date in words and the titles of its first eight marks, then the count of the others. The details stay in the page, and a text has two lines at most.
5. **TLN-FR-OSPC** Under them, a mark with several topics shows the titles of its first eight topics and the count of the others. A topic with the title of the mark is not said again.
5. **TLN-FR-WAVM** The last line of a mark has the count of its topics where there are several, the count of its decisions where there is one, and the time of its first message, such as `2 topics, 2 decisions, 10:15`. It lists no decision.
5. **TLN-FR-YOEH** Activating a mark goes to its comment (per `DSH-dashboard.md` DSH-FR-IIZX). A mark with no comment opens the discussion that it names, and does nothing where it names none. A day goes to its first comment, and a day with no comment does nothing.
6. **TLN-FR-GSLE** The ring follows the message in the middle of the visible part while the author scrolls. It stands on the mark that holds the topic of that message on its day, else on the last mark before it.
7. **TLN-FR-QSMU** Where the marks do not fit in the height, the days with no mark go first. Then the months before the current one fold to their short name, the oldest first, and then the days before today fold to their number. Activating a folded month or day opens it and folds the one that was open.
8. **TLN-FR-GDGO** Months of an earlier year fold to that year. With more folded entries than fit, the timeline scrolls on its own with no visible scrollbar.
9. **TLN-FR-QTYX** While the search overlay of `SCH-search.md` is open with a query, the marks and days with no result of the conversation group are dimmed, and the others keep their colour. A mark has a result where one of its comments has one. A folded month with a result keeps its colour too.
10. **TLN-FR-ABMT** The timeline is one stop of the tab order. The arrow keys move between its marks, `Home` and `End` go to the first and to today, and `Enter` goes to the place.
11. **TLN-FR-AODQ** Each mark has an accessible name with its date, its kind in words, and its title.
12. **TLN-FR-ZLQH** With no comment and no talk in another discussion, the timeline is not shown.
13. **TLN-FR-MLBS** It reads again on `"conversation timeline changed"`. A mark that is on screen keeps its place while the marks below it change.
14. **TLN-FR-LNXG** A new mark appears with no motion where the system asks for reduced motion.

## User stories
- As an author, I want to go back to the moment of a decision with one click, so that I read why it was made.
- As an author after a day with many approvals, I want the line to show only what I discussed, so that it stays useful.
- As an author, I want to see where open questions stand, so that I notice one that I forgot.

## Wireframes
```
   10        a day
   Dec
   ■         decided
   18
   ■
   ■    ┌──────────────────────────────┐
   22   │ Tokenize card numbers        │
   ■ ── │ Where the key is kept        │
   □    │ Retry of the vault           │
   –    │ 2 topics, 2 decisions, 10:15 │
        └──────────────────────────────┘
  Today
  (□)        the place that is read now
```
- Layout notes: the timeline is 60px wide. Marks are 9px, the joints between them are 1px `--border-2`, and each target is at least 24px high. The pop-up opens to the right, over the free space beside the conversation.

## UI contract boundary
- **Owned by the UI**: the place, the folding, the marks, the details, the ring, the dimming, and the keyboard.
- **Delegated to backend (abstract)**: `"load conversation timeline"` and the event `"conversation timeline changed"` — owned by `../core/CTL-conversation-timeline.md`.

## Non-functional requirements
- The timeline of several years draws only the marks that are open, so it stays fast.
