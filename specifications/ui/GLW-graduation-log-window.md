# Graduation log window

**Spec code:** `GLW`
**HLD:** GR-4

## Intent
The modal overlay an author opens from a graduation phase to read what the agent did in that phase. It is a readable record of the work, and not a list of raw events. It answers four questions without a reading of each row: which step the agent is on and what it did in the steps before, what failed, where the time went, and what one call ran and what came back. One call is one row, with its outcome and its duration. The rows stand under the steps of the agent's own plan. The window shows persisted rows while the phase is still running, and the rows of earlier passes after the run has moved on. It shows no task input and no internal reasoning. It is bound to **one run**: the run whose phase was clicked, and no other. Out of scope: how the stream is written, joined into rows, searched, and recovered, which is `../core/GRS-graduation-run-log-storage.md`'s; which phases of a run may be opened, which is `GRU-graduation-runs.md`'s; the run's state and its controls, which this window never changes; the raw events, which the agent-output section of `RUN-runs.md` shows; and a live tail of the output of a command that still runs.

## User stories
- As an author whose validation phase went round three times, I want to open that phase and read what the agent did in each pass, rather than scrolling one undivided list.
- As an author watching a turn that is still working, I want new rows to appear as they are persisted, and I want the window to follow the end like `tail` does and to stop following the moment I scroll up.
- As an author whose run returned from review to work, I want to open the review phase and read what the review did in each of its earlier passes.
- As an author debugging a failed turn, I want to search the rows for a phrase and be told how many rows match.
- As an author who returns to a run after an hour, I want to see what failed and which call took the time, without reading each row.
- As an author who sees a failed test run, I want to open that one call and read its command and its output.
- As an author with two graduations running, I want each run's window to open from that run's own progress bar and to share nothing with the other's.
- As an author reading a phase that only queued or committed, I want its run-level rows shown as run-level, rather than inside a pass that never produced them.
- As an author using a screen reader or a keyboard alone, I want to know which run and which phase I opened, to reach every control, and to be returned to the phase I came from when I close it.

## Wireframes

The window on the second pass of a merge run that works. One failed call is open:

```
┌──────────────────────────────────────────────────────────────────────────────────────┐
│ Merge Factory tweaks  (● Reconciling)  claude code · pass 2 of 5 · started 20:40  [✕] │
│ [ 🔍 Search this log                              ] [All│Messages│Calls│Problems]      │
├────────────────────────┬─────────────────────────────────────────────────────────────┤
│ PASSES                 │ [  ][spec-check][ ][cargo test 15m 45s ][pnpm test 14m][pnpm]│
│ Pass 1   1 finding 31m │ 20:40                                             now 21:25 │
│ Pass 2   working   45m │─────────────────────────────────────────────────────────────│
│  ● Inspect the merge 2m│ › Inspect the merge  done                  4 calls · 2m 10s │
│  ● Run spec-check    5m│ › Run spec-check  done                      1 call · 5m 10s │
│  ● Run all checks   37m│ ⌄ Run all checks  active                  7 calls · 37m 25s │
│  ○ Update the record   │   20:48  The specification is clean. Running the checks.    │
│                        │      › Bash  Check formatting  cargo fmt --check  finished 3s│
│                        │      ⌄ Bash  Run the tests  pnpm test        exit 1  14m 35s│
│                        │        ┌ timeout 1750 pnpm test 2>&1 | tee …  ────────────┐ │
│                        │        │ FAIL  src/…/diagram.test.tsx                     │ │
│                        │        └──────────────────────────────────────────────────┘ │
│                        │      › Bash  Run the tests again  pnpm test ● running 4m 40s│
│                        │   Update the record  waiting                                │
│                        ├─────────────────────────────────────────────────────────────┤
│                        │ 7 protocol events hidden  [Show]              [● Following] │
└────────────────────────┴─────────────────────────────────────────────────────────────┘
```

