# History viewer

**Spec code:** `HVW`
**HLD:** ST-4

## Intent
The past of one artifact, on two surfaces. The **version list** in the bottom panel shows the commits that changed the artifact of the active tab. The **History detail tab** in the main viewport shows one of these versions, read-only. The author compares a text version with another version, reads a Flow as its plan was, and restores a whole version as one new commit. Out of scope: a restore of a part of a version, the history of a workstream, a role, or a playbook, and the versions of a draft, which `NAW-new-artifact.md` owns.

## Functional requirements
1. **HVW-FR-01** While an Editor, a Flow, or a History detail tab is active, the History surface of the bottom panel lists the versions of its artifact, newest first. The list is headed by the artifact name in the case it has on disk (per `SNV-shell-navigation.md` SNV-FR-57). Its toggle follows SNV-FR-48. With no such tab, the panel asks for an open file.
1. **HVW-FR-RXKD** Each row shows the short hash, the first line of the commit message, the author, and the time. A version at another path also shows that path. A version that deleted the file says so. The row of the version that the active tab shows is marked.
1. **HVW-FR-QWNB** While the first read runs, the panel says that it reads the history. An artifact with no version gets the text that no commit of this branch holds the file. A project outside Git gets its own text. A read that fails shows its reason and **Try again**.
1. **HVW-FR-TGLP** Where the answer is `truncated`, a line below the list says that older versions are not shown, with the number of versions that are. Where it is `unread`, a line says that only the newest commits were read and that older versions can exist.
1. **HVW-FR-JMZC** The list reads again on `"changes updated"` (per `../core/CHC-changes.md` CHC-FR-16), so a commit, a checkout, and a pull show at once. One read at most is in flight, and the present list stays until the new one arrives.
1. **HVW-FR-UKSE** For an Editor tab of a work stream (per `EDR-edit-redirect.md` EDR-FR-HVLA), the panel lists nothing and says that History shows the versions on the active branch.
2. **HVW-FR-02** A click on a row, or Enter on it, opens the History detail tab of that version. Its label is `<short hash>: <name>`, so that two versions of one file differ where a narrow tab cuts the label. Its tooltip is `History: <path> @ <short hash>`.
3. **HVW-FR-03** A History detail tab is exempt from the single-tab-per-artifact rule (see `TAB-tabs.md` TAB-FR-06). The artifact and the version identify it, so a version that is already open gets the focus and no second tab. Tabs of different versions of one artifact can be open together with its Editor tab.
4. **HVW-FR-04** For a text artifact, the detail tab shows a comparison in the modes of `DFV-diff-viewer.md` (DFV-FR-07 through DFV-FR-18), with nothing editable. The modes are the same user-global choice (DFV-FR-23, DFV-FR-24).
4. **HVW-FR-WVHA** A **Compare with** control selects the other side: **Previous version**, **Current file**, or one other version of the list. A new tab starts with **Previous version**, so it shows what this version changed, and **Final** then reads the version as a document.
4. **HVW-FR-DYOR** The older side is the original, on the left or removed, and the newer side is the target. The header names both sides. The current file is always the newer side.
5. **HVW-FR-05** For a Flow artifact, the detail tab opens on the **Plan** view: the canvas of `FLO-flow.md` with the plan of that version, read-only. Pan, zoom, selection, and collapse work. Each item has its automatic place (per `FLO-flow.md` FLO-FR-PLUZ). No action changes the plan or the stored layout of the Flow. **Comparison** shows the comparison of HVW-FR-04 in its place.
5. **HVW-FR-LBQI** In the **Plan** view, a reference of an item resolves in the commit of the version. A reference to a file that the commit does not hold shows as unresolved. A file that the commit held and the project holds now opens on a click. A file that the project does not hold now shows its path and opens nothing.
5. **HVW-FR-ZKTM** A version whose Flow does not parse shows the reason in the **Plan** view, and **Comparison** stays usable.
6. **HVW-FR-06** **Restore this version…** opens a confirmation. It names the file, the version, and the branch, and says that one new commit is made. Only its **Restore** invokes `"restore version (writes the historical state as a new forward commit on the current branch)"`. **Cancel**, Escape, and a click outside do nothing. The focus starts on **Cancel**.
6. **HVW-FR-XOFN** **Restore this version…** is disabled, with its reason in words, for a version that deleted the file, for a version whose content the branch holds now, and while the artifact has an edit that is not saved.
6. **HVW-FR-SPVG** The confirmation of `MBW-main-branch-write.md` also applies where the branch is a main branch, with the write `restore_version`. A refused restore shows its reason in the detail tab and changes nothing.
6. **HVW-FR-HCRA** After a restore, each open tab of the artifact shows the restored content with no external-change modal (per `EXC-editor-external-change.md` EXC-FR-JAWT, EXC-FR-UVJY), and the detail tab says which commit was made.
7. **HVW-FR-07** The viewer restores no part of a version. The author reads the part in the detail tab and copies it.
8. **HVW-FR-08** The History viewer shows the history of artifacts only. It shows no workstream, role, or playbook history.
9. **HVW-FR-09** Stub, not built: notes on a version, read and written in its detail tab, and told apart from the notes on the current version (per `NTS-notes.md` NTS-FR-07).
10. **HVW-FR-10** A History detail tab carries the **action control** of `ACT-action-control.md` (ACT-FR-01), bound to the artifact **at its current identity in the project** rather than to the revision the tab renders (ACT-FR-02), so a question raised while reading an old version is asked about the artifact as it stands and lands in the same conversation its Editor tab shows. Being a read-only tab it offers **Discuss** alone whatever the artifact's type (ACT-FR-04), and its discussions are whole-target discussions of the artifact with no fragment (per `ACT-action-control.md` ACT-FR-LXKD), read in the floating panel as the shared discussion surface, this tab rendering no discussion column (ACT-FR-20). Opening one writes a comment log and never a byte of any revision: the detail view stays read-only (HVW-FR-04), nothing is restored, and no forward commit is made (HVW-FR-06). An artifact the project no longer holds carries a control whose Discuss is disabled (per `ACT-action-control.md` ACT-FR-07). Several detail tabs on different revisions of one artifact (HVW-FR-03) are bound to that one artifact and therefore to one set of discussions, a conversation about a file being about the file rather than about the version it was read at — which is why this tab opens no discussion against a historical revision.

