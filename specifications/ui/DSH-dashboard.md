# Dashboard

**Spec code:** `DSH`
**HLD:** FA-11, FA-14, WS-6

## Intent
The home of a project, and the first tab that opens. Its page is one conversation of the author with the default agent, from the first idea of the project to its last release. The author sees where the project is, talks, and decides in the same place, so the management of the work and the talk about it are one act. The line on top shows the state of the project (per `PRL-project-line.md`). The marks at the left show what was said and decided (per `TLN-dashboard-timeline.md`). A document, a feature, or a list of tasks opens at the right only when it is needed (per `DSD-dashboard-side.md`). After a pause the page is quiet: it says what changed and asks what to do next. The Dashboard is there for each project, also for one with no high-level design and no plan, because that is when an agent helps most. The agent proposes and the author decides, on cards in the conversation (per `DCC-decision-cards.md`). Out of scope: threads on documents and tasks, which stay on their tabs, the phone, and several projects in one view.

## Functional requirements
1. **DSH-FR-01** Dashboard is a tab in the main viewport, opened automatically when a project is opened.
2. **DSH-FR-02** Dashboard occupies the leading position of the tab strip whenever it is open. Its close control is active only while at least one other tab is open. Closing it leaves the Home affordance in its place, which reopens it (per `SNV-shell-navigation.md` SNV-FR-09, SNV-FR-41 and `TAB-tabs.md` TAB-FR-08, TAB-FR-16).
3. **DSH-FR-10** Dashboard is the tab strip's fallback: whenever the last open tab closes, a Dashboard tab opens in the leading position and takes focus, rendered exactly as it is on project open (per `TAB-tabs.md` TAB-FR-15).
4. **DSH-FR-QPZM** The page is the **Dashboard conversation**: the discussion that `"open factory discussion (target)"` answers for the surface `floor` (per `../core/FDS-factory-discussions.md`). It is always there and holds the messages, the cards, and the composer in one column of at most 720px.
5. **DSH-FR-HRTU** The page holds the project line on top, the timeline at the left edge, the conversation, and the side at the right while it is open. The conversation never changes its side, and it keeps its column when the side opens.
6. **DSH-FR-GRDL** The conversation uses the messages, the question sets, the attachments, the context indicator, the tail following, and the composer of `DDS-task-discussion.md`. It has no header, no list of threads, and no resolve action.
6. **DSH-FR-WQTB** While a question set of the agent waits, the composer stays below it, so the author can write about something else, and the set stays. In voice mode, the voice control of `VOM-voice-mode.md` VOM-FR-VGLT stands there in place of the composer, because a spoken message answers the set. It also holds the Voice button of VOM-FR-JBJI, which leaves voice mode and gives the composer back.
7. **DSH-FR-JIHZ** An answer of the default agent shows its mark and its nickname, and not its role. The count of its saved tool calls, such as `9 tools`, stands after the time and opens the tool list under the message (per `CTA-comment-agent-turns.md` CTA-FR-RFQB). No text of the page names a role slot, and none shows what the turn reads.
7. **DSH-FR-QTTA** While the agent works, the composer says `You can write now. Gerald reads it before the next step.`
8. **DSH-FR-NSQF** The composer is the composer of a discussion (per `CVP-conversation-presentation.md` CVP-FR-55, CVP-FR-56): the same layout, style, keys, growth from one line to five lines and then scroll, attachments, and mention picker. **Attach** stands before the text, and the microphone and **Send** stand after it, on the same line. The control that discards the written text (per `CMT-comments.md`) and **Comment only** (per `CTA-comment-agent-turns.md` CTA-FR-RNUX) show on the same terms as in a discussion. The page keeps its own texts: the field reads `Message` and the nickname of the agent, and the action is named **Send**. The voice area of `VOM-voice-mode.md` works in the same field. This holds in each place that shows the composer of the Dashboard conversation: the Dashboard, the **Project** view of a document tab, and the small window of the agent.
9. **DSH-FR-ODRO** A selection in the side (per `DSD-dashboard-side.md`) stands in the composer as a **subject chip** with its name, which the author can remove. The next message carries it as its selection or its quote, and shows its name above its text.
10. **DSH-FR-SFTB** Between two messages, the conversation shows the entries of `"list decisions (from, to)"` as one **decision row**. An entry whose card a comment of this conversation holds is not in it, because that card shows it (per `DCC-decision-cards.md` DCC-FR-PBFN). A row of a dream does not divide a decision row.
10. **DSH-FR-QWVA** A decision row with several entries is one closed line: a chevron, `15 decisions on 3 topics`, and the times of the first and the last one. A time has its day where the line above names another one. With one group, it reads the count and the title of the group. The complete line is one button.
10. **DSH-FR-HKZM** Activating the line shows its entries in place, divided by their **group** (per `../core/CTL-conversation-timeline.md` CTL-FR-GRPW), in the order of the first entry of each. The title of a group opens its work. Under it stands one line for each entry with its time and its words. Equal neighbours are one line with their count, such as `4 runs discarded`.
10. **DSH-FR-BNTE** A decision row with one entry shows the words of the entry and its time, and no chevron. The name in it opens its place.
10. **DSH-FR-YDRX** Each row that is no message and no open card is a **quiet row**: small text in `--fg-3`, with no border and no ground. The space between two quiet rows is smaller than the space between two messages.
    - *Why:* the talk and the open decisions must have the most weight on the page.
