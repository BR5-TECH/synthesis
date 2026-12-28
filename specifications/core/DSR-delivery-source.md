# Delivery source

**Spec code:** `DSR`
**HLD:** FA-12, DL-1

## Intent
The backend that decides where the project's one delivery plan lives, and that moves the plan from one home to the other. A project has one **delivery**: the plan of milestones, epics, features, tasks, and defects that the Map tab shows first, where a group of milestones makes a release, (per `../ui/MDL-map-delivery-lens.md`). Exactly one system holds it at a time. This is the **delivery source**: either the GitHub Project selected for the project (per `GPP-github-polling.md`), which `GDP-github-delivery-plan.md` reads and writes, or the plan file of the project, one Flow document on the branch `synthesis` (per `FGV-flow-graph-validation.md`). With one source, the architect, the agents, and the team read the same plan. The changes that two computers make in the plan file are joined by `SBY-synthesis-branch-sync.md` (SBY-FR-HVQI). The module also holds the mapping between GitHub issue Types and plan kinds, and the two moves between sources: publish the plan file to GitHub, and export the GitHub plan to the plan file. Out of scope: each request to GitHub, which belongs to `GDP-github-delivery-plan.md`; the per-machine layout and overlay, which belong to `DMS-delivery-machine-state.md`; the state of an item, which belongs to `FDL-flow-delivery.md`; and every Flow file that is not the delivery, which stays an ordinary planning document in a Flow tab.