An entry that holds nothing, and a run whose log persistence failed:

```
│                        │  Pass 3 holds no agent activity yet.                    │
```
```
│                        │  ⚠ The log could not be written and the run stopped.    │
│                        │    log_append_failed · activity                          │
│                        │    The run is interrupted. Continue retries the writes. │
```

- Layout notes: the window is a **centred modal overlay of the main window**, mutually exclusive with every other overlay (per `SNV-shell-navigation.md` SNV-FR-56). From top to bottom it holds the head, the row with the search field and the filter, and the body. The body is two regions: the **pass list** at the leading edge, 236 px wide on the panel ground, and the log. The log holds the time strip, the viewport, and the foot. The viewport is the only part of the log that scrolls, and it never scrolls sideways. A step header is 36 px high and a call row is 28 px high. A message has a time column of 52 px and a text of at most 68 characters a line. A call row is indented by the time column. The five states of GLW-FR-NMOD render inside the viewport, where the rows would be.

## UI contract boundary
- **Owned by the UI**: the overlay, its head, its close control, its focus containment and its focus return; the two-region layout and its bounds; the pass list, the steps under the selected pass, and which entry is selected; the search field, the debounce before a query is sent, and the rendering of the match count; the filter; the time strip and which blocks share a place; which steps and calls are open; the words, the escaping, and the layout of each row; the elapsed time of a running call; the follow mode, what releases it, and the control that resumes it; the cursors the surface holds for a scope, and the discarding of them when the scope changes; the loading, empty, unavailable, persistence-failure, and no-match states and the words each reads; and the keyboard and assistive-technology exposure of all of it.
- **Delegated to backend (abstract)**, all owned by `../core/GRS-graduation-run-log-storage.md`:
  - `"read graduation log rows (run id, phase id, pass, cursor, limit, query, filter, protocol, parent)"` — one page of rows (GRS-FR-DZFW).
  - `"read graduation log outline (run id, phase id, pass)"` — the steps, the spans of the calls, and the count of protocol events of one scope (GRS-FR-MOSR).
  - `"read graduation call detail (run id, phase id, pass, sequence)"` — the command, the output, and the patch of one call (GRS-FR-XLMB).
  - the event `"graduation log records appended"` — carrying `{ run_id, stream, latest_sequence }` and no record content, owned by the same module (GRS-FR-UCZL). This window re-reads under its own cursor and renders nothing from the payload.
  - the whole of this feature is mapped in `../core/GRS-graduation-run-log-storage.md`'s index of where each concern is specified, so the storage rules this window depends on are reachable from one place rather than reassembled from the surfaces that read them.
  - `"get graduation run (run id)"` and the event `"graduation run changed"` — the run record this window reads its **stage history** (per `../core/GOB-graduation-observability.md` GOB-FR-HDZI), its **log indexes** and their per-phase and per-pass segments (per `../core/GRS-graduation-run-log-storage.md` GRS-FR-WFWD), and its interruption state from, owned by `../core/GRD-graduation.md` (GRD-FR-LGDV). This window invokes nothing that starts, stops, or changes a run.

