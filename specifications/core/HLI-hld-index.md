# HLD index

**Spec code:** `HLI`
**HLD:** FA-1, FA-9

## Intent
The backend that reads the HLD of a project and connects the intent that it states to the tickets of the plan, with no upkeep for the author. The HLD is one or more free-text Markdown files. Synthesis asks for no ID, marker, heading form, or list form in them. The link between the HLD and a ticket stands in the text of the ticket, in words that a person reads without Synthesis. This module finds the parts of the HLD, resolves the link of each ticket to them, traces each part to its tasks, runs, and commits, and keeps a **gap analysis** up to date. It stores only what no ticket can hold: the decisions of the author, the result of the last check, and the text version of each link. A gap never pauses the work and never blocks an item. Out of scope: the editing of the HLD, which is an ordinary discussion with hunks (`../tools/PPC-propose-prompt-changes-tool.md`), the plan, which `DSR-delivery-source.md` owns, and the conversion of a project with HLD feature IDs, which `HLC-hld-conversion.md` owns.

**Terms.** A **business feature** is a part of the HLD that states a value for the user, for example a titled list item. A **requirement** states what the system must do or be, and it can have a **requirement ID** that the author writes. An **HLD part** is a business feature, a requirement, or a section. A **link** is a line in the text of a ticket that names the HLD parts that the ticket delivers.

