# HLD conversion dialog

**Spec code:** `HCD`
**HLD:** FA-1, FA-9

## Intent
The dialog in which the author converts a project with HLD feature IDs (`../core/HLC-hld-conversion.md`). It shows what the conversion takes as a feature ID and what as a requirement ID, what it changes, and what it cannot convert. Nothing changes before the author confirms. Out of scope: a view that reviews links.

## Functional requirements
1. **HCD-FR-KTRA** The header menu of the HLD panel (per `HPN-hld-panel.md` HPN-FR-LGHI) holds **Convert HLD IDs…** while `load_hld_index` reports `legacyIds`. It opens the dialog, which invokes `"preview hld conversion (choices)"`.
2. **HCD-FR-PWNX** The dialog lists each ID with its title and a choice **Feature** or **Requirement**. A change of a choice reads the preview again.
3. **HCD-FR-MBGE** The dialog states the number of tickets, specifications, and HLD files that change, and it shows the link lines of each ticket before and after.
4. **HCD-FR-ZVQH** The parts that need no ticket show with a checkbox each, checked at first, with the text `A part that you clear shows as a gap`.
5. **HCD-FR-DJYS** IDs that the conversion cannot convert show with their reason, under `These IDs stay`.
6. **HCD-FR-RNLO** **Convert** invokes `"apply hld conversion (choices, rejected, basis)"` once. While it runs, the dialog shows that it works and takes no other action. **Cancel** closes the dialog and changes nothing.
7. **HCD-FR-EAWF** After the apply, the dialog shows the counts of what was written and each failure. A refusal shows its reason in the dialog, and `conversion_changed` reads the preview again.

## User stories
- As an author of a project that uses HLD feature IDs, I want to convert it one time, so that I do not map again.

## Wireframes
```
┌ Convert HLD IDs ───────────────────────────────────────────┐
│ FA-1  Self-service refunds        [Feature ▾]              │
│ TF-6.2 Latency                    [Requirement ▾]          │
│ Changes: 4 tickets · 7 specifications · 1 HLD file         │
│ #12  HLD: FA-1  →  From the HLD: Self-service refunds      │
│ Need no ticket (a part that you clear shows as a gap)      │
│ [x] Export                                                 │
│ These IDs stay: FA-9 (no title)                            │
│                                      [Cancel]  [Convert]   │
└────────────────────────────────────────────────────────────┘
```

## UI contract boundary
- **Owned by the UI**: the dialog, its choices, its checkboxes, and the report of the result.
- **Delegated to backend (abstract)**:
  - `"preview hld conversion (choices)"` and `"apply hld conversion (choices, rejected, basis)"` — owned by `../core/HLC-hld-conversion.md`.
  - `"load hld index"` — owned by `../core/HLI-hld-index.md`.

## Non-functional requirements
- The dialog reads well in the light and the dark theme, and the keyboard reaches each control.
