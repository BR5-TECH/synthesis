# HLD index

**Spec code:** `HLI`
**HLD:** FA-1, FA-9

## Intent
The backend that reads the HLD of a project and links it to the delivered work. The HLD is one or more Markdown files in the repository that state the target state of the system. Each feature of the HLD has a stable ID that the author chooses. This module finds the features in the HLD files, traces each feature to the plan items that cite it and to their tasks, runs, and commits, and keeps a **gap analysis** up to date: the features with no plan item and no specification, the features whose text changed after their plan items were approved, and the specifications that name no HLD feature. The HLD changes often, so the gap analysis is a reminder for the author. It never pauses the work and never blocks an item. Out of scope: the editing of the HLD, which is an ordinary discussion with hunks (`../tools/PPC-propose-prompt-changes-tool.md`), and the plan, which `DSR-delivery-source.md` owns.

## Functional requirements
1. **HLI-FR-MNWL** The **HLD files** of a project are the paths of the Factory settings (per `PSS-project-settings-storage.md` PSS-FR-MOQI). Where the setting is unset, the HLD files are `docs/HLD.md` where that file exists, and none otherwise. The author decides how many files there are and how they divide the work.
2. **HLI-FR-OBQV** Each HLD file has an optional **component**: the name of the component of the Factory settings whose path holds the file. A file under no component path has no component.
3. **HLI-FR-MJIS** A **feature** starts at a list item that starts with bold text, or at a heading of level 3 to 6, that carries an ID: a **visible** one as its first word, as in `**<ID> <title>.**`, or a **hidden** one in an ID marker (HLI-FR-PRNP). An ID is one token with no space that holds a `-` and a digit.
3. **HLI-FR-OVEU** The **title** of a feature is the bold text or the heading, less a visible ID and a final `.`.
3. **HLI-FR-PRNP** The **ID marker** is the HTML comment `<!-- id: <ID> -->` on the first line of the feature, after the bold text of a list item or in a heading, with spaces inside the comment allowed. It is part of neither the title nor the feature text that an agent, a hash, or a quote takes.
3. **HLI-FR-TWFI** Where a feature has a visible ID and an ID marker, the visible ID counts and the marker is an ordinary comment. Of two markers on one line, the first one counts.
3. **HLI-FR-EFVS** `assign_hld_feature_id(path, line, title)` gives an ID to a titled list item or heading that has none, and returns the ID. It writes the ID marker after the bold text, or at the end of the heading, and changes no other byte. For an item that has an ID, it writes nothing and returns that ID.
3. **HLI-FR-SHXJ** It refuses a path that is no HLD file with `unknown_hld_file`, a line that starts no titled list item and no heading of level 3 to 6 with `not_a_feature_line`, and a title that differs from the one on the line with `hld_changed`. A refusal writes nothing.
3. **HLI-FR-RIKY** The new ID has the prefix that most features of the same capability have, and the number after the highest one of that prefix. The highest one is taken over all HLD files, the citations of the plan, and the HLD lines of the specifications, so the ID of a removed feature is not used again.
3. **HLI-FR-OGPB** A capability with no feature gives the code before the `:` of its heading as the prefix, for example `WS` for `WS: Project workspace`. A heading with no such code gives the first letters of its name in capitals: two, or more where another capability uses that prefix.
3. **HLI-FR-XYYC** Only the author's surface calls `assign_hld_feature_id`. No agent tool reaches it.
3. **HLI-FR-FSMX** `assign_hld_feature_id` runs the main branch write check of `GTC-git.md` GTC-FR-JWOL before it writes. Two calls at the same time never give one ID twice.
4. **HLI-FR-JZTS** A feature's **text** is its list item with each nested list item under it, or its heading with the content under it up to the next heading of the same or a higher level. Text in a fenced code block is never a feature.
5. **HLI-FR-DHRD** A feature's **capability** is the text of the nearest heading of level 3 above it that is not itself a feature, or none. A feature's **line** is the 1-based line where it starts.
6. **HLI-FR-GGAY** A feature's **text hash** is the sha256 of its text with each ID marker, the space before it, and the trailing space of each line removed. Two reads of the same text give the same hash, and an ID marker that is added changes no hash.
7. **HLI-FR-KXUJ** A feature ID is unique across all the HLD files of a project. Where an ID occurs more than once, the first occurrence in the order of the HLD files, then in line order, is the feature. Each other occurrence is listed in `duplicates` with its path and line.
8. **HLI-FR-WQSZ** `load_hld_index()` returns each HLD file in the order of the settings with its path, its component, and its features in line order. A file that does not exist is returned with `missing` true and no feature. The call writes nothing.
9. **HLI-FR-RIGY** A plan item **cites** the HLD features of its HLD citation (per `FGV-flow-graph-validation.md` FGV-FR-PHDV and `GDP-github-delivery-plan.md` GDP-FR-YFYS). A task or a defect with no citation of its own cites what its nearest feature ancestor cites.
10. **HLI-FR-YBBI** `load_hld_trace(feature_id)` returns the feature, each plan item that cites it in plan order, the text of each task and defect, their runs in start order with their states, and the pull request of each merged task (per `FOR-factory-orchestrator.md` FOR-FR-BIPY). It refuses an ID that is in no HLD file with `unknown_feature`.
11. **HLI-FR-KMWT** `load_hld_gaps()` returns the gap analysis: `unplanned`, `specified`, `shelved`, and `changed_since_planned`. A feature has no plan item where no item cites it, or where each item that cites it is `dropped`. Such a feature is `shelved` where it is on the shelf, else `specified` where a specification cites it (HLI-FR-WWII), and `unplanned` otherwise.
11. **HLI-FR-MCKV** `changed_since_planned` holds each feature whose text hash differs from the latest hash recorded for an item that cites it, by approval or by review (per `FOR-factory-orchestrator.md` FOR-FR-NYEM, FOR-FR-ZNDW), with those items.
11. **HLI-FR-AZCB** A feature on the shelf (per `FOR-factory-orchestrator.md` FOR-FR-YVJQ) is in neither `unplanned` nor `changed_since_planned`.
11. **HLI-FR-WWII** A specification **cites** the HLD features of its **HLD line**: the line `**HLD:** <ID>, <ID>` that stands before its first heading of level 2. The value `none` says that the specification needs no HLD feature. The line is optional.
11. **HLI-FR-QDVN** A specification is a Markdown file whose resolved type is `spec` (per `ASC-artifact-scanning.md` ASC-FR-06). A file under `openspec/changes/` is none, because a change is a proposal and states nothing yet.
11. **HLI-FR-SQWE** `load_hld_gaps()` also returns `specifications`, each feature that a specification cites with the paths of those files; `off_hld_specifications`, the path of each specification with no HLD line; and `unknown_specification_citations`, each cited ID that is in no HLD file with the paths that cite it.
11. **HLI-FR-OQWN** Where no specification of the project cites an HLD feature, `off_hld_specifications` is empty.
    - *Why:* The HLD line is optional, and a project that does not use it has no gap in each of its specifications.
