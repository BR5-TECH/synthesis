# Synthesis status chrome

**Spec code:** `SSC`
**HLD:** DR-1

## Intent
A quiet control in the top chrome that tells the author, in words, how the `synthesis` branch is doing. It shows the migration of an existing project and the push state of drafts and notes. It shows a blocker with the action the author must take, and it offers a retry. It tells the author when the code branch still tracks old copies of the drafts, and it offers a branch that removes them. It says how many things two people changed at the same time, and it opens the conflict panel. It says how many drafts are only on this machine and lets the author share them. It is silent when all is well, takes no focus, and never blocks work. It is for an author who writes drafts on any branch and needs to know when they are not yet safe on the remote.

## Functional requirements
1. **SSC-FR-AXMD** The top chrome's trailing cluster holds the synthesis status control immediately before the agents control (per `SNV-shell-navigation.md` SNV-FR-59). The control is rendered only while its text is not empty (SSC-FR-NBVE). With no text, no element of it is in the page.
2. **SSC-FR-NBVE** The first rule that holds gives the text. Migration `running`: "Moving drafts to the synthesis branch: <step>"; `blocked`: the blocker message. `sync.conflicts` above 0: "<n> conflicts", with the singular "1 conflict". Sync `failed`: "Drafts not pushed, will retry"; `pushing`: "Pushing drafts"; `pending`: "<n> changes not pushed". `sync.notices` above 0: "Your change was replaced", or "<n> of your changes were replaced". `migration.oldCopies` present: "Old draft copies on <base>". `heldDrafts` above 0: SSC-FR-UJQC. Else: empty.
3. **SSC-FR-RJHO** For sync `pending`, `<n>` is `pendingCommits`. The text uses the singular "1 change not pushed" when `pendingCommits` is 1. With 0, the rule of `pending` does not hold.
3. **SSC-FR-UJQC** With `heldDrafts` above 0, the control text is "<n> drafts only on this machine", with the singular "1 draft only on this machine". A draft counts also when the branch holds an older version of it.
4. **SSC-FR-KDZY** The control is one button in the tab order of the top chrome. Enter and Space open a details panel anchored to it. Escape closes the panel and returns focus to the button. The panel is a floating overlay in the sense of `SNV-shell-navigation.md` SNV-FR-56.
5. **SSC-FR-WQAN** The details panel shows the full status in words: the migration state and step, the blocker message and its action, the sync state, the reason in words (SSC-FR-PGLB), the count of unpushed changes, and the time of the last attempt.
6. **SSC-FR-TUEC** While the migration is `blocked`, the details panel shows the blocker message, then its action sentence, then a **Try again** button. **Try again** invokes "start synthesis migration".
7. **SSC-FR-BOHS** While sync is `failed`, `pending`, or `pushing`, the details panel shows a **Retry now** button. **Retry now** invokes "retry synthesis sync". The button is disabled while sync is `pushing`.
8. **SSC-FR-NMZV** While `sync.conflicts` is above 0, the control has the warning tone, and the details panel starts with who changed the same things and one row for each of the first four conflicts. **Decide now** opens the panel of `CFP-conflict-panel.md`, a row opens it at its conflict, and **Later** closes the details panel. While `sync.notices` is above 0 and `sync.conflicts` is 0, the tone stays quiet, and the details panel says that somebody else decided about something that the author shared. **See what changed** opens the panel of `CFP-conflict-panel.md`.
8. **SSC-FR-MJKT** While `migration.oldCopies` is present, the details panel says: "Your drafts are safe on the synthesis branch. <base> still tracks <n> old copies that the application does not use." The text uses the singular "1 old copy" when `<n>` is 1.
8. **SSC-FR-YVOA** While `oldCopies` has no `branch`, the panel shows a **Make a removal branch** button. It invokes "remove old synthesis copies" and is disabled while the call runs. A failure shows an Error toast.
8. **SSC-FR-KEGU** While `oldCopies` has a `branch`, the panel shows no button for it and says: "The branch <branch> removes them. Open a pull request from it."
8. **SSC-FR-BDZN** While `heldDrafts` is above 0, the panel says: "<n> drafts have changes that are only on this machine.", with the singular "1 draft has changes that are only on this machine." A **Share drafts** button invokes "share drafts" and is disabled while the call runs. A failure shows an Error toast.
9. **SSC-FR-PGLB** The panel shows the reason as words: `no_identity` as "Git has no author name or email", `auth` as "The remote refused the sign-in", `network` as "The remote cannot be reached", `remote_rejected` as "The remote rejected the push", `remote_ref_conflict` as "The remote holds a branch under synthesis/", and any other code as "The push failed".
10. **SSC-FR-DLFI** The control text sits in a `role="status"` live region with polite announcement. A change of text is announced once. The control opens no modal, shows no toast, and moves no focus by itself.
11. **SSC-FR-HYVR** The control reads the status with "get synthesis status" when the project window mounts, and updates from each `synthesis-status-changed` event whose `projectId` is the project of its window. The answer of a command that started before such an event does not replace the event. The payload is the status with `projectId` at the top level: `{ projectId, migration, sync }`. It ignores an event of another project.
12. **SSC-FR-XSEK** When "get synthesis status" fails, the control shows no text and the failure is logged through `src/logging.ts` without a path or content.

## Wireframes
```
 top chrome, trailing cluster
 ┌───────────────────────────────────────────────┬────────────────────┬───────┐
 │ ... universal search ...                      │ 3 draft changes    │ agents│
 │                                               │ not pushed         │ theme │
 └───────────────────────────────────────────────┴────────────────────┴───────┘

 details panel
 ┌────────────────────────────────────────────┐
 │ Drafts not pushed, will retry              │
 │ The remote cannot be reached               │
 │ 3 changes not pushed. Last attempt 10:42   │
 │                              [ Retry now ] │
 └────────────────────────────────────────────┘
```
- Layout notes: the control is text only. The text truncates with an ellipsis and the full text stays in the details panel and in the accessible name.

## UI contract boundary
- **Owned by the UI**: the control and its placement, the text of each state, the details panel, the buttons and their enablement, the live region, the keyboard behavior, and the ignoring of events of other projects.
- **Delegated to backend (abstract)**:
  - `"get synthesis status"` reads the status.
  - `"retry synthesis sync"` starts one sync attempt.
  - `"share drafts"` shares every held draft.
  - `"list synthesis conflicts"` reads the conflicts (per `../core/CFR-synthesis-conflicts.md`).
  - `"start synthesis migration"` starts or resumes the migration.
  - `"remove old synthesis copies"` makes the branch that removes the old copies.
  - The event `synthesis-status-changed` is consumed. The operations and the status shape are defined by `../core/SBY-synthesis-branch-sync.md` and `../core/SBM-synthesis-migration.md`.

## Non-functional requirements
- The control adds no polling. All updates come from the event.
- The text has the same contrast as the other top chrome text in light and dark themes.