## Functional requirements
1. **DSR-FR-HOEW** The **delivery settings** hold the **source choice** and the **Type mapping** (DSR-FR-ZJMC). The source choice is `automatic`, `github`, or `file`. The settings are project-public, and they are read and written through `PSS-project-settings-storage.md` (PSS-FR-KZGG).
1. **DSR-FR-KKTH** A project has at most one **plan file**: `.synthesis/plan.flow`. It is a part of the moved set of `SBS-synthesis-branch-storage.md` (SBS-FR-NDTZ), so it lives on the branch `synthesis`, is the same in every worktree, and is committed and pushed on the terms of `SBY-synthesis-branch-sync.md` (SBY-FR-ZNHC). No write of it changes a branch of the author, and none runs the main branch write check. Each other Flow file is a file of the project and no plan.
2. **DSR-FR-AECK** `get_delivery_source()` resolves the source. The choice `github` resolves to `github`. The choice `file` resolves to the plan file (DSR-FR-KKTH). The choice `automatic`, and no stored choice, resolve to `github` where a GitHub Project is selected (per `GPP-github-polling.md` GPP-FR-NLPG), and to `none` otherwise.
3. **DSR-FR-EDHP** A `github` source carries the node ID, title, owner, number, and URL of the selected Project, the polling repository (per `GPP-github-polling.md` GPP-FR-RGNM), and the configuration state of GPP-FR-DEZO. The choice `github` with no selected Project resolves to `none` with the reason `github_project_unset`.
4. **DSR-FR-RHUM** A `file` source carries the id and the path of the plan file. A choice `file` with no plan file on disk resolves to `none` with the reason `delivery_file_missing`.
5. **DSR-FR-ZKGG** A `none` source carries its reason: `no_source` for the choice `automatic` with no selected Project, `github_project_unset`, or `delivery_file_missing`.
6. **DSR-FR-NFFP** `set_delivery_settings(settings)` stores the settings and returns them. A choice `file` with no plan file on disk creates an empty one. A change of the source choice moves no other plan data.
6. **DSR-FR-RQDU** Settings with an `old_file` that is also the stored one keep the choice as it is: the operation stores the other values, makes no plan, and copies no file. So a change of the Type mapping never decides about the plan. An `old_file` that is not the stored one has no effect.
6. **DSR-FR-ORCL** A choice `file` can name in `import_from` the path of one `flow`-typed file of the project. The operation then copies that file to the plan file, and the file stays as it is. A plan file that exists is replaced, and its earlier text stays in the history of `synthesis`. A path that names no `flow`-typed file is refused with `not_a_flow`, a Flow that is not valid is refused with `flow_invalid` and its report, and nothing is written.
6. **DSR-FR-WTTJ** Settings that name another Flow file as the source come from a version that kept the plan in the project. When the project opens and its store is mounted, the module copies that file to the plan file, takes over the layout and the publish journal of that file (per `DMS-delivery-machine-state.md`) and its discussions (per `CMS-comments-storage.md` CMS-FR-24), and stores the choice `file`. Another computer can have done this first, so the module joins the remote branch before it copies (per `SBY-synthesis-branch-sync.md` SBY-FR-EAIK), and copies nothing where the join brings the plan or another source. Where the join waits for the author, it takes the text of a valid remote plan in place of the old file. The commit on `synthesis` follows at once. A project with no Git takes its plan over in its own folder. Where a store cannot be mounted for another reason, nothing is taken over. A plan file that exists stays as it is. A named file that is missing or not valid changes nothing: the source is `none` with `delivery_file_missing`, the settings carry the path in `old_file`, and the next open tries again.
6. **DSR-FR-AKUD** An adoption deletes, moves, and commits nothing on a branch of the author. Where the plan file is new on this computer and is the source, it keeps a **notice** with the path of the old file, which has no function any more, and with `differs`, which says that the old file has another text than the plan, and emits `"delivery plan moved"`. `take_delivery_plan_notice()` returns the notice one time and `null` after that, so a window that starts after the adoption gets it too.
7. **DSR-FR-EGFF** Each stored change of the delivery settings, each completed publish (DSR-FR-WEVP), and each completed export (DSR-FR-JWYO) emits `"delivery source changed"` with the resolved source.
8. **DSR-FR-ZJMC** The **Type mapping** holds the **create Type** of each issue kind, which is `Epic`, `Feature`, `Task`, and `Bug` while unset; any number of **read entries**, each a Type name with a kind or `exclude`; and the **untyped choice**, which is a kind, `exclude`, or unset.
9. **DSR-FR-MKIG** An issue's kind is the kind whose create Type equals the issue's Type, else the kind of the read entry whose Type equals it. An issue with no Type takes the untyped choice. Names compare exactly. An issue is **unmapped** when its Type maps to nothing, or when it has no Type and the untyped choice is unset.
10. **DSR-FR-TZDZ** An issue whose Type maps to `exclude`, or that has no Type while the untyped choice is `exclude`, is not part of the plan, and it is not unmapped.
11. **DSR-FR-CPYM** `set_delivery_settings` refuses with `invalid_delivery_settings`, and writes nothing, where a Type name is empty, two kinds share one create Type, two read entries share one Type, or a read entry repeats a create Type. It never checks a Type against GitHub.
12. **DSR-FR-RCLA** `publish_delivery_to_github()` refuses with `not_file_source` where the resolved source is not `file`, and with the error of the GitHub configuration where it is not `valid` (per `GPP-github-polling.md` GPP-FR-DEZO). A publish takes its edit turn (per `GDP-github-delivery-plan.md` GDP-FR-IRDD) before it resolves the source, so a publish that waited for another publish to complete is refused with `not_file_source`. A refused publish changes nothing.
13. **DSR-FR-GXSE** A publish reads the Flow file and validates it (per `FGV-flow-graph-validation.md` FGV-FR-02). An invalid Flow is refused with `flow_invalid` and its report. A valid Flow is created on GitHub through the `create_item` edit of `GDP-github-delivery-plan.md` (GDP-FR-UDOL), containers before their members, and then each `blocks` edge through the `add_edge` edit.
13. **DSR-FR-TDKJ** A publish also writes the HLD citation, the release, and the priority of each created item, through the `set_hld`, `set_release`, and `set_priority` edits of `GDP-github-delivery-plan.md`.
14. **DSR-FR-PTIT** A publish writes each item's references, footprint, and draft link, the `relates` edges, the Flow's references, the milestone order, and the file's layout into the per-machine state of `DMS-delivery-machine-state.md`, under the ids of the created items. The Flow's name and description stay in the file alone.
15. **DSR-FR-ULON** A publish records each created tracker item in the publish journal (per `DMS-delivery-machine-state.md` DMS-FR-RVJQ) before its next request. A failed publish stops, keeps the journal, and returns the error with the URL of each item created. A later publish of the same Flow reuses each journal entry and creates only the rest.
16. **DSR-FR-WEVP** A publish that completes sets the source choice to `github`, removes the journal, and returns the counts of the milestones, issues, and relations it created. The plan file stays unchanged.
17. **DSR-FR-OIAS** `export_delivery_to_file()` refuses with `not_github_source` where the resolved source is not `github`. It reads the plan through `load_github_delivery_plan(true)` (per `GDP-github-delivery-plan.md` GDP-FR-QSHX) and refuses with the error of that read.
18. **DSR-FR-RZUH** An export writes one Flow document of version `3` (per `FGV-flow-graph-validation.md` FGV-FR-07) to the plan file, with the Project's title as its name and each item, edge, and reference of the plan, its milestone items in milestone order. It replaces a plan file that exists. It writes no tracker reference, and it copies the plan's layout into the layout scope of the plan file.
19. **DSR-FR-JWYO** An export that completes sets the source choice to `file` and returns the id and the path of the plan file. It changes nothing on GitHub, and it keeps the overlay of the GitHub plan. An export that cannot store the settings restores the plan file that was there.
19. **DSR-FR-OJLB** `load_delivery_milestones(refresh)` resolves the source (DSR-FR-AECK). For `none` it answers the source with its reason and no milestone. For `github` it reads the plan through `load_github_delivery_plan(refresh)` (per `GDP-github-delivery-plan.md` GDP-FR-QSHX). For `file` it reads the Flow and its states through `FDL-flow-delivery.md` (FDL-FR-AZQM).
19. **DSR-FR-FQZD** The answer holds the plan's name and each milestone item in milestone order (per `../ui/FLO-flow.md` FLO-FR-MCFR), with its id, name, due date, state, leaf counts (per `FDL-flow-delivery.md` FDL-FR-IJXW), and count of blocked work items under it (per `FDL-flow-delivery.md` FDL-FR-KWMT). The first milestone whose state is neither `done` nor `dropped` is marked `current`.
19. **DSR-FR-RRDA** Each milestone of the answer also carries its `release`: the release name of the milestone (per `FDL-flow-delivery.md` FDL-FR-GYWL), or `null`. The answer lists each release once in `releases`, in the order of the first milestone that names it.
19. **DSR-FR-BIYW** The milestone order starts from the document order of a Flow file, and from the order of `GDP-github-delivery-plan.md` GDP-FR-HNEW for a GitHub plan. The answer carries the `read_at` and `stale` of a GitHub plan, and neither for a Flow file.
19. **DSR-FR-SKPX** `load_delivery_milestones` refuses with the error of the read it makes: a configuration or request error of a GitHub plan with no cache, and `flow_invalid` with the report for a Flow file that fails validation. It writes nothing.
20. **DSR-FR-LYMF** Each operation of this module logs its start, its outcome, its counts, and every error, handled ones included, through `LGC-logging.md`. No record carries a token, a Type name, an item name, a description, or a URL query.
21. **DSR-FR-CFQA** Each operation refuses with `no_project_open` when no project is open, and logs the refusal.