10. **DSH-FR-IMDF** Each dream that changed something (per `MMU-memory-ui.md` MMU-FR-EFSO) stands between the messages at the time when it ended.
11. **DSH-FR-GTYY** A comment that starts an event turn (per `../core/MNT-maintainer.md` MNT-FR-RXLH) shows as one quiet line with its text, and not as a message of a person.
12. **DSH-FR-CBGK** A thin line with the date in words stands between two messages of different days.
13. **DSH-FR-HELS** The conversation is **cut** where the last message is at least 4 hours old when the Dashboard shows. The messages before the cut are hidden behind the thin line of the day.
14. **DSH-FR-NUTW** The line of the cut holds a small chevron, the day in words, and the title of the last topic, such as `Yesterday, Refunds in parts`. The whole text is one button. It has the look of each other day line, no box and no ground, and 56px of free space below it. The line of another day stands below it, and no second line names the same day.
15. **DSH-FR-IVLU** Activating the line shows the messages before the cut in place, keeps the last one in view, and removes the cut. The conversation then continues as if there was no pause.
16. **DSH-FR-EIUY** **Clear view**, at the trailing end of the project line, sets a cut after the last message at any time. It is not shown while nothing stands below the cut. It ends no topic, deletes nothing, and changes nothing of what the agent knows.
17. **DSH-FR-LQRT** The cut is kept for each project on this machine. A message below it leaves the messages before it hidden. While an answer is on its way, no cut is set.
   - *Why:* a new day is not a new subject, and only the author knows if the old one continues.
17. **DSH-FR-LKHX** A message of the agent is **new** until the page showed it in a window that has the focus. The instant of the newest message that was shown is kept for each project on this machine. An event row, and a message of the author, is never new.
17. **DSH-FR-NLRW** When the page shows, or its window gets the focus, a line with `1 new message` or `2 new messages` stands above the first new one. It stays until the author posts, or until the page shows again.
    - *Why:* a message that the agent wrote in the night must not look as if the author read it.
17. **DSH-FR-JIEE** A cut never hides a new message: it stands before the first one. While new messages stand below it and the author did not answer, the page also shows the changes of DSH-FR-BGUK after them.
17. **DSH-FR-PXVV** An event with nothing to do (per `FFL-factory-floor.md` FFL-FR-DWCR) does not end a pause and does not end the rest of the page. The 4 hours of DSH-FR-HELS count from the last other message.
17. **DSH-FR-BSZP** Where the page opens and the last message is one of the author with no answer, no running turn, and no offer to retry, the line `Gerald did not answer this.` stands under it with **Ask again**. The action starts one turn for that message.
    - *Why:* an end of the application takes the running turn with it, and nothing else tells the author.