11. **HLI-FR-RAUK** A requirement of a specification states what is built, unless its own text says that it is a stub or a demo. A citation is weaker: a specification that cites a feature can state a part of it. The gap analysis of an agent reads the requirements to decide which parts are built (per `DSL-dynamic-skills-loading.md` DSL-FR-ZVAS).
11. **HLI-FR-YEYY** An open difference of a drift check (per `DRF-drift-checks.md`) is the exception of HLI-FR-RAUK that an agent can read: for its subject, the requirement is not a proof that the behavior is built.
11. **HLI-FR-WOLK** `list_specification_links(root)`, in-process, returns each specification in path order with its path, its title, the IDs of its HLD line, and whether it has one. Called by `../tools/FTL-factory-tools.md`.
12. **HLI-FR-XBRW** The gap analysis also returns `off_hld`, the features, tasks, and defects that cite no feature, and `unknown_citations`, each cited ID that is in no HLD file with the items that cite it.
13. **HLI-FR-VICT** A gap changes nothing in the plan and in the Factory state. It stops no run, resets no approval, and changes no status of `FOR-factory-orchestrator.md`.
14. **HLI-FR-LDDU** `"hld index changed"` is emitted when an HLD file or a specification is written, created, or removed, by the application or by another process (per `ASC-artifact-scanning.md` ASC-FR-15), when the assigned types of the project change, and when the HLD files of the settings change.
15. **HLI-FR-KCYB** Each operation logs its start, its outcome, the counts of files and features, and every error, handled ones included, through `LGC-logging.md`. No record carries a feature title or HLD text.
16. **HLI-FR-XVSQ** Each operation refuses with `no_project_open` when no project is open, and logs the refusal.
16. **HLI-FR-TICP** `load_hld_trace` and `load_hld_gaps` refuse with the error of the plan read of `DSR-delivery-source.md`, for example `flow_invalid` with its report.

