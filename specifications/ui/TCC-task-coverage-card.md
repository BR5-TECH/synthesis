# Task coverage card

**Spec code:** `TCC`
**HLD:** FA-19, FA-11

## Intent
The place where the author sees if the change requests of a feature are enough for its ticket, and what is missing. The card shows on the feature tab and on the change request tab, and a line on the Dashboard names the features whose check is old. The result is advice: the card offers no approval and disables nothing. The card judges the change requests and never the form of a ticket. Out of scope: the check itself (`../core/TCV-task-coverage.md`).

## Functional requirements
1. **TCC-FR-FGIJ** The **coverage card** of a feature shows in the outline of the feature tab of a feature in the plan, after its change requests (per `RMP-roadmap-proposal.md`), and in the list column of the change request tab, after the rows and the create button (per `CRA-change-request-approval.md`). It shows where the feature has a change request or a result.
2. **TCC-FR-MCAW** The card shows the name `Task coverage`, one status badge, and the time of the check. The badge reads `tasks are enough`, `1 gap` or `N gaps`, or `ticket is too long`. The first has the ok tone and the others the warning tone. With no result, the card shows `Not checked`.
3. **TCC-FR-WGZE** An old result shows the badge `old` beside the status, and the line `The ticket or a change request changed after this check.`
4. **TCC-FR-MXDP** The card shows the count line `N of M requirements covered`, and one row for each requirement that is `partial` or `not_covered`: its id, its title, its state in words, and what is missing. An other requirement shows its text and no id.
5. **TCC-FR-RBNZ** The card starts with the first five gaps, and the line `and N more gaps` where there are more. **Show all** shows each requirement, the covered ones with their sources and their evidence. **Show gaps only** goes back.
6. **TCC-FR-VKMZ** The card names each unused change request in the line `Serves no requirement: <name>`, and each item that is not judged in the line `No change request to check: <name>`.
7. **TCC-FR-BSGM** Where a result holds other requirements, the card says `N requirements found by the agent in the text.` Where the agent gave `asks_nothing`, it says `N entries ask for nothing, as the agent read it.` Both are facts, in the muted tone. The card names no form that a ticket lacks, and asks for none.
8. **TCC-FR-GLYR** The action of the card reads **Check with @<agent>…**, and **Check again with @<agent>…** where a result exists. `<agent>` is the agent of the `planning` slot. It opens the change request tab of the feature with its composer focused and a text in an empty composer that asks for the check. It sends nothing.
9. **TCC-FR-PNFF** While at least one result is old, the Dashboard shows one line under the HLD line of `FRG-factory-region.md`: `Task coverage is old:` and the name of each feature, at most three, then `and N more`. A name opens the feature tab of its feature. The line has no warning tone, and it goes when no result is old.
10. **TCC-FR-BDGU** While a component is selected, the line of the Dashboard names only the features of that component (per `FRG-factory-region.md` FRG-FR-YHJH).
11. **TCC-FR-CAHA** Each surface reads the results when it opens and on each `"factory changed"`. Before the first answer, the surface shows no card. A read that fails keeps the last results, and shows no card where there was none.
12. **TCC-FR-XISE** A key that is pressed while the focus is in the card is no key of the surface around it, so `A` approves no change request (per `CRA-change-request-approval.md` CRA-FR-WMAS).
13. **TCC-FR-PCCX** A press of the action and an open of a feature from the line log their feature id, and no text.

## User stories
- As an architect, I want to see which scenarios no change request covers, so that I correct the set before I create the tasks.
- As an architect, I want to see that a check is old, so that I do not trust it after I changed the ticket.

## Wireframes
```
┌ Task coverage ───────────────── 2 h ago ┐
│ [2 gaps] [old]                          │
│ The ticket or a change request changed  │
│ after this check.                       │
│ 5 of 7 requirements covered             │
│ S2.1  a refund above the limit waits    │
│       not covered                       │
│ AC3   the decision records the agent    │
│       partial · no time in the record   │
│ Serves no requirement: Rename the panel │
│ [Show all] [Check again with @planner…] │
└─────────────────────────────────────────┘
Dashboard: Task coverage is old: Card capture, Refunds and 1 more
```
- Layout notes: the card takes the width of its column, down to 180px, and wraps its text, the text of the action too. Ids use the monospace face. The states show as words, never by colour alone.

## UI contract boundary
- **Owned by the UI**: the card and its words, the filter of the rows, the draft text of the action, and the line of the Dashboard.
- **Delegated to backend (abstract)**:
  - `"load task coverage"` — owned by `../core/TCV-task-coverage.md`.
  - `"get factory state"` and the event `"factory changed"` — owned by `../core/FOR-factory-orchestrator.md`.

## Non-functional requirements
- The card reads no ticket and computes no result.
