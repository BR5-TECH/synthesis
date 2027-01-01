# Search

**Spec code:** `SCH`
**HLD:** WS-5

## Intent
A single, universal search box available from every screen at all times. Two presentation levels: a lightweight overlay below the search input for fast jump-to-result, and a full results tab in the main viewport for the complete result set. One input, no separate command palette. A small cluster of toggles inside the input decides how the query text is interpreted. The default **Semantic** mode ranks specifications, documents, tasks, and, while ticket search is on, GitHub tickets by relevance through the project's indexes. The three literal modes match the text of every project file, and their results stream in as the backend finds them, in the order the project is walked. Results never rearrange under the cursor. Out of scope: filters over the streamed result set in the overlay — those belong to the full results page.

## User stories
- As a user, I want to find any entity from any screen by typing into one input so that I never need to learn multiple discovery surfaces.
- As a user with a long result set, I want to escalate from the overlay to a full results page so that I can scroll, filter, and keep navigation context.
- As a user searching for a symbol rather than a word, I want to switch the query into regular-expression mode without leaving the input so that one box serves both kinds of search.
- As a user who knows what a decision is about but not the words it uses, I want the search to find the specifications, documents, and tasks that mean the same thing, so that I find them without guessing their wording.

## Wireframes
```
┌──────────────────────────────────────────────────────────────────────┐
│ [≈][Aa][aA][.*]  find me                                             │  ← universal search input
└──────────────────────────────────────────────────────────────────────┘
┌──────────────────────────────────────────────────────────────────────┐
│ ▾ Artifacts                                                          │
│    Skill                                                             │
│      onboarding.md            .claude/skills/onboarding.md           │
│        12│ …steps to find me before the first run…                   │
│    Spec                                                              │
│      SCH-search.md            specifications/ui/SCH-search.md        │
│         3│ …a single universal box to find me from anywhere…         │
│ ▾ Files                                                              │
│      main.rs                  src/main.rs                            │
│        87│     // find me: the walker starts here                    │
│                                                        [View all results] │
└──────────────────────────────────────────────────────────────────────┘
```
- Layout notes: the four query-mode toggles sit inside the input, at its leading edge, ahead of the text caret — `≈` Semantic, `Aa` case-insensitive literal, `aA` smart-case literal, `.*` regular expression — with exactly one rendered active. The wireframe shows a literal-mode result set; a Semantic result set has the Artifacts (Spec only), Documents, Tasks, and Tickets groups, and each result shows its chunk text under it with no line number. The line of SCH-FR-LJOM sits under the groups. The overlay hangs directly below the input and is at most as wide as it. Each result is one line for the file — name and project-relative path — with the snippet line indented beneath it, prefixed by its line number; a result that matched only on its path has no snippet line. Group headers carry the collapse control. "View all results" sits at the bottom right.

## UI contract boundary
- **Owned by the UI**: search input rendering and focus management, the key that opens and closes the overlay and the arrow-key movement between its results (SCH-FR-BMTH, SCH-FR-MWBM), the query-mode toggle cluster and which mode is active, the typing debounce that decides when a search is dispatched, overlay rendering and dismissal, accumulation of streamed hits and their ordering, full results tab rendering, group collapse state, snippet rendering, click-through routing, and the filter UI on the full results page.
- **Delegated to backend (abstract)**: `"start search (query, mode, scope)"` and `"cancel search (search id)"`, together with the events `"search results"` and `"search ended"` that stream hits and announce termination, the hits of the conversation included — all owned by `../core/SCC-search.md`. A document hit opens through `"list documents"` (owned by `../core/DCL-documents-collection.md`), a task hit through `"open task (id)"` (owned by `../core/DRS-task-storage.md`), and a ticket hit through `"open indexed ticket (number)"` (owned by `../core/TIX-ticket-index.md`). The active query mode is persisted through `"load app preferences"` and `"save app preferences"` (owned by `../core/GSS-global-settings-storage.md`). Stubs may stream canned hits during the walking skeleton.