## Functional requirements
1. **HLI-FR-MNWL** The **HLD files** of a project are the paths of the Factory settings (per `PSS-project-settings-storage.md` PSS-FR-MOQI). Where the setting is unset, the HLD files are `docs/HLD.md` where that file exists, and none otherwise. The author decides how many files there are and how they divide the work.
2. **HLI-FR-OBQV** Each HLD file has an optional **component**: the name of the component of the Factory settings whose path holds the file. A file under no component path has no component.
3. **HLI-FR-ZKQA** A **section** is a heading of level 1 to 6 with the content under it, up to the next heading of the same or a higher level. Its title is the text of the heading.
3. **HLI-FR-WPTD** A **business feature** is a list item that starts with bold text, with each line that is indented under it. Its title is the bold text less a final `.`.
3. **HLI-FR-MCVE** A **requirement ID** is a token that the author writes at the start of a list item, a paragraph, a table row, or a heading, bare or in bold, in brackets, or in code marks. It starts with a capital letter, has parts of letters and digits joined by `-` or `.`, has at least one `-`, and ends in a number, or has the form `<three capitals>-FR-<four capitals>`. A name of a common standard, for example `UTF-8`, `SHA-256`, or `ISO-8601`, is no requirement ID. Synthesis never requires a requirement ID and never adds one to the HLD.
3. **HLI-FR-SJRB** A **requirement** starts at the line that starts with its requirement ID. Its title is the text after the ID. A requirement is never a business feature, also where it is a titled list item or a heading.
3. **HLI-FR-UXHN** A hidden ID in an HTML comment `<!-- id: <ID> -->` on the line of a list item or a heading is read as the requirement ID of that part, where the part has no visible one. The comment is part of neither the title nor the text that an agent, a hash, or a quote takes. Synthesis never writes such a comment.
3. **HLI-FR-JZTS** Text in a fenced code block is no part and starts no part.
4. **HLI-FR-QYDF** Each part has a **name** that a ticket uses: its requirement ID where it has one, else its title. Where two parts with no requirement ID have the same title, the name of each later one is `<title of the section> > <title>`.
4. **HLI-FR-DNWK** A name matches a part with no regard to the case of the letters, to Markdown emphasis, to repeated spaces, and to a final `.`. A title also matches a part that has a requirement ID, where no other part has that name. A name `<section> > <title>` also matches the part with that title in that section.
5. **HLI-FR-GGAY** A part's **text hash** is the sha256 of its text with each line less its indent, its list and heading marks, its hidden ID comment, and its trailing space, and with no empty line. Thus a part that moves, also to another level, keeps its hash.
6. **HLI-FR-KXUJ** A requirement ID names one requirement across all HLD files. Where an ID occurs more than once, the first occurrence in the order of the HLD files, then in line order, is the requirement. Each other occurrence is listed in `duplicates` with its path and line.
7. **HLI-FR-WQSZ** `load_hld_index()` returns each HLD file in the order of the settings with its path, its component, and its parts in line order. A file that does not exist is returned with `missing` true and no part. It reports `legacy_ids` true where a business feature or a heading of level 3 to 6 has a requirement ID or a hidden ID, so a conversion can apply (`HLC-hld-conversion.md`). The call writes nothing.
8. **HLI-FR-BTMZ** A **link line** of a ticket is a line of its text that starts with `From the HLD:`. The rest of the line is one **link entry**: a name, a list of requirement IDs joined by `,`, or a name, `:`, and a list of requirement IDs, for example `From the HLD: Causal debugging above waveforms: TF-6.2, TF-6.10`. An entry names each part that it holds. A ticket can have several link lines, and a part can stand in the links of several tickets.
8. **HLI-FR-HVRC** An **old link line** starts with `HLD:` and holds requirement IDs joined by `,`. It is read as a link, so a project that is not converted keeps its links. An entry of such a line that holds a space names nothing, and the line also stays in the text of the ticket, so that no text is lost.
9. **HLI-FR-RIGY** A plan item **links** the parts that the entries of its link lines name (per `FGV-flow-graph-validation.md` FGV-FR-PHDV and `GDP-github-delivery-plan.md` GDP-FR-YFYS) and the parts that name it (HLI-FR-EKPW). A task or a defect with neither has both kinds of link of its nearest feature ancestor. One rule gives the link of an item to the trace, the gap analysis, the approval hashes, the prompt of a run, the context of a discussion, the drift check, Reconcile, and the off-HLD mark of the Factory.
9. **HLI-FR-EKPW** A reference to a ticket that a person writes in the text of a part, as `#<number>`, as the address of an issue page, or as the id of a plan item in code marks, is a confirmed link between the innermost part that holds it and that ticket, where the plan holds the ticket. The address of an issue page names a ticket only of the repository of the delivery plan. A relative link to an issue page is an address of that repository. Text in a fenced code block holds no such reference.
10. **HLI-FR-YBBI** `load_hld_trace(feature_id)` takes the name of a part. It returns the part, each plan item that links it in plan order, the text of each task and defect, their runs in start order with their states, and the pull request of each merged task (per `FOR-factory-orchestrator.md` FOR-FR-BIPY). It refuses a name that matches no part with `unknown_feature`.
11. **HLI-FR-KMWT** `load_hld_gaps()` returns the gap analysis. A **gap** (`unplanned`) is a requirement with a requirement ID that no ticket links, a part that the author marked as a gap (HLI-FR-LWSD) with no link of its own, or a part of a `no_ticket` finding that `findings` holds (HLI-FR-RGZJ). Each gap stands one time, in the order of the parts. Each surface that counts gaps counts this list. A `dropped` item links nothing. The gaps show with no model call and no new check.
11. **HLI-FR-QSNE** A part has **no gap** where the author decided that it needs no ticket, or where it is on the shelf (per `FOR-factory-orchestrator.md` FOR-FR-YVJQ). A decision or a shelf entry on a section or a business feature covers each part inside it. A shelf entry wins over the decision `gap` of each part that it covers. The decision `gap` of a part wins over the decision `no_ticket` of a section or a business feature that holds it: that part is then a gap, and it shows its changes.
11. **HLI-FR-MCKV** `changed_since_planned` holds each linked part whose text hash differs from the **baseline** of a link to it, with the items of those links. The baseline of a link is the latest hash recorded for the item by approval or by review (per `FOR-factory-orchestrator.md` FOR-FR-NYEM, FOR-FR-ZNDW), and else the hash in the store (HLI-FR-AOLT).
11. **HLI-FR-AOLT** The store keeps the text hash of each link of an item to a part. It is written when the author accepts a row that writes the link, and when the gap analysis first sees a link that has no baseline, for example a link that a person wrote.
11. **HLI-FR-AZCB** A part on the shelf or with no need of a ticket is in neither `unplanned` nor `changed_since_planned`.
12. **HLI-FR-XBRW** The gap analysis also returns `off_hld`, the features, tasks, and defects that link no part, and `unknown_citations`, each name in a link that matches no part, with the items that hold it. It returns `missing_decisions`, each name of a decision or a shelf entry that matches no part. Synthesis drops no link and no decision, and changes none.
13. **HLI-FR-LWSD** `decide_hld_part(part, decision)` stores the decision of the author for a part: `no_ticket`, `gap`, or `null`, which removes the decision. It replaces or removes each stored decision whose name matches the same part, so a decision under an earlier name of the part does not stay. It refuses a name that matches no part with `unknown_feature`, except for `null`.
14. **HLI-FR-PFNE** `report_hld_check(report)`, in-process, stores the result of a check that an agent made: the instant, the parts that the agent checked, and the findings. A finding has a kind, `no_ticket` for intent with no ticket, `partial` for a requirement that the tickets deliver only in part, or `disagrees` for a ticket that disagrees with the HLD, the name of a part, an optional ticket, and one text. A check of a scope replaces the findings and the versions of the parts inside that scope, and keeps the others. A check with no scope replaces them all.
14. **HLI-FR-RGZJ** The gap analysis returns the findings of the last check in `findings`, less each `no_ticket` finding whose part has a link or a decision now. The `part` of each returned finding is the name of the part (HLI-FR-QYDF) where it matches one. It returns `checked_at`, and `changed_sections`, the name of each section whose own text changed after the check that covered it, and each new section after a check of the whole HLD. A new check runs only when the author asks.
15. **HLI-FR-UNKB** The decisions, the last check, and the hashes of HLI-FR-AOLT are one file of the storage root of the project, so the team shares them through the Synthesis branch (per `SBS-synthesis-branch-storage.md`). Two versions of the file join by its records (per `CFR-synthesis-conflicts.md` CFR-FR-RHDC). Synthesis keeps no other map of the links.
16. **HLI-FR-CEQV** `next_requirement_ids(count)`, in-process, returns `count` new requirement IDs of the form `RQ-<n>`. A number is higher than each one that the store gave before and that an HLD file, a specification, a link or the text of a plan item, or the text of a task holds, so an ID is never used again. The store keeps the last number.
17. **HLI-FR-ICDR** An agent that works on a ticket gets the text of the parts that the ticket links. A graduation run of a task whose plan item links parts has that text at the end of its prompt (per `GSU-graduation-start.md`).
18. **HLI-FR-RAUK** A requirement of a specification states what is built, unless its own text says that it is a stub or a demo. A specification references, in its own text, the IDs of the requirements that it states, and where they have no IDs, the feature. Synthesis keeps no link between an HLD part and a specification.
18. **HLI-FR-YEYY** An open difference of a drift check (per `DRF-drift-checks.md`) is the exception of HLI-FR-RAUK that an agent can read: for its subject, the requirement is not a proof that the behavior is built.
18. **HLI-FR-WOLK** `list_specification_links(root)`, in-process, returns each specification in path order with its path and its title. Called by `../tools/FTL-factory-tools.md`.
18. **HLI-FR-QDVN** A specification is a Markdown file whose resolved type is `spec` (per `ASC-artifact-scanning.md` ASC-FR-06). A file under `openspec/changes/` is none, because a change is a proposal and states nothing yet.
19. **HLI-FR-VICT** A gap changes nothing in the plan and in the Factory state. It stops no run, resets no approval, and changes no status of `FOR-factory-orchestrator.md`.
20. **HLI-FR-LDDU** `"hld index changed"` is emitted when an HLD file or a specification is written, created, or removed, by the application or by another process (per `ASC-artifact-scanning.md` ASC-FR-15), when the assigned types of the project change, when the HLD files of the settings change, and after each write of the store.
21. **HLI-FR-KCYB** Each operation logs its start, its outcome, the counts of files and parts, and every error, handled ones included, through `LGC-logging.md`. No record carries a title or HLD text.
22. **HLI-FR-XVSQ** Each operation refuses with `no_project_open` when no project is open, and logs the refusal.
22. **HLI-FR-TICP** `load_hld_trace` and `load_hld_gaps` refuse with the error of the plan read of `DSR-delivery-source.md`, for example `flow_invalid` with its report.

