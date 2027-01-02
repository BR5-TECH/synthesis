# Delegation card

**Spec code:** `DLC`

## Intent
The card in a discussion that shows delegated work. It is one quiet line, because the messages have the weight in a discussion. The author sees in the line which parts are done, which still work, and which failed. The line opens to a list, where the author can stop one sub-agent or all of them, and can open a row to see what the sub-agent did. Only a message that waits for the approval of the author has a border. `../core/DLG-agent-delegation.md` carries the records, and `../core/RDG-remote-delegation.md` carries remote tasks.

## Functional requirements
1. **DLC-FR-MQMI** A discussion shows one card for each delegation record of the discussion, read with "list delegations" when the surface mounts and updated on "delegation changed", in every surface of the discussion.
2. **DLC-FR-XHEC** A card stands in the message list before the first comment whose time is later than the record's `created_at`. A card with no later comment stands last, before any pending contribution.
3. **DLC-FR-WQTB** While the turn that made the record shows a pending contribution, the card stands directly after that contribution, and not in the place of DLC-FR-XHEC. It is not a part of the live region of the contribution.
   - *Why:* the time changes each second, and a screen reader must not read each change.
4. **DLC-FR-IHFP** The card is one line with no border and no ground: a disclosure control, and the time of the work at its trailing end. The control has one mark for each task, in call order, and the summary. The control opens and closes the list of the tasks.
5. **DLC-FR-AGNI** While a task has not ended, the summary is the number of agents, then the number of tasks in each state that occurs, in words: `4 agents, 1 works, 1 is queued, 1 is done, 1 failed`. A message that waits for approval counts first, as `1 needs you`, in the accent text colour.
6. **DLC-FR-KZRM** When all tasks have ended, the summary is `4 agents worked on this`, then the number of tasks that failed, were cancelled, were interrupted, or were not sent. When no task started, it has the form of DLC-FR-AGNI. When all tasks are remote, the summary says `remote agents`.
7. **DLC-FR-OVHD** While a task has not ended, the time of the line counts from `created_at` to now, and updates each second. When all tasks have ended, it is the local clock time of `created_at` and of the last end, as `10:12 – 10:17`, with the day where the two days are different.
8. **DLC-FR-PBHT** The state word is `Queued`, `Working`, `Done`, `Failed`, `Cancelled`, `Interrupted`, `Waiting for approval`, `Needs input`, or `Not sent`. Each row shows its word, so the state is never carried by colour only.
9. **DLC-FR-SJXE** The marks are those of the project line (`PRL-project-line.md` PRL-FR-PFQB): `Working` is the mark of an agent, `Waiting for approval` the mark of the author, `Done` the mark of merged work, and `Failed` the mark of failed work. `Queued` and `Needs input` have the mark of work that waits. The other states have an empty mark.
10. **DLC-FR-UCPG** The list has one row for each task, in call order: the mark, the agent, the task title, the state word with its time, and the Cancel control. The parts of a row follow each other as text and wrap. They do not stand in columns.
11. **DLC-FR-NILP** The elapsed time of a working row counts from `started_at` to now and updates in place each second, as `Working 2:40`. An ended row shows the time from `started_at` to `ended_at`, as `Done in 1:05` or `Failed after 0:50`. A row with no start time shows no time.
12. **DLC-FR-BYLN** The list is closed at first. It is open while a message waits for approval, until the author closes it. An answer of the author to that message keeps the list open.
13. **DLC-FR-VFWA** Each row that has not ended has a Cancel control, which invokes "cancel delegated task". The line of an open list has a Cancel all control while a row is queued or working, which invokes "cancel delegation".
14. **DLC-FR-WRHX** A row opens to show the tool calls of the sub-agent, with their key inputs, and its result as plain text. A failed row states the reason in words.
15. **DLC-FR-NIPA** A failed cancel call shows an inline error on the card and changes no row.
16. **DLC-FR-CWYC** A result renders as plain text. The card renders no markup, link, or script from a result.

17. **DLC-FR-QZEB** A remote row shows the agent name with the word `Remote`, and `Background` when it runs as a background job. A row that needs input also shows the start of the question of the remote agent. The open detail shows the destination, each sent message with its brief and files, the full question, and the result.
18. **DLC-FR-HJNM** A message that waits for approval shows as a bordered card: the full brief, the destination, and each file with its size, with the buttons `Send` and `Do not send`. It shows without the row being opened, and also while the list is closed, with its row.
19. **DLC-FR-CTVA** A remote row shows the returned files without being opened. Each file has a `Save…` button, which invokes "save remote file". A file that is not fetched yet names the host that it comes from. A failed save shows an inline error.
20. **DLC-FR-XSFT** A remote row with returned files that are not kept states the number of these files and the reason, below the returned files (`../core/RDG-remote-delegation.md` RDG-FR-ODDD).
21. **DLC-FR-MRAE** A failed remote row states its cause in words, with the detail of the remote agent when it gave one.

## Wireframes

```
Gerald   Waiting for the agents…                                [ Stop ]
▸ ■■□▫ 4 agents, 1 works, 1 is queued, 1 is done, 1 failed          2:40

▾ ■■□▫ 4 agents, 1 works, 1 is queued, …   [ Cancel all ]           2:40
   ■ @arch Check the storage of refunds  Working 2:40  [ Cancel ]
   ■ @sec Find the security gaps  Done in 1:05
   □ @scribe Review the text of the API pages  Failed after 0:50
   ▫ @qa Write the test cases for partial refunds  Queued  [ Cancel ]

▸ ■■□■ 4 agents worked on this, 1 failed                   10:12 – 10:17
```

- Layout notes: the open detail of a row sits under its text and scrolls inside itself at a bounded height. In a narrow discussion, the text of each row wraps, and the time and **Cancel all** of the line go below its summary.

## UI contract boundary
- **Owned by the UI**: the card, its summary, its marks, its rows, the state words, the elapsed time, the open state of the list and of a row, the placement in the message list, and the inline cancel error.
- **Delegated to backend (abstract)**: `"list delegations"`, `"cancel delegated task"`, `"cancel delegation"`, and the event `"delegation changed"`, all owned by `../core/DLG-agent-delegation.md`, and `"approve remote message"`, `"refuse remote message"`, and `"save remote file"`, owned by `../core/RDG-remote-delegation.md`.

## Non-functional requirements
- Every control is reachable and operable from the keyboard.
- The card stays legible at the minimum window size the shell supports.
