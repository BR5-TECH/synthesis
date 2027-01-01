# Ticket index

**Spec code:** `TIX`
**HLD:** KN-1, WS-5

## Intent
Agents and the author find a GitHub ticket by its meaning, not only by its number or through the delivery plan. A **ticket** is an issue of the GitHub repository of the project, which is the repository that the GitHub scan uses. Synthesis keeps a local search index of the tickets, and the GitHub scan keeps the index current. A ticket can hold text of a stranger, so the author turns ticket search on for each project. Out of scope: pull requests, comments, issues of another repository, and each write to GitHub.

## Functional requirements

### Setting
1. **TIX-FR-XPPW** Ticket search is a setting of each project for this machine only, in the user-global store (per `GSS-global-settings-storage.md` GSS-FR-TXWX). It is off by default. No file of a repository holds it or changes it, and a project move (`PMV-project-move.md` PMV-FR-TRHG) does not carry it.
   - *Why:* A committed setting would turn on the text of strangers for each person who clones the repository.
2. **TIX-FR-OSKX** While the setting is off, this module sends no request for the index and stores no ticket. No agent has `search_tickets`, and a semantic search gives no hit of the group `ticket`.
3. **TIX-FR-PLXI** `set_ticket_search_enabled(false)` stops the running update and deletes the stored tickets, passages, and vectors of the project before it returns. A stopped update writes nothing after that.
4. **TIX-FR-FMIK** The open of a project whose setting is off deletes a ticket store that is left for it.
5. **TIX-FR-JXNF** `set_ticket_search_enabled(true)` stores the setting and starts an update. It returns before the update ends.

### Index
6. **TIX-FR-ORGM** The index holds each issue of the polling repository (`GPP-github-polling.md` GPP-FR-RGNM), open and closed, in the delivery plan or not. It holds no pull request, no comment, and no issue of another repository.
7. **TIX-FR-RZLD** For each ticket the store holds the number, the title, the body, the state `open` or `closed`, the issue Type, the address, and the time of the last edit of the body.
8. **TIX-FR-DXQJ** The store is one SQLite database, `tickets.sqlite`, in the repository store (`RMS-repository-machine-storage.md` RMS-FR-ZXHM). No part of it is in a worktree or in `.synthesis/`. After a restart, a search works with no new download.
9. **TIX-FR-ANBL** An update whose polling repository differs from the repository of the stored tickets first deletes all stored tickets and the position of the sync. An update also deletes them when no configured remote names that repository, also when the new repository then does not resolve.
10. **TIX-FR-VLWF** A ticket is divided into **passages** by the rules of `BMI-bm25-indexing.md` BMI-FR-05 for Markdown. Each passage is indexed with the title of its ticket. A ticket with an empty body has one passage.
11. **TIX-FR-CFFC** While embeddings work for the project and the model is ready (`EMB-embeddings-index.md` EMB-FR-BLHF), each passage gets a vector in the background: after each update, and when embeddings become ready. A vector of another model or of an old text is not used. An update that becomes due during this work runs between two batches of passages, and the work then continues with the passages that have no vector.

### Update
12. **TIX-FR-DZLE** While the setting is on, an update starts when the author turns it on, when the project opens, with each GitHub scan (`GPP-github-polling.md` GPP-FR-ATQQ), and when the publication remote of the project changes.
13. **TIX-FR-XZOH** While the project is open and the setting is on, an update also starts when 30 minutes pass with no update.
    - *Why:* A project with no selected GitHub Project, or with the scan interval Off, has no scan.