## Contract surface
### Tauri commands
- `"load hld index"` → `load_hld_index()` → `HldIndex`. Invoked by `../ui/HLE-hld-editor.md` and `../ui/PRL-project-line.md`, and in-process by `../tools/FTL-factory-tools.md` and `RCN-reconcile.md`.
- `"assign hld feature id (path, line, title)"` → `assign_hld_feature_id(path, line, title)` → `{ id }`. Side effect: the ID marker in the HLD file. Errors `unknown_hld_file`, `not_a_feature_line`, `hld_changed`, `hld_not_written`. Invoked by `../ui/HLE-hld-editor.md`.
- `"load hld trace (feature_id)"` → `load_hld_trace(feature_id)` → `HldTrace`. Invoked by `../ui/HLE-hld-editor.md`.
- `"load hld gaps"` → `load_hld_gaps()` → `HldGaps`. Invoked by `../ui/PRL-project-line.md` and `../ui/HLE-hld-editor.md`, and in-process by `DIB-decision-inbox.md` and `RCN-reconcile.md`.

### Events
- `"hld index changed"` — payload `{}` (HLI-FR-LDDU).

```
HldIndex {
  files: {
    path,
    component,       // component name, or null
    missing,         // true where the file does not exist
    features: { id, title, capability, line, text_hash }[]
  }[],
  duplicates: { id, path, line }[]
}

HldTrace {
  feature: { id, title, path, line, text_hash },
  items: { item_id, kind, name, status }[],          // status of FOR-factory-orchestrator.md
  tasks: { item_id, task_text }[],
  runs: { item_id, run_id, state }[],
  commits: { item_id, commit }[]
}

HldGaps {
  unplanned: feature_id[],              // no plan item and no specification
  specified: feature_id[],              // no plan item, and a specification cites it
  changed_since_planned: { feature_id, item_ids }[],
  off_hld: item_id[],
  unknown_citations: { feature_id, item_ids }[],
  specifications: { feature_id, paths }[],
  off_hld_specifications: path[],
  unknown_specification_citations: { feature_id, paths }[]
}
```

Errors are typed: `no_project_open`, `unknown_feature`, and each error of the plan read of `DSR-delivery-source.md`.

This module reads the HLD files through `PST-project-storage.md`, the settings through `PSS-project-settings-storage.md`, the plan through `DSR-delivery-source.md`, and the approvals, task records, and statuses through `FOR-factory-orchestrator.md`.

## Non-functional requirements
- An index of several HLD files with several hundred features is read fast enough to follow each save of an HLD file without a delay that the author sees.
- The index is derived on each call, so it never disagrees with the files on disk.
