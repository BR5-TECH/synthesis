# Delegation card

**Spec code:** `DLC`

## Intent
The card in a discussion that shows delegated work. The author sees which parts are done, which still work, and which failed, can stop one sub-agent or all of them, and can open a row to see what the sub-agent did. `../core/DLG-agent-delegation.md` carries the records.

## Functional requirements
1. **DLC-FR-MQMI** A discussion shows one card for each delegation record of the discussion, read with "list delegations" when the surface mounts and updated on "delegation changed", in every surface of the discussion.
2. **DLC-FR-XHEC** A card stands in the message list before the first comment whose time is later than the record's `created_at`. A card with no later comment stands last, before any pending contribution.
3. **DLC-FR-IHFP** The card has one row for each task, in call order. A row shows the nickname, the task title, the state as a word, and the elapsed time.
4. **DLC-FR-PBHT** The state word is `Queued`, `Working`, `Done`, `Failed`, `Cancelled`, or `Interrupted`. The word always shows, so the state is never carried by colour only.
5. **DLC-FR-NILP** The elapsed time of a working row counts from `started_at` to now and updates in place each second. An ended row shows the time from `started_at` to `ended_at`. A row with no start time shows no time.
6. **DLC-FR-AGNI** The card header shows how many sub-agents work now.
7. **DLC-FR-VFWA** Each queued or working row has a Cancel control, which invokes "cancel delegated task". The card has a Cancel all control while a row is queued or working, which invokes "cancel delegation".
8. **DLC-FR-WRHX** A row opens to show the tool calls of the sub-agent, with their key inputs, and its result as plain text. A failed row states the reason in words.
9. **DLC-FR-NIPA** A failed cancel call shows an inline error on the card and changes no row.
10. **DLC-FR-CWYC** A result renders as plain text. The card renders no markup, link, or script from a result.

## Wireframes

```
┌─ Delegated work · 2 working ─────────────────── [ Cancel all ] ┐
│ ▸ @arch    Map the billing area        Working    0:42 [Cancel]│
│ ▸ @sec     Check the auth feature      Done       1:05        │
│ ▸ @data    Analyse the storage area    Failed     5:00        │
│ ▸ @ux      Review the upload flow      Queued          [Cancel]│
└───────────────────────────────────────────────────────────────┘
```

- Layout notes: a row is one line, and its title truncates with an ellipsis. The open detail of a row sits under its line and scrolls inside itself at a bounded height.

## UI contract boundary
- **Owned by the UI**: the card, its rows, the state words, the elapsed time, the open state of a row, the placement in the message list, and the inline cancel error.
- **Delegated to backend (abstract)**: `"list delegations"`, `"cancel delegated task"`, `"cancel delegation"`, and the event `"delegation changed"`, all owned by `../core/DLG-agent-delegation.md`.

## Non-functional requirements
- Every control is reachable and operable from the keyboard.
- The card stays legible at the minimum window size the shell supports.
