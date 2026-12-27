# Request tab

**Spec code:** `RQT`
**HLD:** FA-21

## Intent
The page of one request that came from outside the application (per `../core/FIN-factory-intake.md`). The author sees what was asked for and by whom, answers the questions of the agent where the source did not answer them, and reads the proposed work beside the talk. The author gives the Go on the card of the package, as for each other package. Out of scope: a list of all requests, because the decision inbox names what waits and the Comments panel lists each thread.

## Functional requirements
1. **RQT-FR-GJYX** The tab opens from the card and the row of a request question (per `DCC-decision-cards.md`, `INB-decision-inbox.md`), and from the row of its thread in the Comments panel. It is a Factory tab (per `TAB-tabs.md` TAB-FR-RHHY) with the id of the request as its subject. Its label is the title of the request.
2. **RQT-FR-IMEU** The tab reads `"get intake request (request_id)"` when it opens and on `"intake changed"`, `"factory changed"`, and `"map plan proposals changed"`.
3. **RQT-FR-ZUXA** The header shows the title, `From <name of the source>`, the date, and the state in words: `Gerald works on it` with the nickname of the slot agent, `Not finished` with the cause, `Has questions`, `Waits for your Go`, `Planned`, `Done`, `Declined`, or `Answered`.
4. **RQT-FR-KUGF** The body shows the text of the request as Markdown, read-only, and its links. A link opens in the browser of the system. An image that the text names on another computer is not loaded.
5. **RQT-FR-LJWZ** The section **Work** lists each piece of work with its kind, its title, its status in words, and its pull request. A row opens the tab of its item. With no work, the section is not shown.
6. **RQT-FR-MLWZ** The tab docks the Factory discussion of the surface `intake` with the request as its subject (per `FFL-factory-floor.md`). The questions and the plan proposal stand there. The review sheet of the proposal, with its **Go…**, shows over the text of the request, on the terms of `MPV-map-proposal-review.md` MPV-FR-ZQRE.
7. **RQT-FR-RWSB** A comment of the source shows with the name of the source and the word `External agent`, and never as a message of the author.
8. **RQT-FR-ZQCA** An unknown request shows `This request does not exist on this computer.` A failed read shows its message and **Try again**.
9. **RQT-FR-YWYL** The tab logs each open and each failed read through `LOG-logs.md`, with the id of the request and with no text.

## Wireframes
```
┌ [Request] <title>                                                                 ┐
│ <title>                                          │ Gerald                         │
│ From claude · 27 Dec · Has questions             │ claude · External agent        │
│                                                  │ │ <the request>                │
│ <the text of the request>                        │ Gerald                         │
│                                                  │ │ <answer>                     │
│ Links   github.com/…                             │ ┌ Question 1 of 2 ───────────┐ │
│                                                  │ │ ( ) …   ( ) …              │ │
│ Work                                             │ └────────────────────────────┘ │
│ defect  <title>   in review   pull request 12    │ [Ask about this request]       │
└──────────────────────────────────────────────────┴────────────────────────────────┘
```

## UI contract boundary
- **Owned by the UI**: the layout, the words of a state, the split, and the focus.
- **Delegated to backend (abstract)**:
  - `"get intake request (request_id)"`, and the event `"intake changed"` — owned by `../core/FIN-factory-intake.md`.

## Non-functional requirements
- The tab is operable by keyboard alone, and it reads well in the light and the dark theme.