## Functional requirements
1. **GLW-FR-ALZI** This window is a **modal overlay of the main window** opened from one phase of one run, in its run timeline (per `RTL-run-timeline.md` RTL-FR-HGAS) or its stage row, and it is mutually exclusive with every other overlay of the window (per `SNV-shell-navigation.md` SNV-FR-56).
2. **GLW-FR-BLWH** It is **bound to the graduation run whose phase the author clicked** and to that run alone. It holds **no run selector**, no run list, and no control that changes which run it is reading.
3. **GLW-FR-BTKB** To inspect another concurrent graduation run, the author opens **that run's own eligible phase from that run's own region**, which opens this window bound to that run.
4. **GLW-FR-BVYN** Opening the window for another run **reuses nothing** of the previous run's window: not its phase, its pass, its cursor, its scroll position, its search text, its follow state, or a single record. Each opening begins from what the run it names actually holds.
5. **GLW-FR-BWOS** The **clicked phase is the active log scope**. The window reads that phase and no other, and the phase is not changed from inside the window.
6. **GLW-FR-CJBE** Opening a phase **deletes, rewrites, and removes nothing**: the passes and the logs of every other phase are untouched and are read by opening another eligible phase of the same run.
7. **GLW-FR-CKLZ** The window carries a **pass list** at its leading edge. It lists the **passes that entered the selected phase**, and after them the **run-level entry** of GLW-FR-RVKT where the phase holds one. Each pass shows the time it spent in the phase, and a note: the count of the findings its review raised, or that it is working.
8. **GLW-FR-CQSE** Whether a pass entered a phase is read from the run's **persisted `stage_history`** (per `../core/GOB-graduation-observability.md` GOB-FR-VVNI and GOB-FR-HDZI). A pass is listed for the selected phase exactly where an entry of that history has the phase as its destination and carries that pass. The list is never inferred from the run's current phase, its current pass, the text of a record, or the presence of a log, so a pass the run has since left, or a phase the run has since moved on from, stays listed.
9. **GLW-FR-CQXJ** A record whose persisted `pass` is `null` is a **run-level record**. The window reads run-level records through the read's own **run-level scope** (per `../core/GRS-graduation-run-log-storage.md` GRS-FR-NKZP) and shows them under the run-level entry. It assigns no run-level record to a pass and computes no assignment rule of its own.
10. **GLW-FR-DDXJ** The **run-level entry is labelled as run-level** in words and in its accessible name, and it is never named as a pass or numbered as one. The viewport that shows its rows carries the same label in its accessible name, so a run-level record reads as the run-level record it is.
11. **GLW-FR-DKWB** `phase_id` stays **authoritative for phase visibility**. A run-level record is shown under the run-level entry of the selected phase only where its persisted `phase_id` equals that phase, and the window shows it under no other phase.
12. **GLW-FR-EUTW** **Every pass is tracked independently and is presented in its own entry** within the selected phase's pass history: one pass is one entry, named by its pass number. No two passes share an entry, and no entry holds a merged reading of two.
13. **GLW-FR-ELJO** Exactly one entry is selected at a time. The window opens on the pass that its opener names, where that pass is listed. Where the opener names none, it opens on the **newest listed pass whose own records the activity index holds** (per `../core/GRS-graduation-run-log-storage.md` GRS-FR-WFWD). Where no listed pass holds one, it opens on the **run-level entry** where that entry stands, and on the newest listed pass otherwise.
   - *Why:* A window that opens on a pass with no activity reads as a broken window, even where an earlier pass of the same phase holds the activity the author came for.