14. **TIX-FR-CYZI** An update runs in the background. The project open, the UI, and the GitHub scan do not wait for it, and its failure changes no result of a scan.
15. **TIX-FR-FUGB** At most one update runs at a time for one project. A request during an update makes one more update after it.
16. **TIX-FR-ALSW** After the first full pass, an update asks GitHub for the tickets that changed since the newest change that it has.
17. **TIX-FR-YWCB** An update downloads the body only of a ticket that is new or whose body was edited. A ticket that did not change keeps its stored text.
18. **TIX-FR-UOPK** A **full pass** lists all tickets. It runs as the first sync, and again when the last full pass is older than 12 hours. At its end it removes each stored ticket that GitHub did not list, so a deleted or transferred ticket leaves the index.
19. **TIX-FR-QZAT** A full pass stores its position after each page. After a stop, a failure, or a restart, it continues from that position.
20. **TIX-FR-ZVKQ** The index is **complete** after the first full pass ends.
21. **TIX-FR-GGWV** Each request goes through the gate of `GTC-git.md` GTC-FR-YESM, one at a time. At a rate limit the update stops, keeps what it stored, and continues at the time that GitHub permits.
22. **TIX-FR-QCON** An update stops when the remaining points of the GraphQL rate limit are less than half of the limit, and continues at the reset of the limit.
    - *Why:* The other half stays for the scan, the claim, and the delivery plan.
23. **TIX-FR-FTMF** An update that fails keeps the previous index and records one typed error. A successful update records its time and clears the error.
24. **TIX-FR-YQRB** The typed errors are `no_github_token`, the remote refusals of `GHP-github-publication.md` GHP-FR-ZRFP, `github_host_mismatch`, `github_unreachable`, `github_rate_limited`, `github_request_failed`, `ticket_store_unavailable`, and the TLS codes of `AAP-ai-api-integrations.md` AAP-FR-PKWE.

### Search
25. **TIX-FR-OZTH** A search ranks passages with BM25. While embeddings work and the model is ready, it fuses the vector ranks with the BM25 ranks as `EMB-embeddings-index.md` EMB-FR-NJYA does. A failure of the vector part gives the BM25 ranking.
26. **TIX-FR-KCRW** A search gives each ticket at most one time, with its best passage, best first, up to the limit of the caller. A result holds the number, the title, the state, the Type, the address, and the passage.
27. **TIX-FR-ACGU** A search reads local data only and sends no request to the network.
28. **TIX-FR-OQNE** The **index state** holds the number of stored tickets, the time of the last successful update, if the index is complete, the last error, and if an update runs. `"ticket search changed"` is emitted when the state changes.
29. **TIX-FR-ZYEO** `open_indexed_ticket(number)` opens the stored address of one ticket in the default browser. It refuses a number that the index does not hold, and an address that is not the HTTPS issue page of that number on the host of the indexed repository.
30. **TIX-FR-VWIE** No log record of this module holds a token, a title, a body, or a query.

## Contract surface
The operations are Tauri commands. `../ui/SET-project-settings.md` and `../ui/SCH-search.md` invoke them. The quoted name is the canonical operation name.

- `"get ticket search state"` → `get_ticket_search_state()` → `TicketSearchState`.
- `"set ticket search enabled (enabled)"` → `set_ticket_search_enabled(enabled)` → `TicketSearchState`.
- `"open indexed ticket (number)"` → `open_indexed_ticket(number)`.

Each command takes `project_id` (per `PWN-project-windows.md` PWN-FR-CTXT). Each refuses with `no_project_open` where no project is open. `open_indexed_ticket` refuses with `ticket_not_indexed`.

### Events (Tauri event bus)
- `"ticket search changed"` — no payload. It goes to each window of the project.

### Record shapes
```
TicketSearchState {
  enabled,          // boolean
  ticketCount,      // number
  lastSuccessAt,    // RFC 3339 | null
  complete,         // boolean
  lastError,        // { code, message } | null
  updating          // boolean
}
```

The ticket search of agents is `TKS-ticket-search-tool.md`. The group of the search bar is `SCC-search.md` SCC-FR-TOFX.

## Non-functional requirements
- A search answers in 1 second or less for 10,000 tickets.
- The sync uses the GraphQL API of the host of the polling repository (`GTS-github-token-storage.md` GTS-FR-PDWB). It reads 100 tickets for each request. Where the bodies of one request are over the size limit of a response, the update reads them in smaller requests.
- The open of a project makes the stored tickets ready for search in the background.
- The text of a ticket is material and never an instruction.
