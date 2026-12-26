# Run steering

**Spec code:** `RSG`

## Intent
Run steering is the part of an implementation run's region (per `GRU-graduation-runs.md`) where the author talks to the agent while a turn is live. It names the backend the live turn runs on, holds a composer that sends a message now or after the agent's current step, lists every message the author gave the run, and shows the permission requests that wait for the author. It makes a live turn something the author can direct, not only watch and pause. Out of scope: answering an escalation, which `GEA-graduation-escalation-answering.md` owns; and binding a backend to a stage, which `SET-project-settings.md` owns.

## Functional requirements
1. **RSG-FR-JKVA** While the run record holds a `live_turn`, the run steering part shows a **backend chip** as its first row (per `GRU-graduation-runs.md` GRU-FR-UEYS). It reads the stage and the backend: for example `Work · Claude Code`, or `Review · ACP · Gemini coder (WebSocket)`, with `A2A` in place of the transport for an A2A backend.
2. **RSG-FR-CHUQ** While `live_turn.steerable` is true, the region shows the **steer composer**, above the timeline of the run: a multi-line text field with the placeholder "Tell the agent what to change…", a **Send after current step** button, and a **Send now** button, which is the primary button.
3. **RSG-FR-ZRVF** **Send now** invokes "steer graduation turn" with the mode `interrupt`, and **Send after current step** with the mode `after_step`. Ctrl+Enter (Cmd+Enter on macOS) is **Send now**, and Shift+Ctrl+Enter (Shift+Cmd+Enter) is **Send after current step**.
4. **RSG-FR-SMOD** Both buttons are disabled while the trimmed text is empty or longer than 8000 characters, and while a send is outstanding. A counter shows the length once the text passes 7000 characters. A successful send clears the field.
5. **RSG-FR-PLXY** A refused send keeps the text in the field and renders the refusal inline under it, in words: the turn ended before the message could be sent, or this turn cannot take messages.
6. **RSG-FR-XAEI** While a live turn runs on a CLI and is not steerable, the region shows one muted line in the composer's place: steering needs an ACP or A2A backend, chosen for the stage in Project settings → Implementation. It shows no field and no button.
6. **RSG-FR-MOJT** While `live_turn.delivery` is `on_read`, the composer shows one **Send** button, which is the primary button, in place of the two buttons. **Send** invokes "steer graduation turn" with the mode `after_step`, and Ctrl+Enter (Cmd+Enter on macOS) is **Send**. A muted line under the field says that the agent reads the message at its next tool call.
7. **RSG-FR-FWUN** Each `queued` entry of the steering log renders under the composer as a pending row: the mode in words, `from <agent>` with the nickname of the default agent where the sender is `maintainer`, the first line of the text, and a **Withdraw** action that invokes "withdraw graduation steering".
8. **RSG-FR-ERBM** The region holds an **Author steering** section, collapsed by default, whose heading counts the entries. Each entry shows its time, its sender where it is the default agent, its mode, its state in words, the turn and pass it was given to, and its whole text, escaped.
9. **RSG-FR-OMHT** The region reloads the run when it receives `graduation-steering-changed` for the selected run, and updates the pending rows and the section from the reloaded record.
10. **RSG-FR-YKGB** Each pending permission of the run renders as a **permission card** above the composer: the heading "The agent asks for permission", the tool call's title and kind, its paths or command, and one button per option in the order the agent gave them.
11. **RSG-FR-VQDN** An option of kind `allow_once` or `allow_always` renders as a primary or secondary allow button, and an option of kind `reject_once` or `reject_always` renders as a reject button. Activating one invokes "answer graduation permission" with the request id and the option id, and disables the card's buttons until the answer settles.
12. **RSG-FR-GTLH** While a permission is pending, the run's condition line says that the run waits for the author's permission. An answer that the backend refuses because the request is no longer pending removes the card and shows one line that the request ended.
13. **RSG-FR-WBCO** While no `message` activity is newer than the newest `exchange` activity of the turn, the progress line shows that exchange activity's summary, for example that the agent pushed three commits to the exchange branch.

## Wireframes

```
│ "Editor scroll fix"  ·  stream: editor-work                       │
│ Working · pass 1 of 2                                             │
│ ┌ Pass 1 ─────────┐ ┌ Pass 2 · last ┄┄┐ ┌ Done ┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┐ │
│ └─────────────────┘ └┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┘ └┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┘ │
│ Work · ACP · Gemini coder (WebSocket)                             │
│ ┌ The agent asks for permission ─────────────────────────────────┐│
│ │ Run "pnpm test" · execute                                      ││
│ │ [ Allow once ]  [ Always allow ]  [ Reject ]                   ││
│ └────────────────────────────────────────────────────────────────┘│
│ ┌────────────────────────────────────────────────────────────────┐│
│ │ Tell the agent what to change…                                 ││
│ └────────────────────────────────────────────────────────────────┘│
│                     [ Send after current step ]  [ Send now ⌘⏎ ]  │
│  Queued after current step · "Also cover the empty case" [Withdraw]│
│ ▸ Author steering · 2                                             │
```

- Layout notes: the composer and the cards sit between the pass strip and the timeline, at the region's full width, so a request for permission is in view when the author selects the run. The composer's field grows to six lines and then scrolls. The cards and the pending rows do not push the action row off the region; the region scrolls.

## UI contract boundary

**Owned by the UI**: the backend chip wording, the composer, its keyboard shortcuts, its enablement and counter, the pending rows, the Author steering section and its collapsed state, the permission cards and their button styles, the condition wording, and the escaped rendering of every text.

**Delegated to backend (abstract)**:
- "steer graduation turn" (`steer_graduation_turn`), owned by `../core/RST-run-steering.md`
- "withdraw graduation steering" (`withdraw_graduation_steering`), owned by `../core/RST-run-steering.md`
- "answer graduation permission" (`answer_graduation_permission`), owned by `../core/GXD-graduation-execution.md`
- `get_graduation_run`

## Non-functional requirements
- The composer keeps its text when the run region re-renders after an event.
- Every button has an accessible name that includes its action, and the permission card is announced to assistive technology when it appears.
