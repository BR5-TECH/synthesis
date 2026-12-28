# Agent presence

**Spec code:** `GPR`
**HLD:** DR-2, FA-7, FA-14

## Intent
The default agent is present on each tab, not only on the Dashboard. One small control in the top chrome shows its name, says if it works, and counts what waits for the author. On another tab it opens the same conversation in a small window, so the author asks a question and stays where the work is. It replaces no thread of a tab. Out of scope: a second conversation, and a list of agents, which `AGT-agents.md` has.

## Functional requirements
1. **GPR-FR-PJDT** While a project is open, the trailing cluster of the top chrome holds the **agent control** (per `SNV-shell-navigation.md` SNV-FR-59): the mark of the default agent and its nickname.
2. **GPR-FR-NOBA** It has three states: **quiet**; **works**, while a turn of the Dashboard conversation runs; and **needs you**, with the count of the items of `"list factory inbox"` where it is not zero. A count above 99 reads `99+`. Works and needs you can show together.
2. **GPR-FR-NVWM** While the Dashboard conversation has a new message (per `DSH-dashboard.md` DSH-FR-LKHX), the control shows a dot, and its accessible name says `new message`.
3. **GPR-FR-EQEN** On the Dashboard, activating it opens what waits in the side (per `INB-decision-inbox.md`) where the count is not zero, and focuses the composer otherwise.
4. **GPR-FR-IADA** On another tab, activating it opens the **small window** under the control: the Dashboard conversation with its newest messages, its cards, and its composer. It is a floating overlay on the terms of `SNV-shell-navigation.md` SNV-FR-56.
5. **GPR-FR-WEHX** On a tab whose discussion column can show the Dashboard conversation (per `DDS-task-discussion.md` DDS-FR-BYRP), activating it shows that column with this view and opens no small window.
6. **GPR-FR-AAVO** The small window puts the document, the task, the change, or the run of the tab in the composer as the subject chip. The author can remove it.
7. **GPR-FR-GEPV** Its header holds **Open the Dashboard** and **Close**. A link in it opens its tab and closes the window. Text that is not sent stays in the conversation (per `CVP-conversation-presentation.md`).
7. **GPR-FR-ILUL** The View button of a diagram in the small window opens the diagram viewer overlay in place of the window (per `EDT-editor.md` EDT-FR-VKHL). When the author closes the viewer, the window opens again, with the focus in its composer.
7. **GPR-FR-QOLQ** The View button of a document card in the small window opens the document view in place of the window, on the terms of GPR-FR-ILUL (per `SDV-surface-document-view.md` SDV-FR-OTNY).
8. **GPR-FR-ORDX** Voice mode works in the small window as in the Dashboard. Closing the window does not end it (per `VOM-voice-mode.md` VOM-FR-BCRD).
9. **GPR-FR-KTBU** The accessible name of the control states the nickname, the state, and the count in words.
10. **GPR-FR-OOMZ** The control follows `"factory inbox changed"` and the turn events of the conversation. With no project open it is not shown.

## Wireframes
```
 …            [▣ Gerald ③] [theme]
              ┌ ▣ Gerald ───────────────── ↗ ✕ ┐
              │ Merged  Card vault        13:06 │
              │ You 13:20                       │
              │ │ Does this task change …?      │
              │ Gerald 13:20                    │
              │ No. It changes the form only.   │
              │ ┌─────────────────────────────┐ │
              │ │ [Card form, task ×]         │ │
              │ │ Message Gerald              │ │
              │ │ [attach]       [mic] [send] │ │
              │ └─────────────────────────────┘ │
              └─────────────────────────────────┘
```
- Layout notes: the small window is 420px wide and at most 70% of the window high. The count is a filled accent disc.

## UI contract boundary
- **Owned by the UI**: the control, its states, the small window, the subject chip, and focus.
- **Delegated to backend (abstract)**: `"list factory inbox"` and the event `"factory inbox changed"` — owned by `../core/DIB-decision-inbox.md`. The conversation uses the operations of `DSH-dashboard.md`.

## Non-functional requirements
- The control starts no turn and no poll.