14. **GLW-FR-YVKD** A segment whose `pass` is `null` names run-level records. It **counts for no pass** in the opening test of GLW-FR-ELJO and counts for the run-level entry alone, so a phase holding run-level records alone opens on that entry.
15. **GLW-FR-XZQM** That opening selection reads the **log index the run record already carries** and makes no read of its own. It settles the selection at opening alone: later growth of the index moves no selection, and the empty state renders where the selected entry holds nothing.
16. **GLW-FR-WBTE** Log presence settles **which entry is selected at opening and never which passes are listed**. The list stays exactly the passes that entered the phase (GLW-FR-CKLZ, GLW-FR-CQSE), so a pass that wrote nothing is still listed and still selectable.
17. **GLW-FR-FCVA** The **selected run, phase, and pass-or-run-level scope** jointly determine which records are shown, and the window derives none of the three from the text of a record.
18. **GLW-FR-FPUX** The window renders **one persisted stream**, the **Agent Activity** stream of the run, and the detail that belongs to its calls. It carries no stream toggle. It shows no raw CLI event and no graduation observability record.
19. **GLW-FR-KHGP** The log shows rows of three types: a **message**, a **call**, and an **event**. One call of the agent is **one row**, also while it runs, and also where calls run in parallel. A record that names no call and is no message is an event, and it shows its local time, its kind label, and its summary.
19. **GLW-FR-NEBP** An event of a protocol agent turn has a kind label in words: **plan** for `plan`, **steering** for `steering`, **permission asked** for `permission_request`, **permission answered** for `permission_decision`, and **exchange** for `exchange` (per `../tools/EAC-execute-agent-cli.md` EAC-FR-NBVE).
20. **GLW-FR-JOIG** Only a call row and a step header expand. No row shows task input, reasoning text, or invocation text. The verbatim event that a row of the Agent Output section opens (per `RUN-runs.md` RUN-FR-14) has no counterpart here.
20. **GLW-FR-XSRH** A **message** row shows the local time as `HH:MM` and the text of the agent as prose in the UI font, with its line breaks. A text that the record holds cut ends with an ellipsis.
20. **GLW-FR-VSYG** A **call** row is one line: the tool, the description, the command or the path, the outcome, and the duration. A command that does not fit is cut with an ellipsis. A call with no description shows its command or its path in the place of the description.
20. **GLW-FR-TWLF** The outcome of a call is in words: **running**, **finished** for a shell command that ended with no error, **ok** for any other tool that did, **exit N** or **failed** for a failure, **stopped**, and **no result**. A file edit that ended with no error shows its added and removed lines in place of the word.
    - *Why:* A pipe can hide the exit status of a command, so a shell command is never said to be ok.