## Functional requirements
1. **SCH-FR-01** A universal search input is rendered in the top chrome of the main window and is always visible (see `SNV-shell-navigation.md` SNV-FR-01). It cannot be hidden or gated behind a hotkey.
2. **SCH-FR-02** As the user types, an overlay appears below the input showing results grouped by entity type, populated by the streamed hits of the dispatched search (SCH-FR-15, SCH-FR-16).
3. **SCH-FR-03** Result groups in v1 are, in this order: the conversation (SCH-FR-WAPP), Artifacts (split by subtype — Skill, Agent, Prompt, Spec, Flow, Architecture, Instructions, Scenario, Scratchpad), Documents, Tasks, Tickets, Playbooks, Workstreams, Roles, Runs, History matches, and Files. The Artifacts subtypes are exactly the built-in artifact types of `../core/ASC-artifact-scanning.md` ASC-FR-02 other than Document; the Files group holds matches in files carrying no artifact type and in files of the Document type.
4. **SCH-FR-04** Empty result groups are hidden from the overlay and from the full results page. A group appears when its first hit arrives and is never rendered ahead of one.
5. **SCH-FR-05** Each group is collapsible (overlay and full page).
6. **SCH-FR-06** At the bottom right corner of overlay, is a "View all results" button that opens a full results page.
7. **SCH-FR-07** The overlay is dismissed by any of: selecting a result; pressing Escape (focus remains in the search input); clicking the "View all results" button; a pointer-down anywhere outside both the search input and the overlay (anywhere else in the top chrome or the main viewport); or the search input losing keyboard focus. A pointer interaction inside the overlay — collapsing a group, scrolling the result list — keeps the overlay open; the overlay closes only on the dismissal triggers listed here.
8. **SCH-FR-08** Submitting the query (Enter) or activating an "open full results" affordance opens a Search results tab in the main viewport with the same grouping, and that tab dispatches its own search over the same query and mode with `scope = full` (SCH-FR-18) rather than inheriting the overlay's capped result set.
9. **SCH-FR-09** Clicking a result routes to where its target entity lives. The routes are:
   - Message of the conversation → the Dashboard at that message (SCH-FR-WAPP).
   - Artifact in standalone edit context → Editor.
   - Artifact in flow context → Flow.
   - Flow artifact → Flow.
   - Workstream → Project panel filtered to that workstream.
   - Run → Runs (bottom panel).
   - History match → History viewer scoped to that entity.
   - File → Editor, opened as a plain text file (per `ESH-editor-source-files.md` ESH-FR-ATDS).
   - Document → the tab the Documents panel opens for it, by the document id: the Editor tab of its project path or its viewer tab (per `DPN-documents-panel.md` DPN-FR-CDFO and `TAB-tabs.md` TAB-FR-UEKW).
   - Task → its New Artifact tab, opened as the Tasks panel opens it (per `DRP-tasks-panel.md` DRP-FR-09).
   - Ticket → its page on GitHub in the default browser, through `"open indexed ticket (number)"`.
