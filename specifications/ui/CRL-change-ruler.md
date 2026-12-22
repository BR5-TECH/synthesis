# Change ruler

**Spec code:** `CRL`
**HLD:** ST-4

## Intent
The change ruler is a thin column on the right of a scrolled comparison, next to its scrollbar. It shows where in the whole document the changes are: green for an addition, red for a removal. A reader of a long comparison sees at a glance how many changes there are and where they are, also when the changes are far outside the visible part. A click on the ruler takes the reader to that place. One ruler serves every surface that shows changes in a scroller: the Diff tab (`DFV-diff-viewer.md` DFV-FR-EQOM), the in-place review of a proposal (`DCR-draft-change-review.md` DCR-FR-BQNL), and the reading pane of an OpenSpec change, with its version comparison (`OCW-openspec-change-workspace.md` OCW-FR-ZOQJ). Each of those surfaces decides which of its rows are changes and of which kind; this spec decides how the ruler places, draws, and acts on them. Out of scope: the native scrollbar, which the ruler does not change, and the marking of the changes inside the content.

## Functional requirements
1. **CRL-FR-AYPU** The ruler is a column on the right of its scroller, outside the scroller and right of the scrollbar. It has the height of the scroller and stays in place when the content scrolls. The scrollbar is the native scrollbar, unchanged.
   - *Why:* inside the scroller the ruler would scroll away with the content, and over the scrollbar it would cover an overlay scrollbar.
2. **CRL-FR-DCWR** The ruler shows one mark for each run of adjacent changed rows of the same kind. The top and the height of a mark are the top and the height of the run in the rendered content, as a fraction of the full scroll height of the content, applied to the height of the ruler.
3. **CRL-FR-VKKC** A mark is at least 3 px high, so a change of one row stays visible in a long document.
4. **CRL-FR-CIIN** A mark of an added run is green (`--ok`), and a mark of a removed run is red (`--danger`). A mark of a changed run, which removes on one side and adds on the other, is red on its left half and green on its right half.
5. **CRL-FR-FBFM** The ruler shows a band over the part of the ruler that matches the visible part of the content. The band follows every scroll, however the scroll is driven.
6. **CRL-FR-BISG** A primary click on the ruler, outside a mark, scrolls the scroller so that the place in the content that matches the clicked height is in the middle of the visible part. The scroll stops at the start and at the end of the content.
7. **CRL-FR-FKPQ** A primary click on a mark scrolls the scroller so that the start of its run is 96 px below the top of the visible part, or as near to that as the content allows. A surface that gives its marks an action of their own does that action in place of this scroll.
8. **CRL-FR-JYVP** The ruler measures the content again after the content changes, after the layout changes, and after the scroller changes size. The marks agree with the rendered content no later than the next animation frame after the change.
9. **CRL-FR-FAQI** A scroller whose content holds no changed row shows no ruler.
10. **CRL-FR-YKXT** A ruler in **pointer** form is hidden from assistive technology and holds no focusable control. A ruler in **control** form makes each mark a button with the accessible name its surface gives it, reachable by keyboard.
    - *Why:* a large diff can hold hundreds of runs, and as many tab stops would block the keyboard; the native scrollbar is not a tab stop either.
11. **CRL-FR-HNFO** Where a surface scrolls an element inside the area the ruler stands beside, the ruler measures and scrolls that element, and its height is the height of that element.

## Wireframes
```
┌──────────────────────────────────────────────┬─┬─┐
│  58   58     ## Functional requirements      │ │▌│  ▌ green mark: added run
│  59    ·   − 1. **CHG-FR-01** Changes is…    │ │ │
│   ·   59   + 1. **CHG-FR-01** Changes is…    │▒│▐│  ▐ red|green mark: changed run
│   ·   60   +    own activity-bar toggle.     │▒│ │  ▒ band: the visible part
│  60   61     2. **CHG-FR-02** The panel…     │▒│ │
│                                              │ │▌│  ▌ red mark: removed run
└──────────────────────────────────────────────┴─┴─┘
                                     scrollbar ┘  └ change ruler
```
- Layout notes: the ruler is about 12 px wide and takes no width from the content beyond its own column. The band is a light tone that does not hide the marks under it. Marks sit on the band, not under it.

## UI contract boundary
- **Owned by the UI**: the ruler column, its measurement of the rendered content, the marks, the band, the scroll a click makes, and the two forms. The surface that carries a ruler owns which rows are changes, their kinds, and the names and actions of marks in control form.
- **Delegated to backend (abstract)**: none.

## Non-functional requirements
- A measurement does not hold up a scroll: a scroll moves the band only and measures nothing.
- The ruler works the same with an overlay scrollbar and with a scrollbar that always shows.
- The mark colours stay legible in the light and in the dark theme.
