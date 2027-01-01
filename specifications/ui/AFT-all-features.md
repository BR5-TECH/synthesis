# All features

**Spec code:** `AFT`
**HLD:** FA-11

## Intent
A large project has more features than one line can name. The project line folds the features that need nothing from the author (per `PRL-project-line.md`), and this view holds them: every feature of the project, in the side of the Dashboard (per `DSD-dashboard-side.md`), with a search and a filter. Finished work is closed, so the open work is what the author sees first.

## Functional requirements
1. **AFT-FR-PTAK** The header of the side reads `Features` and states the count of the features and of the milestones.
2. **AFT-FR-YJUE** The view starts with the field `Find a feature` and the filter **Open**, **Needs you**, **Running**, and **All**, each with its count. **Open** is selected first, and holds each feature that is not merged. **Needs you** holds each feature with a task that is with the author or failed. **Running** holds each feature with a task that an agent works on.
3. **AFT-FR-DDWS** The features stand in groups: each milestone from the current one, in plan order, then **Finished milestones**, then **Not planned** for the features of the HLD with no plan. A group head states its name, `N of M merged`, and its due date. The work of a milestone that belongs to none of its features stands as one row in the group of that milestone, and the counts of this view count that row as a feature.
4. **AFT-FR-NQHM** The group of the current milestone is open. Each other group is closed, and its head opens and closes it.
5. **AFT-FR-VBCT** A row shows the mark of the state of the feature, its name, under it `N tasks · M merged`, and at its trailing end the state words of `PRL-project-line.md` PRL-FR-HFVU.
6. **AFT-FR-EOSI** In an open group, the merged features stand in one closed row `Merged N` after the others, under each filter but **All**.
7. **AFT-FR-KRGF** A group shows its first 20 rows, then `N more`, which shows the others in place. The same button then says `Show fewer` and hides them again.
8. **AFT-FR-HMXZ** While the field has text, the view shows each feature whose name holds that text, with no respect to case and to the filter, in its group, and every group with a match is open. With no match it says `No feature has this name.` **Escape** in a field with text empties the field, and the side stays open.
9. **AFT-FR-CUPL** Activating a row opens the feature in the side (per `RMP-roadmap-proposal.md` RMP-FR-VHAE), and **Back** returns to this view with its filter, its text, its open groups, and its scroll position. A feature of the HLD with no plan opens its HLD file in the side and the gaps of the HLD panel (per `HPN-hld-panel.md` HPN-FR-VMLU).
10. **AFT-FR-JWNE** The view shows what the project line reads, reads again with it, and takes its component filter.

## User stories
- As an author of a large project, I want to find one feature by its name, so that I do not search a long line.
- As an author, I want finished work to stay out of the way, so that I see what is open.

## Wireframes
```
┌ Features   124 in 6 milestones                                      ✕ ┐
│ [Find a feature                                                     ] │
│ [Open 77 | Needs you 3 | Running 3 | All 124]                         │
│ Beta   39 of 58 merged · due 31 Mar                                   │
│ ■ Card capture                                         4 wait for you │
│   5 tasks · 0 merged                                                  │
│ › Merged 39                                                           │
│ › GA   0 of 14 merged · due 30 Jun                                    │
│ › Finished milestones 3                                               │
└───────────────────────────────────────────────────────────────────────┘
```
- Layout notes: the field and the filter use the input and the segmented control of the design system.

## UI contract boundary
- **Owned by the UI**: the search, the filter, the groups, and the closed rows.
- **Delegated to backend (abstract)**: the data of the view belongs to the loaders of `PRL-project-line.md`.

## Non-functional requirements
- The view makes no call of its own.