10. **SCH-FR-10** The full results page exposes filters over the result set by owner, author, role, workstream, playbook, source, target, tags, lifecycle status, and custom fields. The overlay does not expose these filters.
11. **SCH-FR-11** Navigation from a result on the full results page preserves the tab so the user can return to the same query via Back / tab focus.
12. **SCH-FR-12** Four query-mode toggles sit inside the search input at its leading edge — Semantic, case-insensitive literal, smart-case literal, and regular expression — of which exactly one is active at any moment. Activating one deactivates the other three; there is no state in which none is active. The active mode is what the dispatched search carries as its `mode` (SCH-FR-15).
13. **SCH-FR-13** The active query mode is user-global and survives relaunch: it is read from `"load app preferences"` when the search input mounts and written through `"save app preferences"` whenever the user changes it (per `../core/GSS-global-settings-storage.md` GSS-FR-21). A user who has never chosen one starts in Semantic.
14. **SCH-FR-14** Changing the active query mode while a query is present re-dispatches that query immediately in the new mode, without waiting for the typing pause of SCH-FR-15, because the change is a deliberate click rather than a keystroke in progress.
15. **SCH-FR-15** The overlay dispatches `"start search (query, mode, scope)"` only after the user has stopped typing for a short interval; every keystroke restarts that interval, so a burst of typing dispatches one search rather than one per character. A query edited down to empty dispatches nothing, cancels any search in flight (SCH-FR-20), and leaves the overlay empty.
16. **SCH-FR-16** Hits from `"search results"` render as their batches arrive, ordered by the `ordinal` each hit carries (per `../core/SCC-search.md` SCC-FR-10). A result already rendered never changes position as later batches arrive, so the list grows downward under a stable reading position.
17. **SCH-FR-17** A result is one entry per matching file, showing the file's name, its project-relative path, and — for a content match of a literal mode — the line number and text of its first match. A result that matched only on its path (`match_kind = "name"`) shows no snippet line. The overlay shows no match count.
18. **SCH-FR-18** The overlay dispatches its search with `scope = capped` so typing stays cheap, and the Search results tab dispatches with `scope = full`. Dismissing the overlay after the tab has opened does not affect the tab's search.
19. **SCH-FR-19** The overlay shows an empty state only after `"search ended"` has arrived for its search with no hits. While a search is still running and has produced nothing yet, it shows an in-progress state rather than claiming there are no results.
20. **SCH-FR-20** Dismissing the overlay (SCH-FR-07) cancels the overlay's in-flight search through `"cancel search (search id)"`. A Search results tab's search is cancelled only when that tab closes, so a full sweep started from the overlay survives the overlay closing.
21. **SCH-FR-21** When `"start search (query, mode, scope)"` returns the typed `"invalid query"` error — a regular expression that does not compile (per `../core/SCC-search.md` SCC-FR-06) — the overlay renders that error in place of the result groups and keeps the query and the active mode intact so the user can correct the pattern in place.
22. **SCH-FR-LTSO** In Semantic mode the overlay and the Search results tab show only the conversation, the Spec subgroup of Artifacts, Documents, Tasks, and Tickets (per `../core/SCC-search.md` SCC-FR-UYZW). Each result shows its name, its path, and the matching chunk as its snippet, with no line number.
22. **SCH-FR-WAPP** The first group is **Conversation with** and the nickname of the default agent. Each result is one message of the Dashboard conversation: its day, who wrote it, its topic, and its snippet, the newest first. Activating it opens the Dashboard at that message (per `DSH-dashboard.md` DSH-FR-IIZX).
22. **SCH-FR-XNFR** The last row of the overlay reads `Ask` with the nickname and the query. Activating it, or **Cmd+Enter** (**Ctrl+Enter** off macOS) in the input, closes the overlay and asks the query on the Dashboard (per `DSH-dashboard.md` DSH-FR-EWBC). An empty query asks nothing.
22. **SCH-FR-JBWZ** After a result of the conversation opened, the query stays in the input, and the next open of the overlay shows the same results.
23. **SCH-FR-RAAU** A Document result shows the document's file name and its path. A Task result shows the task's name and its folder in the tasks tree. A Spec result shows the file name and its project-relative path, as in the literal modes. A Ticket result shows the ticket's title and its `#<number> · <state> · <Type>` line.
23. **SCH-FR-LJOM** When `"search ended"` carries `ticket_index` (per `../core/SCC-search.md` SCC-FR-WQTR), the overlay and the Search results tab show one line. It says that the ticket index is not complete, that its last update failed, or both, as each applies, and it gives the time of the last successful update.
24. **SCH-FR-IESG** Semantic mode shows no error and no special state when embeddings are off or not ready; its results then carry the BM25 ranking (per `../core/SCC-search.md` SCC-FR-DBBK).
25. **SCH-FR-BMTH** ⌘K on macOS and Ctrl+K on Windows and Linux open the overlay while it is closed and close it while it is open, from every surface of the main window. A key that a focused terminal keeps goes to its session instead (per `TRM-terminals.md` TRM-FR-RFVP).
26. **SCH-FR-PGIB** When the overlay opens by the key of SCH-FR-BMTH or by a click anywhere in the search input's box, the keyboard focus goes to the search input, so typed text goes into the query and not into the surface that had the focus.
27. **SCH-FR-MWBM** In the overlay, Down in the search input moves the focus to the first result. On a result, Down and Up move the focus to the next and the previous shown result, past group headers and collapsed groups. Up on the first result moves the focus back to the input. Enter on a focused result opens it (SCH-FR-09).

## Non-functional requirements
- The typing pause before dispatch is short enough to feel immediate on a deliberate query and long enough that ordinary typing speed dispatches once; it is an implementation choice of the order of a couple of hundred milliseconds.
- Rendering a streamed batch must not reflow the groups already on screen; the overlay appends within groups rather than rebuilding.
- Overlay results render as they stream, so the first result is visible well before the search ends; the overlay never waits for `"search ended"` to paint.
- The overlay's height is bounded and scrolls internally; scrolling it does not dismiss it (SCH-FR-07).
- The query-mode toggles are pointer targets in the same size class as the other top-chrome controls and are reachable by keyboard from the input. Each toggle has an accessible name that names its mode.