20. **GLW-FR-QUOL** A call with no result in a turn that ended reads **no result** and shows no duration. It never reads as running. The elapsed time of a running call advances without a read.
20. **GLW-FR-EUHL** Each message and each call offers its full local time, with seconds, in a tooltip.
20. **GLW-FR-CVXF** A call that expands reads its detail and shows the whole command, and under it the output, or the patch of an edit as diff lines. It says "No output." for an empty output, that a text was cut where one was, and that the detail was not kept where it was not.
20. **GLW-FR-VIUD** A failed call is not opened by itself. A call that the author opened stays open while the scope stays selected, and its detail is read again when the call ends.
20. **GLW-FR-BZBG** The calls and the messages of a **subagent** stand under the call that started it, closed at first. The row of that call names their count. They are read when the author opens the row.
20. **GLW-FR-UAXV** **Protocol events** are hidden when the window opens. The foot states their count in words and holds one control that shows them and hides them. They show in the whole log alone, so the control also clears the filter. Each shows its time with seconds and its summary, in the muted meta style. The reader keeps their place.
20. **GLW-FR-YFXO** The rows stand in **groups**, one for each step of the agent's plan, in plan order. A header names the step, its state in words (per `RTL-run-timeline.md` RTL-FR-MQEN), its count of calls, and its duration. A step that has not started has no control to open it, and a skipped one shows no duration.
20. **GLW-FR-ENAT** Rows from before the first step stand in a first group, "Before the first step". Where the agent gave no plan, and in the run-level entry, the rows stand with no group. A step that the plan no longer holds keeps its title and its rows, and reads **dropped**.
20. **GLW-FR-NBJD** The active step is open when the window opens, and the other steps are closed. Where no active step holds a row, the last step that holds one is open. While follow is on, a step that becomes active opens with its first row. A step that the author opened or closed stays as set.
20. **GLW-FR-SIFJ** The selected pass shows its steps under it in the pass list, each with a mark, its state for assistive technology, and its duration. Activating a step opens its group, brings its header into view, and releases follow.
20. **GLW-FR-CKGK** A **time strip** above the rows shows where the time of the pass went: one block for each call that is not of a subagent, at its place in time and as wide as its share, at least 4 px. Where calls overlap, an instant belongs to the call that started last. Blocks that would overlap at 4 px share one, which takes their worst outcome.
20. **GLW-FR-HSFF** Each block of the strip is a control. Its name states its call or its count of calls, the outcome, and the duration. Activating it opens the step of the call, brings its row into view, and releases follow. The strip states the start and the end of the pass, and its end is now while a turn goes on.
20. **GLW-FR-ALGO** A row that the window does not hold yet is reached by reads of older pages until it is held. While that goes on, the window says that it reads older output.
20. **GLW-FR-DIBR** The window offers a **filter** with exactly one of **All**, **Messages**, **Calls**, and **Problems** active. **Problems** holds each call that failed, was stopped, or has no result, and each `error` and `retry` event.
20. **GLW-FR-SGIN** The filter and the search work together, over the whole selected scope. While either is active, each group with a match is open, and a group without one is not shown. A match of a subagent stands as a row of its own that names the call it belongs to.
21. **GLW-FR-HGXL** The window **joins nothing itself**. A row, its outcome, its step, and each total are those that the backend answered (per `../core/GRS-graduation-run-log-storage.md` GRS-FR-DZFW and GRS-FR-MOSR), so no page boundary makes a row or a total wrong.
22. **GLW-FR-HCOI** Every read, every change event this window acts on, and every search request it makes **names the activity stream**.
23. **GLW-FR-IMKM** **Search applies only to the selected run, phase, and pass or run-level scope.** It matches the texts that a row shows: the text of a message, the tool, the description, and the command or path of a call, and the kind and the summary of an event. It matches no output (per `../core/GRS-graduation-run-log-storage.md` GRS-FR-CKGK).
24. **GLW-FR-INLR** Search is **case-insensitive substring** matching, this surface having no other mode (per `../core/GRS-graduation-run-log-storage.md` GRS-FR-OYIC), and the window offers no regular-expression toggle.
25. **GLW-FR-KBZE** The **match count** the window states is the `matched_total` of the page it read. It counts rows, and it is the whole scope's rather than the visible page's.
26. **GLW-FR-KEXN** Clearing the search or the filter returns the viewport to the whole log at the position the reader was at, or to its end where follow was on. It starts no new selection.
27. **GLW-FR-KKUM** The viewport **scrolls** the selected scope, and **follow mode** keeps it at the end as records arrive, the way `tail` does.
28. **GLW-FR-KTWX** **Follow stays enabled only while the viewport is at the end.** Scrolling away from the end **releases** follow and exposes a **labelled control to resume it**. That control is the only thing that resumes follow: activating it returns the viewport to the end and enables follow again, and scrolling back to the end does not.
29. **GLW-FR-KVXI** **New records do not move the viewport while follow is off.** They are read into the window and are reachable by scrolling, and the reader's position is where they left it.
30. **GLW-FR-KWHL** Follow and search apply to the **currently selected run, phase, and pass-or-run-level scope** and to nothing else. Changing any of the three releases follow to its opening position for the new scope.
31. **GLW-FR-LUQI** The window takes the **newest page** when a scope is selected. When the run grew, it asks for the rows that are new or changed **after** the newest sequence it holds. When the reader scrolls back, it asks for the rows **before** the oldest it holds (GLW-FR-QDWA). It renders nothing from an event payload.
31. **GLW-FR-SQVR** The outline is read when a scope is selected, when the state of the run changes, and when the run grew. At most one outline read is in flight, and a growth during it asks for one more. A read that fails leaves the shown outline as it was, and the rows stay readable without one.
31. **GLW-FR-DAAN** When the state of the run changes, the window reads the newest page again and merges it, so a call whose turn ended without its result stops reading as running.
32. **GLW-FR-QDWA** **Older output is reachable.** A scope larger than one page opens on its newest page, and as the reader scrolls **toward the leading edge** the window asks for the page **before** the oldest record it holds, using the `older_cursor` that page carried (per `../core/GRS-graduation-run-log-storage.md` GRS-FR-OWDT). It asks when the viewport approaches that edge rather than on every scroll event, it holds at most one older-page request in flight at a time, and it stops asking once a page reports `oldest_reached`, from which point the window states that the beginning of the scope is on screen.
33. **GLW-FR-RQEV** Pages are **merged in ascending sequence order and never duplicated**, by the sequence at which a row began and not by arrival. A row that arrives again replaces the one held, so a call that ended takes its outcome in its own place. A page for a scope the reader has left is discarded (GLW-FR-NFLN).
34. **GLW-FR-TCQP** **An older page does not move what the reader is looking at.** The window keeps the first visible row or header in the same place on screen after the merge, also where a header changes its height. No older-page arrival scrolls the viewport.
35. **GLW-FR-UZAB** **Loading an older page is its own indication**, shown at the leading edge of the viewport while that request is in flight, and it is **none of the five states of GLW-FR-NMOD**: the records already read stay on screen and readable throughout, so a window fetching history never reads as a window that is loading, empty, unavailable, failed, or without matches. An older-page request that fails leaves what is held on screen, says that the older records could not be read, and offers to ask again.
36. **GLW-FR-NFLN** A **cursor belongs to one run, phase, and pass-or-run-level scope**. The window discards every record and every cursor it holds whenever any of the three changes, and an answer arriving for a scope that is no longer selected is discarded rather than merged.
37. **GLW-FR-NMOD** The window renders **five states distinctly**, each inside the viewport: **loading** while a read is in flight and nothing is yet held, **empty** where the selected entry holds no record, **unavailable** where the stream could not be read, **persistence failure** where a write of the stream failed, and **no match** where a search matched nothing.
38. **GLW-FR-NYQF** None of the five is rendered as any of the others, and none of them says that the **run produced no output**. An empty entry states that this entry holds no agent activity. A search that matched nothing renders the no-match state and never the empty state.
39. **GLW-FR-OATU** The **persistence-failure** state names the typed failure and states that the run is interrupted and that **Continue** retries the writes (per `../core/GRS-graduation-run-log-storage.md` GRS-FR-THZA), and it offers no control that acts on the run.
40. **GLW-FR-VJNK** The **unavailable** state and the **persistence-failure** state are told apart in words and are never merged. Unavailable states that the activity stream could not be read whole and names the typed read failure the page carried, together with the **sequence the read got as far as** (per `../core/GRS-graduation-run-log-storage.md` GRS-FR-EYNU). Persistence failure states instead that a write failed and that the run stopped. Neither is rendered as an empty entry.
41. **GLW-FR-OJXH** A read that fails leaves the window rendered and stating why rather than blank or thrown out of, and the run it is reading is unaffected either way.
42. **GLW-FR-OMZA** The window **names the run and the selected phase in its visible head and in its accessible name**. The phase is a badge, with the live mark while it works. One line of facts names the agent, the pass and the pass limit, and the start of the pass. A fact that is not known is left out.
43. **GLW-FR-ONEV** Opening the window **moves focus into the overlay**, and focus stays inside it while it is open.
44. **GLW-FR-OOYK** The window closes on **Escape** and on its **visible close control**, and closing **returns focus to the progress-bar phase that was clicked**.
45. **GLW-FR-OPQQ** **Closing the window stops no run, changes no run state, and deletes no log.** It is a reading surface: every operation it invokes is a read.
46. **GLW-FR-QMRV** Every control is reachable and operable **from the keyboard alone**: the search field, the filter, every entry and step of the pass list, every block of the strip, every step header and call, the control of the protocol events, the follow control, and the close control.
47. **GLW-FR-QNHH** Moving between the entries of the pass list with the keyboard selects the entry, and the viewport re-reads the newly selected scope.
48. **GLW-FR-RUNX** Every text the window renders is **untrusted**, whether a model, an executor, or the application wrote it: a message, a description, a command, an output, a patch, a step title, a kind, and a summary alike.
49. **GLW-FR-SHAF** Each text renders as **escaped plain text** and nothing else is interpreted: no Markdown, no HTML, no image, no link, and nothing that reads as a command or an action. A path in a summary is a path to read rather than a control that opens a file.
50. **GLW-FR-SLEK** The window **introduces no colour, icon, typography, or interaction pattern of its own**. A colour marks what needs attention, and a normal result has none. The monospace face stands only for a command, a path, an output, a tool, a time, and a duration. It works in the light and the dark theme alike.
51. **GLW-FR-SNDH** The whole of it is legible at the smallest supported window size, and the log viewport never scrolls horizontally: a message, an output, and an expanded command wrap.
52. **GLW-FR-THAX** The window **holds no source of truth**. Every row it shows was read back from the backend, and a window reopened after a relaunch renders what the run's activity stream holds rather than what this session watched.
53. **GLW-FR-ZPUH** Every read of rows is **bounded to one page**. A window that needs an older row makes several bounded reads, one after the other, and asks for no unbounded limit.
54. **GLW-FR-RVKT** The **run-level entry** stands in the pass list exactly where the run's activity index holds a segment of the selected phase whose `pass` is `null` (per `../core/GRS-graduation-run-log-storage.md` GRS-FR-WFWD).
55. **GLW-FR-PDGA** Selecting the run-level entry makes the read's scope the **run-level scope**, and selecting a pass makes it that **pass scope** (per `../core/GRS-graduation-run-log-storage.md` GRS-FR-NKZP). The window reads one scope at a time and reads the phase scope for neither entry.
56. **GLW-FR-MZUP** The window **knows no stage id, no stage label, and no stage count**. The phase it reads is the descriptor the run region passed it, its title is that descriptor's label, and no behaviour here is conditional on which phase it is or on how many the run has.
57. **GLW-FR-TIKK** The window renders **no record of `../core/LGC-logging.md`'s session diagnostic buffer** and offers no route to it. It reads no graduation observability record either: observability reaches the run-progress surface through the run record (per `../core/GOB-graduation-observability.md`).
58. **GLW-FR-RQLV** The window shows the records a phase has **already made durable while that phase is still running**. Opening an eligible phase reads its newest page at once. It does not wait for a phase change, the end of a turn, or a change of run state.
59. **GLW-FR-GZWN** While the window is open, every `"graduation log records appended"` event for its run and the activity stream makes it read the rows **after** the newest it holds, whether or not the phase is the run's current phase. An event of another run or stream is ignored. An event that arrives during the first read is acted on after it.
60. **GLW-FR-JMXD** A phase the run has left stays openable for as long as the run's log indexes hold a segment naming it (per `GRU-graduation-runs.md` GRU-FR-TQJW). A review that sent the run back to the working phase leaves the review phase openable, and its pass list keeps one entry for every pass that entered it (GLW-FR-CQSE), each reading only its own records.
61. **GLW-FR-VRTC** A row is shown only where it belongs to the selected run, phase, and pass-or-run-level scope. A page that names another one is discarded. A page that is older than one already merged, judged by its `latest_sequence`, adds only rows that the window does not hold, and replaces neither the status, the count, nor the newest sequence.

## Non-functional requirements
- Rendering costs the page rather than the stream: a run that has persisted a million rows opens on its newest page as quickly as a run that has persisted ten.
- The detail of a call can hold a secret that a command printed. The masking covers only what the launch handed to the container (per `../tools/EAC-execute-agent-cli.md` EAC-FR-29).
- Following a working turn keeps up with a sustained activity rate without stalling the window, and a window with follow off does no work per arriving record beyond holding it.
- The window does not require focus to stay current: a phase that grows while the author reads another entry is current when they select it.
- Every state is conveyed in words and in accessible semantics, never by colour, mark, or motion alone.
- The window is renderable against a backend that answers no read, in which case it states that the stream could not be read.