## Contract surface
### Tauri commands
- `"get delivery settings"` → `get_delivery_settings()` → `DeliverySettings`, with defaults applied. Invoked by `../ui/SET-project-settings.md` (SET-FR-WDYJ).
- `"set delivery settings (settings)"` → `set_delivery_settings(settings)` → `DeliverySettings`. Invoked by `../ui/SET-project-settings.md` (SET-FR-XUKD) and `../ui/MDL-map-delivery-lens.md` (MDL-FR-XUJY).
- `"take delivery plan notice"` → `take_delivery_plan_notice()` → `{ from, differs } | null`, where `from` is the project-relative path of the old file. Invoked by `../ui/MDL-map-delivery-lens.md` (MDL-FR-DZTN).
- `"get delivery source"` → `get_delivery_source()` → `DeliverySource`. Invoked by `../ui/MDL-map-delivery-lens.md` (MDL-FR-YTAP), `../ui/SMP-specification-map.md` (SMP-FR-TKUS), and `../ui/SET-project-settings.md` (SET-FR-WDYJ).
- `"publish delivery to github"` → `publish_delivery_to_github()` → `PublishResult`. Invoked by `../ui/MDL-map-delivery-lens.md` (MDL-FR-JRGK).
- `"export delivery to file"` → `export_delivery_to_file()` → `{ flow_id, path }`. Invoked by `../ui/MDL-map-delivery-lens.md` (MDL-FR-QIXG).
- `"load delivery milestones (refresh)"` → `load_delivery_milestones(refresh)` → `DeliveryMilestones`. Invoked by `../ui/PRL-project-line.md` (PRL-FR-UVZK).