## Contract surface
### Tauri commands
- `"load hld index"` → `load_hld_index()` → `HldIndex`. Invoked by `../ui/HLE-hld-editor.md`, `../ui/HPN-hld-panel.md`, and `../ui/PRL-project-line.md`, and in-process by `../tools/FTL-factory-tools.md` and `RCN-reconcile.md`.
- `"load hld trace (feature_id)"` → `load_hld_trace(feature_id)` → `HldTrace`. Invoked by `../ui/HLE-hld-editor.md`.
- `"load hld gaps"` → `load_hld_gaps()` → `HldGaps`. Invoked by `../ui/PRL-project-line.md`, `../ui/HLE-hld-editor.md`, and `../ui/HPN-hld-panel.md`, and in-process by `DIB-decision-inbox.md` and `RCN-reconcile.md`.
- `"decide hld part (part, decision)"` → `decide_hld_part(part, decision)` → nothing. Side effect: the store. Errors `unknown_feature`, `hld_not_written`. Invoked by `../ui/HPN-hld-panel.md`.

### Events
- `"hld index changed"` — payload `{}` (HLI-FR-LDDU).

```
HldIndex {
  files: {
    path,
    component,       // component name, or null
    missing,         // true where the file does not exist
    parts: { key, kind, requirementId, title, section, line, level, textHash, tickets }[]
                     // tickets: `#<number>`, or `<host>/<owner>/<repo>#<number>` for an issue page address
  }[],               // kind: "section" | "feature" | "requirement"; key: the name of HLI-FR-QYDF
  duplicates: { id, path, line }[],
  legacyIds          // HLI-FR-WQSZ
}