18. **DSH-FR-RDFH** The page is **at rest** while no message stands below the cut. It then shows, from top to bottom: the line of the cut, the date in words as a heading, the changes, the composer with `What do you want to work on?`, and the open topics. This group stands in the middle of the free height.
19. **DSH-FR-BGUK** The **changes** have the heading `Since` and the instant of the last visit in words, and at most six rows from `"get factory brief (since)"` and `"list factory inbox"`. Each row has one word and one sentence with the name of its item. `N more` shows the rest in place.
20. **DSH-FR-WYXZ** The rows stand in this order: `asks`, `failed`, `ready` to merge, `limit`, `merged`, `started`, the actions of the agent under its nickname, and `outside` for work that merged with no task. With no row the page shows no heading.
20. **DSH-FR-YEAM** A note whose reminder is due (per `"list due reminders"`) adds one row `remind` with the first words of the note. Its name opens the note in the Notes panel.
21. **DSH-FR-KPEZ** The name in a row that waits for the author opens its card in the conversation (per `DCC-decision-cards.md`). Each other name opens its place in the side.
22. **DSH-FR-RNZW** The row `outside` has the action **Update the plan**, which posts a message of the author that names the commits and their HLD features and asks for the corrections of the plan.
23. **DSH-FR-KZMY** The page invokes `"mark factory brief seen (at)"` when the author posts, decides, or leaves the page after it was shown, with the instant of the shown answer.
24. **DSH-FR-JVXV** **Still open** lists the topics of `"list open topics"`, the newest first, at most five and then `N more`. Each row has the title, since when it is open, what it waits for, and one action.
25. **DSH-FR-JNMK** The action reads **Decide** where the topic has a question set or an inbox item that waits, and it shows that card in the conversation. Otherwise it reads **Continue**, removes the cut where the topic stands before it, and goes to the last message of the topic.
26. **DSH-FR-YTLV** A topic of another discussion names its place, such as `in payments-hld.md`, and its action opens that thread on its tab.
27. **DSH-FR-JWNA** The menu of a row offers **Not needed any more**, which invokes `"drop conversation topic (topic_id)"`. The row goes, and the notice offers no further question.
28. **DSH-FR-CCGI** With no comment in the conversation (the line that opens it counts as none, and is not shown), the page shows a first text in the name of the agent, which the application makes and does not store. With no HLD file, it asks what the author wants to build and offers **Read the documents** and **Start from a document…**. Otherwise it asks what the author wants to work on.
29. **DSH-FR-QJEY** The page reads the conversation in parts through `"read discussion page (discussion_id, before, around, limit)"`. It shows the newest 100 comments, and reads the earlier ones when the author scrolls to them. The place that the author reads does not move then.
30. **DSH-FR-IIZX** A request to go to one comment, from the timeline, the search, or a notification, removes the cut where it hides the comment, reads the part around it, and marks it for a short time. **Back to today** then stands above the composer, and it goes to the newest message.
31. **DSH-FR-EWBC** A request to ask the agent with a text, from the search (per `SCH-search.md` SCH-FR-XNFR), focuses the page and posts the text as a message of the author.
32. **DSH-FR-RNTX** The page reads its parts again on `"discussion changed"`, `"conversation timeline changed"`, `"conversation topics changed"`, `"factory changed"`, `"factory inbox changed"`, `"factory brief changed"`, and `"hld index changed"`. What is on screen stays until the new answer arrives.
33. **DSH-FR-17** Every loader is invoked asynchronously, and no part waits for another one. A slow or failed part blocks no message, no other part, and no other tab.
34. **DSH-FR-18** A part whose data cannot be read says so in one line at its own place, with **Try again**. A part that showed data keeps it, marked as old, until a read succeeds.
35. **DSH-FR-19** A loader result this surface no longer wants is **discarded rather than rendered**: an earlier answer that returns after a later one, and each answer for a project or a worktree that is no longer active.
36. **DSH-FR-VJQK** Under an answer that made a document (per `../tools/CDT-create-document-tool.md`), a quiet line names its path. The path opens the document in the side.
36. **DSH-FR-JCWB** Where a control that the author used goes away and nothing else takes the focus, the focus goes to the composer.
36. **DSH-FR-CVQS** At the minimum window of 1280 by 800, the conversation keeps at least 420px beside the open side, wherever the split stands. The column then becomes narrower than 720px, and no part covers another.
37. **DSH-FR-SWAI** The page logs each cut, each request to go to a comment, and each failed part through `LOG-logs.md`, with no text of a message and no name.

