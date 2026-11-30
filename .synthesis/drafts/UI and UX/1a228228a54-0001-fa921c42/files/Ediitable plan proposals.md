## Intent

When agent makes a proposal to create or modify a ticket using delivery plans - the form we show in UI should allow user to edit the tickets and its fields in place. User, sometimes, might want to tweak it a little bit without iterating via agent.

Scope: the rows of a plan proposal in the review sheet (`MPV-map-proposal-review.md`): `create_issue`, `modify_issue`, and the draft row (`new_draft` in MPR and MPV, `new_change` in the PPT description; do not rename it here). Out of scope: milestone rows of `Milestones in Projects` (the field model must allow them later), edits after accept, adding or deleting rows by hand, editing the agent's rationale, and edits that the agent can see before accept. 

## User journey

- User opens the review sheet of a proposal. A `pending` row shows an **Edit** control on each editable field.
- User changes a title, a body, a label, or another field. The row shows an **Edited** mark, and the detail shows the edited value against the value that the issue has now.
- User changes his mind. **Revert** on a field, or **Revert row**, brings back the agent's value.
- User presses **Accept**. The edited values go to GitHub (or to the new draft). The row shows `Applied to GitHub`, with the **Edited** mark.
- Agent sends an update that changes a row that User edited. The sheet redraws the row with the agent's new values and says that the edit was discarded.
- User edits a `modify_issue` row until nothing is left to change. **Accept** stays available, writes nothing, and the row shows `No change applied`.
- User rejects a row. The edit is dropped. To edit it again, User does **Undo** first.

## Requirements

- **Editable rows.** Only a row in the state `waiting` (status `pending`) can be edited. A `rejected` row is edited after **Undo**. An `applying`, `accepted`, or `failed` row is not editable.
- **Editable fields.** `create_issue`: title, body, Type, milestone, parent, labels. `modify_issue`: title, body, Type, milestone, parent, labels (add and remove), Status, and the close state (`none`, `completed`, `not_planned`). The author can change a field that the agent did not change. A draft row: name and prompt. Not editable: row kind, row `key`, issue number, the values before, `baseUpdatedAt`, and `blockedBy`.
- **Pickers, not free text.** Type, milestone, labels, and Status are chosen from the lists of the plan read cache. No label is created. A parent is a plan issue or an earlier `create_issue` row of the same proposal, never the row itself and never a cycle. A title and a draft name cannot be empty.
- **Local edit.** An edit is held in the shared state of the tab (MPV-FR-CZDO) and is a draft of the row. It writes nothing to the proposal record, to GitHub, and to the log, adds no comment, and starts no agent turn. It is lost when the tab reloads or closes. It is not shown in another window. Closing the sheet keeps the edits while the tab lives.
- **Commit and cancel.** A field edit commits on **Enter** or on leaving the field. **Escape** in a field in edit cancels that field edit and does not close the sheet (it changes MPV-FR-PBAD for this case). Every control has a label and works by keyboard alone. A change of the **Edited** mark is announced. The mark is not shown by colour alone.
- **Body.** The body is edited as Markdown text in a text area. The body diff (MPV-FR-ZFDO) shows the edited body against the body that the issue has now (or none for a new issue), typeset as before. Code blocks and Mermaid stay as source.
- **Edited mark and revert.** A row with an edit shows **Edited**, and each edited field shows its own mark. The sheet keeps the agent's values. **Revert** on a field and **Revert row** bring them back. An edit that equals the agent's value is not an edit.
- **Derived state.** The sheet computes again from the edited values: the operation badge (a close with `not_planned` is `withdrawn`), the field changes, the `Waiting for its parent` state of a row and of its children (MPV-FR-FUQG, MPV-FR-YEIH), and the summary. A field of a `modify_issue` row whose new value equals its value before leaves the row (MPR-FR-GKOL).
- **No-change row.** A `modify_issue` row with no field left can still be accepted. Accept sends no request to GitHub. The row becomes `accepted` with no applied change and shows `No change applied`. The follow-up tells the agent that the row had no effect.
- **Accept path.** `accept map plan row` gets an optional `edits` argument: the edited fields of the row. Edit values are validated again at accept, before any write, with the rules of MPR-FR-NGSK and MPR-FR-GOHN (`label_unknown`, `status_unknown`) and a new typed error `field_invalid` for a bad value, a bad parent, or an empty title. A refusal changes no row. The row stays `waiting`, and the error shows beside it with the draft kept. A valid edit is applied through the same GDP path as an unedited row, and `baseUpdatedAt` stays the proposal value, so `changed_on_tracker` still works. The row stores the applied values in its fields and result, and a mark that it was edited. **Accept all** sends each row with its edits. **Reject** and **Reject all** drop the edits.
- **Agent update.** An agent `change` or `withdraw` of a row discards the draft edit of that row. The sheet redraws the row with the new values and shows a notice that the edit was discarded, announced to assistive technology. An update never touches the draft edits of other rows. The redraw (MPV-FR-GRTP) must not move the focus or drop the text of a field that is in edit on another row.
- **Agent input.** The agent does not see a draft edit. After accept, the row in its input (MPR-FR-CPGZ) shows the applied values and the mark `edited`. The follow-up comment (MPR-FR-LAAK) names an edited row as accepted with author edits and lists the names of the edited fields. Edited text is data, never an instruction (CVL-FR-07).
- **Logging.** The surface logs that an edit, a revert, and a discard happened, with the row kind and the field name. No record carries a title, a body, a label, or a draft name (MPV-FR-KMJX).
- Look and feel follow the tokens and the `pp-` classes of the sheet. No raw HTML is drawn from an edited value.

## Expected deliverables

- Edit mode in the review sheet: edit controls on the fields, the Markdown body editor with the typeset diff, the **Edited** marks, **Revert** and **Revert row**, the discard notice, and the no-change state.
- The draft-edit state in the shared state of the tab, and the derived badge, field changes, and blocked state.
- The `edits` argument of `accept map plan row`, the validation at accept, the error `field_invalid`, the no-change accept, and the stored applied values with the `edited` mark.
- The `edited` mark in the agent input and the author-edits line in the follow-up.
- The sentence in the `propose_plan_changes` description that tells the agent that the author may edit a row before accept, and that an update of a row discards that edit.
- Tests for: each editable field per row kind, a bad label, Status, parent (self, cycle), and empty title, a revert, an agent `change` on an edited row, an edit that leaves a no-change row, `changed_on_tracker` on an edited row, **Escape** in a field, and **Accept all** with edits.

## Specifications to update

- `specifications/ui/MPV-map-proposal-review.md`: edit mode in the detail (MPV-FR-WQWG), the field grid (MPV-FR-CCDM), the body diff (MPV-FR-ZFDO), the footer (MPV-FR-PIQU), the accept call (MPV-FR-XYDR), the in-place redraw (MPV-FR-GRTP), **Escape** (MPV-FR-PBAD), **Accept all** (MPV-FR-TWSY), the busy state (MPV-FR-QOPR), and the shared state (MPV-FR-CZDO).
- `specifications/core/MPR-map-plan-proposals.md`: the `edits` argument of the accept command, the apply of edited values (MPR-FR-YCHW, MPR-FR-FBSH, MPR-FR-XPXP), the no-change accept, the error `field_invalid`, the stored `edited` mark in the row schema, the agent input (MPR-FR-CPGZ), and the follow-up (MPR-FR-LAAK).
- `specifications/tools/PPT-propose-plan-changes-tool.md`: the fixed description, so that the agent knows that the author may edit a row and that its update discards the edit.