## User stories
- As a user, I want to scan past versions of the active artifact without leaving its tab.
- As a user, I want to see what one version changed, and to compare it with the current file or with any other version.
- As a user reviewing a Flow, I want to see the plan as it was at a past point in time.
- As a user, I want to restore a past version without rewriting Git history.

## Wireframes
```
HISTORY — pay-card.md
7e3f1a2   Tighten the refund rule                         Kira · Dec 28, 2026, 10:14
a91bc04   Move the payment documents   docs/pay-card.md   Kira · Dec 27, 2026, 17:02
14b7d92   Add the card document                           Mara · Dec 20, 2026, 09:31

┌───────────────────────────────────────────────────────────────────────────────┐
│ pay-card.md   7e3f1a2 · Tighten the refund rule · Kira      [Restore this version…]│
│ Compare with [Previous version ▾]        a91bc04 → 7e3f1a2                     │
│                          ▤  ◫  ▣  │  </>  ¶                                     │
├───────────────────────────────────────────────────────────────────────────────┤
│  the comparison, or the read-only canvas of a Flow                              │
└───────────────────────────────────────────────────────────────────────────────┘
```

## UI contract boundary
- **Owned by the UI**: the version list and its states, the detail tab, the comparison control, the derivation of the comparison from the two revisions, the read-only canvas, the restore confirmation, the check for an edit that is not saved, and the tab corner of the action control (HVW-FR-10). The control itself, with its composer and its discussion panel, belongs to `ACT-action-control.md`.
- **Delegated to backend (abstract)**: "list versions for entity (commit message, hash, timestamp, author)", "load version detail (Markdown artifact: multi-file diff payload; Flow: full revision render including resolved artifact references at the same revision)", "restore version (writes the historical state as a new forward commit on the current branch)".

## Non-functional requirements
- Restore must be irreversible only at the Git level (a new commit) — the UI itself does not delete the prior state.
- Diff payload size is bounded by the artifact; the UI does not assume small files.