## User stories
- As an author, I want to open the project and see where it is and what waits for me, so that I start with the right work.
- As an author, I want to talk with one agent for the full life of the project, so that I never explain the same thing two times.
- As an author who returns after a night, I want a quiet page with my earlier talk one click away, so that I choose between a new subject and the old one.
- As an author with a new project, I want the same page to help me write the first design, so that I do not start with an empty screen.

## Wireframes
At rest, after a pause:
```
┌ Dashboard ───────────────────────────────────────────────────────────────┐
│                    <the goal of the author>                              │
│   HLD ── Beta ── ■■▪▪ ── ▪▪▪ ── ■■ ── □ ── GA ── ○ ── ○ ── v2.1       … │
│  10                                                                      │
│  Dec          ─────────── ^ Yesterday, Refunds in parts ───────────      │
│  ■                                                                       │
│  18           Sunday 27 December                                         │
│  ■            Since yesterday, 18:10                                     │
│  ■            merged   Velocity check is merged.                         │
│  26           ready    Card form can merge.                              │
│  □            ┌───────────────────────────────────────────────────┐      │
│  Today        │ [attach] What do you want to work on? [mic] [send]│      │
│               │                                                   │      │
│               └───────────────────────────────────────────────────┘      │
│               Still open                                                 │
│               Refunds in parts  since yesterday, 4 edits wait   Continue │
└──────────────────────────────────────────────────────────────────────────┘
```
While talking, with the side open:
```
┌ Dashboard ─────────────────────────────────────────┬─────────────────────┐
│ HLD ─ Beta ─ ■■▪▪ ─ ▪▪▪ ─ GA ─ ○ ─ v2.1 Clear view …│ payments-hld.md  ↗ ✕│
│  10    You 13:24                                   │                     │
│  ■     │ Please update the HLD.                    │ <the document>      │
│  18    Gerald 13:25                                │                     │
│  ■     I changed four places.                      │                     │
│  (□)   ┌ 4 edits in payments-hld.md ─────────────┐ │                     │
│        └ [Accept all 4] [Reject all] ────────────┘ │                     │
│        ┌ Message Gerald ─────────────────────────┐ │                     │
│        └─────────────────────────────────────────┘ │                     │
└────────────────────────────────────────────────────┴─────────────────────┘
```
- Layout notes: the whole page has one ground, `--bg-canvas`, and one uniform white space. No border stands between the timeline and the conversation. The side has one 1px `--border-1` line at its leading edge. Plain talk has no box: a message of the author has the 2px accent rule at its leading edge, an answer has none, and only an open card has a border.

## UI contract boundary
- **Owned by the UI**: the layout, the cut with its kept state, the choice of the rows of the changes, the first text, the subject chip, the parts that are read, focus, and the scroll position.
- **Delegated to backend (abstract)**:
  - `"open factory discussion (target)"` — owned by `../core/FDS-factory-discussions.md`.
  - `"read discussion page (discussion_id, before, around, limit)"`, `"list decisions (from, to)"`, and the event `"conversation timeline changed"` — owned by `../core/CTL-conversation-timeline.md`.
  - `"list open topics"`, `"drop conversation topic (topic_id)"`, and the event `"conversation topics changed"` — owned by `../core/TPL-conversation-topics.md`.
  - `"get factory brief (since)"` and `"mark factory brief seen (at)"` — owned by `../core/FBR-factory-brief.md`.
  - `"list factory inbox"` — owned by `../core/DIB-decision-inbox.md`.
  - `"list due reminders"` — owned by `../core/PST-project-storage.md`.
  - `"add comment to discussion (discussion, body, quotes, attachments)"` and the event `"discussion changed"` — owned by `../core/CMS-comments-storage.md`.

## Non-functional requirements
- The Dashboard holds no timer and no polling loop. It looks at the age of the last message when it shows and when the window gets the focus.
- The page of a conversation with 20 000 comments opens as fast as one with 100, because it reads and draws one part.
- The page uses the tokens and the classes of the design system. A part that the system does not have is added to the system first. The light theme is the first one in which each part is checked.