HldTrace {
  feature: { id, title, path, line, text_hash },   // id: the name of the part
  items: { item_id, kind, name, status }[],          // status of FOR-factory-orchestrator.md
  tasks: { item_id, task_text }[],
  runs: { item_id, run_id, state }[],
  commits: { item_id, commit }[]
}

HldGaps {
  unplanned: name[],
  changed_since_planned: { feature_id, item_ids }[],   // feature_id: the name of the part
  off_hld: item_id[],
  unknown_citations: { feature_id, item_ids }[],
  linked: { feature_id, item_ids }[],                  // each part with a link
  decisions: { part, decision }[],
  missing_decisions: name[],
  findings: { kind, part, ticket, text }[],
  checked_at,                                          // or null
  changed_sections: name[]
}
```

Errors are typed: `no_project_open`, `unknown_feature`, `hld_not_written`, and each error of the plan read of `DSR-delivery-source.md`.

This module reads the HLD files through `PST-project-storage.md`, the settings through `PSS-project-settings-storage.md`, the plan through `DSR-delivery-source.md`, and the approvals, task records, and statuses through `FOR-factory-orchestrator.md`.

## Non-functional requirements
- An index of several HLD files with several thousand lines is read fast enough to follow each save of an HLD file without a delay that the author sees.
- The index is derived on each call, so it never disagrees with the files on disk.
- The links, the gaps, and the changed parts show with no model call and no new check. Without a connection to the tracker, they show from the plan as Synthesis last read it (per `GDP-github-delivery-plan.md`).
- The link form names no tracker, so another tracker needs no change of the HLD.