### Events
- `"delivery source changed"` — payload `DeliverySource` (DSR-FR-EGFF).
- `"delivery plan moved"` — no payload: a notice waits (DSR-FR-AKUD). Consumed by `../ui/MDL-map-delivery-lens.md` (MDL-FR-DZTN).

```
DeliveryKind = "milestone" | "epic" | "feature" | "task" | "defect"
IssueKind = "epic" | "feature" | "task" | "defect"

DeliverySettings {
  source,            // { kind: "automatic" } | { kind: "github" } | { kind: "file", import_from?, old_file? }
  create_types,      // { epic, feature, task, defect } — Type names (DSR-FR-ZJMC)
  read_entries,      // { type, kind: IssueKind | "exclude" }[]
  untyped            // IssueKind | "exclude" | null
}

DeliverySource =
  | { kind: "github", project: { node_id, title, owner_login, number, url },
      repository: { host, owner, name }, configuration }   // GPP GithubPollingConfiguration
  | { kind: "file", flow_id, path }
  | { kind: "none", reason }   // "no_source" | "github_project_unset" | "delivery_file_missing"

DeliveryMilestones {
  source,            // DeliverySource
  plan_name,         // string | null — null for the source "none"
  milestones: {
    item_id, name,
    due,             // "YYYY-MM-DD" | null
    state,           // ItemDeliveryState.state (FDL-flow-delivery.md)
    leaf_counts,     // { not_started, drafting, in_progress, done, dropped }
    blocked_leaves,  // count of blocked work items under the milestone (DSR-FR-FQZD)
    current,         // true on one milestone at most (DSR-FR-FQZD)
    release          // release name, or null (DSR-FR-RRDA)
  }[],
  releases,          // release names in the order of their first milestone (DSR-FR-RRDA)
  read_at,           // GitHub plan alone, else null
  stale              // GitHub plan alone, else false
}

PublishResult {
  milestones, issues, relations,   // counts created
  created_urls                     // every tracker item created by this call
}
```

Errors are typed: `no_project_open`, `not_a_flow`, `invalid_delivery_settings`, `not_file_source`, `not_github_source`, `flow_invalid` with the report of `FGV-flow-graph-validation.md`, the GitHub configuration errors of `GPP-github-polling.md` GPP-FR-EHRC, and every error of `GDP-github-delivery-plan.md`. A failed publish carries `created_urls`.

This module reads and writes the settings through `PSS-project-settings-storage.md`, the plan file through `PST-project-storage.md`, GitHub through `GDP-github-delivery-plan.md`, and the per-machine state through `DMS-delivery-machine-state.md`.

## Non-functional requirements
- A source change with no import is a change of one setting. It converts and deletes nothing, so a choice made by mistake is undone by choosing again.
- A publish of a plan of several hundred items is bounded by the GitHub requests it needs, and a failure in the middle of one costs the author a retry, not a second copy of the plan on GitHub.
