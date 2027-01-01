# GitHub delivery plan

**Spec code:** `GDP`
**HLD:** FA-12, FA-13, DL-1

## Intent
The backend that reads and writes the project's delivery plan when its source is a GitHub Project (per `DSR-delivery-source.md`). The plan is the issues on the selected Project board, with their sub-issue hierarchy, their milestones, their blocked-by relations, their assignees, and the Project's `Status` field. GitHub is the plan's one source of truth: each edit the architect makes on the canvas goes to GitHub at once, and no local copy of the plan is ever written back. The module keeps a per-machine read cache so that the plan opens fast and offline. All tracker access goes through one tracker adapter, so another tracker can take GitHub's place later. The adapter sends a request again after a temporary failure, with a random wait, so that a batch of writes survives a rate limit. It never sends a create twice where GitHub can have made the issue, so a retry makes no duplicate. Out of scope: which source is active, which belongs to `DSR-delivery-source.md`; the rules of an item's state, which belong to `FDL-flow-delivery.md`; the overlaps, which belong to `FOA-flow-overlap-analysis.md`; the per-machine layout and overlay, which belong to `DMS-delivery-machine-state.md`; the claim of a ready issue, which belongs to `GPP-github-polling.md`; and Project fields other than `Status`, and comments.

## Functional requirements
1. **GDP-FR-QSHX** `load_github_delivery_plan(refresh)` refuses with `not_github_source` where `DSR-delivery-source.md` resolves another source (DSR-FR-AECK). It refuses with the configuration error of `GPP-github-polling.md` where the configuration is `invalid` (GPP-FR-DEZO). Where the configuration is `unchecked`, a load that reads GitHub first checks the configuration on the terms of GPP-FR-DEZO, records the result in the polling session as a poll does (per GPP-FR-XSKT and GPP-FR-PUXT), and goes on only where the result is `valid`. A load that answers from the read cache (GDP-FR-LKXA) makes no check.
2. **GDP-FR-ZGJB** Every request goes to the host of the polling repository (per `GPP-github-polling.md` GPP-FR-RGNM and GPP-FR-HSTD), with the secret of `GTS-github-token-storage.md` GTS-FR-13, through the GraphQL and REST bases of GTS-FR-PDWB.
3. **GDP-FR-BGIT** A read takes every item of the selected Project. A **plan issue** is an item that is an issue of the polling repository whose kind is mapped (per `DSR-delivery-source.md` DSR-FR-MKIG). A pull request, a draft item, an issue of another repository, an excluded issue, and an unmapped issue are not plan issues.
4. **GDP-FR-MYLM** The plan's milestones are every open milestone of the polling repository and every closed milestone that a plan issue names. Each one becomes a `milestone` item with the milestone's title as its name, its description less the release line (GDP-FR-PHUU), and its due date.
5. **GDP-FR-NFWA** A plan issue becomes an item of its kind, with the issue's title as its name and its body less its link lines (GDP-FR-YFYS) as its description. An issue item's id is `issue-<number>`, and a milestone item's id is `milestone-<number>`.
6. **GDP-FR-KBWK** An item's container is its parent issue where that parent is a plan issue whose kind can hold the item (per `FGV-flow-graph-validation.md` FGV-FR-YHFX). Otherwise it is the item of its milestone, and otherwise the top level.
7. **GDP-FR-JCAR** An item whose parent issue is a plan issue that cannot hold it is reported as **misplaced**, with the item and its parent.
8. **GDP-FR-SYSZ** A blocked-by relation between two plan items becomes a `blocks` edge from the blocking item to the blocked item. A relation that joins an item to its ancestor or descendant, or that closes a dependency cycle (per FGV-FR-KBLT and FGV-FR-PMTY), becomes no edge and is reported as **omitted**. Relations are taken in Project order.
9. **GDP-FR-URZL** A blocked-by relation to an open issue that is not a plan issue is an **external blocker** of the blocked item. It carries the issue's number, title, and URL.
10. **GDP-FR-QGFO** Each item carries its **tracker facts**: its reference (`issue` or `milestone`, number, URL), its state (`open` or `closed`), its close reason (`completed`, `not_planned`, or none), its `updated_at`, and, for an issue, its `Status` name, whether it is eligible for a claim (per `GPP-github-polling.md` GPP-FR-BOQX), its **assignees**: the logins of the issue's assignees in the order GitHub gives them, its label names, and the item of its own milestone, whatever its container. A milestone has no assignee and no label, and a read cache that holds no assignees for an issue gives an issue with no assignee.
11. **GDP-FR-CRRO** A read adds the overlay of `DMS-delivery-machine-state.md` (DMS-FR-WAUS): each item's references, footprint, and task link, the `relates` edges, the plan's references, and the milestone order. An overlay entry that names no plan item is kept and is not part of the plan.
11. **GDP-FR-YFYS** An issue's **link lines** are the lines of its body that start with `From the HLD:`, and each old line that starts with `HLD:` (per `HLI-hld-index.md` HLI-FR-BTMZ, HLI-FR-HVRC). The item's `hld` is the entry of each `From the HLD:` line, and each ID of an old line, split at commas and trimmed, in body order with no repeat. An issue with no link line has no `hld`.
11. **GDP-FR-PHUU** A milestone's **release line** is the first line of its description that starts with `Release:`. The trimmed text after it is the milestone's `release` (per `FGV-flow-graph-validation.md` FGV-FR-ZUMC). A defect's `release` is the text after `release:` of its first label that starts with `release:`.
11. **GDP-FR-AWXU** An issue's `priority` is the option of the Project's single-select field named `Priority`, compared without case, where the field exists and the option name is `high`, `normal`, or `low` without case. Otherwise it is the value of the issue's first label `priority:high`, `priority:normal`, or `priority:low`. Otherwise it is absent.
12. **GDP-FR-HNEW** An answer holds the plan as a Flow document of version `3` (per `FGV-flow-graph-validation.md` FGV-FR-01), with the Project's title as its name and the Project's short description as its description. Milestones come first, in the order of GDP-FR-XJDE. Issues follow in Project order.
13. **GDP-FR-XJDE** The milestones of an answer follow the milestone order of the overlay (DMS-FR-WAUS). The milestones it does not name come after them, by due date with undated ones last, then by number.
14. **GDP-FR-XWES** An answer also holds the tracker facts, the delivery state of each item (per `FDL-flow-delivery.md` FDL-FR-YIAZ), the overlaps (per `FOA-flow-overlap-analysis.md` FOA-FR-RSBH), and the **notices**: each unmapped Type with its issue count, the misplaced items, the omitted relations, and the count of skipped Project items.
15. **GDP-FR-YOSF** A successful GitHub read stores what it read, and nothing it derived, as the **read cache** of the selected Project in the repository store (per `RMS-repository-machine-storage.md` RMS-FR-OCPB). It replaces the previous cache of that Project.
16. **GDP-FR-URZY** Each change of a read cache, by a read or by an edit, emits `"github delivery plan changed"` with the Project node ID.
17. **GDP-FR-LKXA** With `refresh` false, a load answers from the read cache of the selected Project where one exists, and computes the states from the current tasks and runs. Where no cache exists, it reads GitHub. With `refresh` true, it reads GitHub.
18. **GDP-FR-GCJO** A GitHub read that fails answers from the read cache, marked `stale`, with the typed error. Where no cache of the Project exists, the load refuses with the error.
19. **GDP-FR-WEFV** Each answer carries `read_at`, the instant of the GitHub read that its tracker data comes from.
20. **GDP-FR-RJFS** At most one GitHub read runs at a time for one open project. A load that asks for a read while one runs waits for it and returns its answer.
21. **GDP-FR-VNNU** `apply_github_delivery_edit(edit)` applies one edit (GDP-FR-UDOL to GDP-FR-YBHD). It then reads each changed item again, updates the read cache, and returns the plan as a load with `refresh` false returns it.
22. **GDP-FR-GBDF** Before a tracker write, an edit reads each tracker item that it changes. Where an item's `updated_at` differs from the value the edit names, it refuses with `changed_on_tracker`, writes nothing, and the read cache takes the values it read. An edit that names the **value seen** does not compare `updated_at`. `rename`, `set_description`, `set_due`, `set_kind`, `set_status`, and `set_milestone` then compare their one field with the value that the author saw, refuse with `changed_on_tracker` where it differs, and give the value that the tracker holds now. The description compares without its link lines or its release line. `set_labels`, `create_label`, `set_assignees`, `add_edge`, and `remove_edge` then compare nothing.
    - *Why:* a comment on an issue moves its `updated_at` and is no reason to refuse a change of its status. Two edits that add to a set and remove from it do not undo each other.
23. **GDP-FR-UDOL** `create_item` creates a repository milestone for the kind `milestone`. For another kind it creates an issue with the create Type of that kind (per `DSR-delivery-source.md` DSR-FR-ZJMC), its parent and its milestone on the terms of GDP-FR-NJJZ, and adds the issue to the selected Project. It returns the new item's id.
24. **GDP-FR-CNVO** `create_item` refuses with `issue_type_unavailable` where the repository offers Types but not the create Type of the kind. A repository that offers no Type gets an issue with no Type, and only for the kind of the untyped choice; another kind is refused with `issue_type_unavailable`.
25. **GDP-FR-DTPB** `rename` writes an item's name as the issue or milestone title. `set_description` writes it as the body or the milestone description. `set_due` writes a milestone's due date, or removes it.
26. **GDP-FR-EJTS** `set_kind` writes the create Type of the new kind to the issue. A change to or from the kind `milestone` is refused with `kind_change_unsupported`.
27. **GDP-FR-NJJZ** `move` sets an issue's parent to its nearest container that is an issue, or removes the parent where there is none. It sets the issue's milestone to its nearest container that is a milestone, or removes the milestone where there is none. A milestone item has no container, and a `move` of one is refused with `kind_change_unsupported`.
28. **GDP-FR-YGXA** `add_edge` with the type `blocks` adds a blocked-by relation to the blocked issue, and `remove_edge` removes it. A `blocks` edge with a milestone at either end is refused with `milestone_edge_unsupported`.
28. **GDP-FR-KIMT** `add_external_blocker` adds a blocked-by relation from a plan issue to an open issue that the edit names by URL, and `remove_external_blocker` removes it. The URL is an issue address on the host of the polling repository, else the edit is refused with `tracker_url_refused`. An issue that is a plan issue is refused with `already_in_plan`, because it takes an edge.
28. **GDP-FR-QGYY** An issue that the token cannot read is refused with `tracker_item_not_found`, and a relation that GitHub refuses with `dependency_refused` and the reason of GitHub. A refusal writes nothing.
29. **GDP-FR-WAKG** `remove_item` with the mode `remove_from_board` removes the issue, and each plan issue under it, from the selected Project. The mode `close_not_planned` closes each of them with the reason not planned. For a milestone item, either mode also closes the milestone.
30. **GDP-FR-HULQ** `add_existing_issue` adds an issue of the polling repository to the selected Project, then moves it to the container the edit names. It refuses with `tracker_item_not_found` for no such issue or a pull request, with `already_in_plan`, and with `type_unmapped`.
30. **GDP-FR-EBKS** **Adopting** an issue makes an issue of the polling repository a plan item with the values of a row. It reads the issue, adds it to the selected Project where it is not in it, and writes its Type where the row changes it. Then it writes the other changed fields alone, in the order of `MPR-map-plan-proposals.md` MPR-FR-FBSH.
30. **GDP-FR-SECQ** An adoption refuses before its first write with `tracker_item_not_found` for no such issue or a pull request, and with `type_unmapped` where the Type after the row maps to no kind. An issue that is in the plan already is no refusal: only its changed fields are written.
30. **GDP-FR-AURA** An adoption that stops after a write refuses with a partial result (GDP-FR-WIJB) that names the issue and the fields written, and resumes on the terms of GDP-FR-RXUD.
31. **GDP-FR-YBHD** The overlay edits `set_references`, `set_footprint`, `link_task`, `unlink_task`, `add_edge` and `remove_edge` with the type `relates`, `set_plan_references`, and `set_milestone_order` write to `DMS-delivery-machine-state.md` (DMS-FR-VEHN). They make no GitHub request.
32. **GDP-FR-MSVS** An edit that needs several tracker writes stops at the first failure and refuses with `partial_edit` and the error. The writes it made stay on GitHub, and the plan it returns shows them.
32. **GDP-FR-WIJB** An issue edit that stops after a write refuses with a **partial result**. For a create it holds the number, the URL, and the node id of the new issue, and whether the Project item and the parent are written. For a field edit it holds the fields written and the `updated_at` of the issue after the last write. A milestone edit of `MPR-map-plan-proposals.md` MPR-FR-MMLS that stops after a write refuses with a partial result too: the fields written and the `updated_at` of the milestone after the last write.
32. **GDP-FR-RXUD** An issue edit can **resume** from a partial result. A create with an issue skips the create, reads that issue, and makes only the writes that are not done. A field edit of an issue or of a milestone writes only the fields that are not done, and checks `updated_at` against the partial result (GDP-FR-GBDF). An issue or a milestone that no longer exists refuses with `tracker_item_not_found`.
32. **GDP-FR-LQWE** A resumed create that holds no issue first lists the issues that the token's user created since a given instant, less each issue that the caller excludes. Where one has the exact title of the issue or of an earlier attempt, the edit resumes with it. Where none has, it creates the issue. Where the list fails, it refuses with that error and creates nothing.
32. **GDP-FR-HWLN** A resumed create of a milestone first reads every milestone of the repository, open and closed, with the creation instant of each. Where one has the exact title, was created at or after a given instant, and the caller does not exclude it, the edit resumes with it: it writes nothing and returns that milestone. Where none has, it creates the milestone on the terms of GDP-FR-DTMT. Where the read fails, it refuses with that error and creates nothing.
    - *Why:* a milestone create that ends in `github_outcome_unknown` can have made the milestone, so a second create refuses with `milestone_title_taken`.
32. **GDP-FR-TBON** A token that cannot read its user makes the list of GDP-FR-LQWE hold the issues of every user.
    - *Why:* a create that failed can still have made the issue, so a second create makes a duplicate on GitHub.
32. **GDP-FR-MHKY** The adapter types each failed request. `github_rate_limited` is a limit answer or a held request (per `GTC-git.md` GTC-FR-SQEX, GTC-FR-HZXW). `github_unavailable` is a 500, 502, 503, or 504. `github_unreachable` is a timeout or a broken connection. Any other refusal is `github_request_failed` with the status.
32. **GDP-FR-CJVB** A **temporary** error (`github_rate_limited`, `github_unavailable`, `github_unreachable`) sends the request again, up to 4 attempts in all. Before attempt `n`, the adapter waits a random time from zero to `min(20 s, 1 s × 2^(n-2))`. After `github_rate_limited` it waits until the hold ends (`GTC-git.md` GTC-FR-ZYFG). A wait over 60 s stops the request with its error.
32. **GDP-FR-FQSA** The waits of one request add up to 90 s at most. Where the next wait passes that, the request stops with its error. The lookup before a resend of a create (GDP-FR-WMQK) sends each of its reads once.
    - *Why:* an edit holds the edit queue while it waits, and no other edit of the project runs then.
32. **GDP-FR-WMQK** A read, and a write with the same result when sent twice, goes again on each temporary error. A create of an issue goes again only after `github_rate_limited`, once the lookup of GDP-FR-LQWE finds no issue. A create that ends in `github_unavailable` or `github_unreachable`, or whose answer names no number, refuses with `github_outcome_unknown`, and does not go again.
32. **GDP-FR-KLDW** A removal of a label, a sub-issue, or a blocked-by relation that is sent again counts as done where a later attempt answers 404. An add of a blocked-by relation that is sent again counts as done where a later attempt answers 422.
    - *Why:* the first attempt can have reached GitHub with its answer lost.
32. **GDP-FR-PKOL** A write that names an issue that the same edit created treats a `NOT_FOUND` answer as `github_unavailable`.
    - *Why:* GitHub can need a moment before its Project and sub-issue endpoints know a new issue.
32. **GDP-FR-CZSY** Each failed attempt logs the operation, the status, the GraphQL error type, the attempt number, and the wait, through `LGC-logging.md`. No record carries a body, a title, a token, or a URL query.
33. **GDP-FR-IRDD** At most one edit runs at a time for one open project. Edits apply in the order they arrive.
34. **GDP-FR-PIAQ** `open_tracker_link(url)` opens the OS default browser at the URL, and opens no page inside the application. It refuses with `tracker_url_refused` a URL that is not an HTTPS issue or milestone address of the polling repository, or the address of the selected Project.
35. **GDP-FR-UPXR** All tracker access goes through one **tracker adapter** interface: read the Project's items with their fields, read the milestones, create and update an issue, set its parent and its milestone, add and remove a blocked-by relation, add and remove a Project item, create, update, close, and reopen a milestone, read the open issues of a milestone, close an issue with a reason, add and remove its assignees and its labels, create a label, read the assignable people, and read and set the `Priority` field of a Project item. `github` is the one adapter.
36. **GDP-FR-QHQR** Each read and each edit logs its operation, its outcome, its counts, and its duration, and every error, handled ones included, through `LGC-logging.md`. No record carries a token, a title, a body, a Type name, or a URL query.
37. **GDP-FR-ZFQH** Each operation refuses with `no_project_open` when no project is open, and logs the refusal.
38. **GDP-FR-ICDW** `set_labels` adds the labels of its `add` list to an issue and removes the labels of its `remove` list. Only labels that exist in the repository are used. A name that does not exist refuses the edit with `label_unknown` and the name, and writes nothing. The edit creates no label. GDP-FR-IPZP is the one edit that does.
39. **GDP-FR-MVAA** `close_item` closes an issue with the reason `completed` or `not_planned`, and leaves it on the Project. It refuses an issue that is closed already with `no_change`. It writes no other field.
39. **GDP-FR-OWYX** `set_assignees` adds the logins of its `add` list to an issue and removes the logins of its `remove` list. A login that the issue holds is not added again. GitHub ignores the change with no error where the user has no push access, or where a person cannot be assigned. So the edit reads the issue again, and refuses with `assignee_refused` where the assignees are not as asked.
39. **GDP-FR-IPZP** `create_label` creates a label of the given name in the repository and adds it to an issue. Where a label has the name, compared without case, the edit creates none and adds that label. An empty name and a name of more than 50 characters refuse with `label_invalid` and write nothing. No tool of an agent makes this edit.
39. **GDP-FR-YCGM** `add_edge` with the type `blocks` refuses with `dependency_refused` and the reason, and writes nothing, where the edge joins an item to itself, to its ancestor, or to its descendant, or where it closes a dependency cycle.
39. **GDP-FR-WFIC** A write that GitHub refuses with the status 403, or with a GraphQL error of type `FORBIDDEN` or `INSUFFICIENT_SCOPES`, and that is no rate limit (GDP-FR-MHKY), refuses with `github_write_forbidden`.
40. **GDP-FR-KOWL** `set_status` sets the `Status` of an issue on the selected Project to the option of the given name. A name that is not an option of the Status field refuses the edit with `status_unknown`, and writes nothing.
40. **GDP-FR-FDHQ** `apply_github_delivery_edit` with a `set_status` edit hands the old and the new status to `FOR-factory-orchestrator.md` (FOR-FR-JNUT, FOR-FR-SGCY) after the write. Where the approval is refused, the answer is the plan with `approval_error`, and the edit is not refused.
41. **GDP-FR-RMNF** `set_parent` sets or removes the parent issue of an issue, and `set_milestone` sets or removes its milestone. Each is independent of the other and of the container of the item. `create_item` also takes optional `parent_id`, `milestone_id`, and `labels`. Where given, they replace the container rule of GDP-FR-NJJZ for the new issue.
42. **GDP-FR-QFQF** The adapter reads the names of the labels of the polling repository, the logins that an issue of it can be assigned to, the Types it offers, the options of the Status field, and the full detail of one issue: title, body, labels, Type, milestone, parent, sub-issues, state, close reason, `Status`, blocked-by relations, and `updated_at`. These reads change nothing, and only the reads of GDP-FR-PBSD and GDP-FR-WQEN update the read cache.
43. **GDP-FR-PBSD** For a proposal of `../tools/PPT-propose-plan-changes-tool.md`, each changed issue is read from GitHub and put into the read cache. Where a proposal names a milestone by number, or gives the title of a new milestone, every milestone of the repository is read from GitHub too, in one paged read, and put into the read cache. Where the cache changes, the change emits `"github delivery plan changed"`. A failed write of the cache does not stop the proposal.
44. **GDP-FR-WQEN** `read_github_plan_issue(number)` returns the full detail of one plan issue, read from GitHub now (GDP-FR-QFQF). A number that is not a plan issue of the read cache refuses with `tracker_item_not_found`, and no request goes to GitHub. The read changes nothing on GitHub. Where the `updated_at` or the `Status` that it read differs from the read cache, the read cache takes the issue as GitHub holds it, on the terms of GDP-FR-URZY.
45. **GDP-FR-KRMB** Where the GitHub read of `read_github_plan_issue(number)` fails, the answer holds the detail of the read cache, marked `stale`, with no labels, the typed error, and the `read_at` of the cache.
46. **GDP-FR-RPLM** `read_github_plan_milestones()` returns every milestone of the polling repository, open and closed, read from GitHub now with the adapter's paged read of every milestone. This is wider than the plan milestones of GDP-FR-MYLM. It puts what it read into the read cache and emits `"github delivery plan changed"` where the cache changes. Where that read fails, the answer holds the plan milestones of the read cache (GDP-FR-MYLM), marked `stale`, with the typed error and the `read_at` of the cache. Each milestone carries the count of open and the count of closed plan issues that the read cache holds for it. The read changes nothing on GitHub.
47. **GDP-FR-SMOP** `set_milestone_state` closes or reopens a milestone, through the adapter. It names the milestone of the repository by number and need not name a plan item, because a closed milestone that no plan issue names is no plan item (GDP-FR-MYLM) and a reopen must reach it. A close first reads the open issues of the milestone from GitHub (GDP-FR-UPXR). Where any of them is a plan issue, the edit refuses with `milestone_has_open_issues`, names the numbers of those issues, and writes nothing. The edit does not close an issue, and it does not remove an issue from the milestone. A reopen has no such check. An edit that names the state that the milestone has refuses with `no_change`. Like every edit of GDP-FR-GBDF, it refuses with `changed_on_tracker` where the `updated_at` differs. The row write of `MPR-map-plan-proposals.md` (MPR-FR-MMLS) also writes the title, description, and due date of a milestone by number, in one update, by the same rules.
48. **GDP-FR-DTMT** `create_item` of the kind `milestone`, and `rename` of a milestone, read every milestone of the repository first. Where another milestone, open or closed, has the new title, compared without case and without the space at either end, the edit refuses with `milestone_title_taken` and writes nothing.

49. **GDP-FR-XLST** `set_hld` writes the link of an issue as one `From the HLD: <entry>` line for each entry. It replaces each link line of the body, adds the lines at the end of the body where it had none, and removes each link line for an empty list. `set_description` keeps the link lines of the body.
50. **GDP-FR-LXYJ** `set_release` writes a milestone's release line, after the same rules as GDP-FR-XLST, and keeps the rest of the description. For a defect it sets the label `release:<name>` and removes each other label that starts with `release:`. A label that does not exist refuses the edit with `label_unknown` (per GDP-FR-ICDW).
51. **GDP-FR-JSPL** `set_priority` sets the option of the `Priority` field where the field exists and holds an option of that name. Otherwise it sets the label `priority:<value>` and removes each other `priority:` label. Where neither the option nor the label exists, it refuses with `priority_unavailable` and writes nothing.
51. **GDP-FR-OSBK** `set_hld`, `set_release`, or `set_priority` on an item whose kind does not hold that field refuses with `kind_change_unsupported` and writes nothing.

## Contract surface
### Tauri commands
- `"load github delivery plan (refresh)"` → `load_github_delivery_plan(refresh)` → `GithubDeliveryPlan`. Invoked by `../ui/MDL-map-delivery-lens.md` (MDL-FR-LZIE) and in-process by `DSR-delivery-source.md` (DSR-FR-OIAS) and `FDL-flow-delivery.md`, which reads its read cache (FDL-FR-JLUJ).
- `"apply github delivery edit (edit, seen)"` → `apply_github_delivery_edit(edit, seen?)` → `GithubDeliveryPlan`. Invoked by `../ui/MDL-map-delivery-lens.md` (MDL-FR-XJBV), `../ui/DBR-delivery-board.md` (DBR-FR-KTJS), and in-process by `DSR-delivery-source.md` (DSR-FR-GXSE).
- `"read github plan issue (number)"` → `read_github_plan_issue(number)` → `PlanIssueRead`. Invoked by `../ui/MIV-map-issue-view.md` (MIV-FR-EDKQ).
- `"open tracker link (url)"` → `open_tracker_link(url)` → nothing. Invoked by `../ui/FLO-flow.md` (FLO-FR-ULEM), `../ui/MDL-map-delivery-lens.md` (MDL-FR-BZHY), `../ui/DBR-delivery-board.md` (DBR-FR-XOOU), `../ui/MIV-map-issue-view.md` (MIV-FR-PGEC, MIV-FR-ZQAX), and `../ui/MPV-map-proposal-review.md` (MPV-FR-XNSC).

### In-process
- `read_github_plan_milestones()` → `PlanMilestoneRead`: GDP-FR-RPLM. Called by `../tools/PIR-plan-issue-read-tools.md` only; it is no Tauri command.
- `plan_facts` (GDP-FR-PBSD) also reads every milestone of the repository, and gives each milestone as it stands on GitHub, when a proposal names a milestone number or a new milestone title. Called by `../tools/PPT-propose-plan-changes-tool.md` only.

### Events
- `"github delivery plan changed"` — payload `{ project_node_id }` (GDP-FR-URZY). Consumed by `../ui/PRL-project-line.md` (PRL-FR-UVZK).

```
GithubDeliveryPlan {
  document,        // a Flow document of version 3 (FGV-FR-01)
  tracker,         // TrackerFacts[], one per item
  states,          // ItemDeliveryState[] (FDL-flow-delivery.md)
  overlaps,        // Overlap[] (FOA-flow-overlap-analysis.md)
  notices: {
    unmapped_types,      // { type: string | null, count }[]
    misplaced,           // { item_id, parent_item_id }[]
    omitted_relations,   // { blocked_item_id, blocking_item_id, reason: "lineage" | "cycle" }[]
    skipped              // count of Project items that are not plan issues
  },
  read_at,
  stale,           // true where a failed read answered from the cache (GDP-FR-GCJO)
  error            // the typed error of that read, or null
}

TrackerFacts {
  item_id,
  ref,             // { kind: "issue" | "milestone", number, url }
  state,           // "open" | "closed"
  close_reason,    // "completed" | "not_planned" | null
  updated_at,
  status,          // the Project Status name, or null; issues alone
  claim_eligible,  // GPP-FR-BOQX; issues alone
  assignees,       // string[] of logins; empty for a milestone
  labels,          // label names; empty for a milestone
  milestone_item_id, // the item of the issue's own milestone, or null
  external_blockers   // { number, title, url }[] (GDP-FR-URZL)
}

PlanMilestoneRead {
  milestones: {
    number, url, title,
    description,     // the whole description. The caller cuts it where it needs to.
    due,             // YYYY-MM-DD, or null
    state,           // "open" | "closed"
    updatedAt,
    openIssues,      // count of open plan issues, from the read cache
    closedIssues     // count of closed plan issues, from the read cache
  }[],
  stale,             // true where the GitHub read failed (GDP-FR-RPLM)
  error,             // the typed error of that read, or null
  readAt             // the instant of the GitHub read, or the read_at of the cache where stale
}

PlanIssueRead {
  issue: {
    number, url, title, body,
    issueType,       // the Type name, or null
    state,           // "open" | "closed"
    closeReason,     // "completed" | "not_planned" | null
    milestone,       // the milestone number, or null
    milestoneTitle,  // or null
    parent,          // the parent issue number, or null
    subIssues,       // issue numbers
    labels,          // label names; empty where stale
    status,          // the Project Status name, or null
    blockedBy,       // issue numbers
    updatedAt
  },
  stale,           // true where the GitHub read failed (GDP-FR-KRMB)
  error,           // the typed error of that read, or null
  readAt           // the read_at of the cache where stale, or null
}

GithubDeliveryEdit =
  | { kind: "create_item", item_kind, name, container_id, description?, due?, parent_id?, milestone_id?, labels? }
  | { kind: "rename", item_id, name, updated_at }
  | { kind: "set_description", item_id, description, updated_at }
  | { kind: "set_due", item_id, due, updated_at }
  | { kind: "set_kind", item_id, item_kind, updated_at }
  | { kind: "move", item_id, container_id, updated_at }
  | { kind: "add_external_blocker", item_id, url, updated_at }
  | { kind: "remove_external_blocker", item_id, url, updated_at }
  | { kind: "add_edge", from, to, type, updated_at }
  | { kind: "remove_edge", from, to, type, updated_at }
  | { kind: "remove_item", item_id, mode: "remove_from_board" | "close_not_planned", updated_at }
  | { kind: "add_existing_issue", number, container_id }
  | { kind: "set_labels", item_id, add, remove, updated_at }
  | { kind: "set_assignees", item_id, add, remove, updated_at }     // GDP-FR-OWYX; logins
  | { kind: "create_label", item_id, name, updated_at }             // GDP-FR-IPZP
  | { kind: "close_item", item_id, reason: "completed" | "not_planned", updated_at }
  | { kind: "set_status", item_id, status, updated_at }
  | { kind: "set_parent", item_id, parent_id, updated_at }       // parent_id: item id or null
  | { kind: "set_milestone", item_id, milestone_id, updated_at } // milestone_id: item id or null
  | { kind: "set_milestone_state", number, state: "open" | "closed", updated_at }   // GDP-FR-SMOP; a milestone of the repository by number
  | { kind: "set_hld", item_id, hld, updated_at }                     // GDP-FR-XLST; hld: feature ids
  | { kind: "set_release", item_id, release, updated_at }             // GDP-FR-LXYJ; release: name or null
  | { kind: "set_priority", item_id, priority, updated_at }           // GDP-FR-JSPL; "high" | "normal" | "low"
  | { kind: "set_references", item_id, artifact_ids }
  | { kind: "set_footprint", item_id, footprint }
  | { kind: "link_task", item_id, task_id }
  | { kind: "unlink_task", item_id }
  | { kind: "set_plan_references", references }
  | { kind: "set_milestone_order", milestone_ids }   // milestone item ids, first to last (DMS-FR-WAUS)
```

`seen` is `{ value }`, the value of the field that the author saw, or `null` for an empty field (GDP-FR-GBDF). A kind is `epic`, `feature`, `task`, or `defect`, and a milestone is an item id. A refusal of such an edit with `changed_on_tracker` carries `conflict: { current }`, the value that the tracker holds now.

The answer of `apply_github_delivery_edit` is the plan. After a `set_status` whose approval is refused, it also holds `approval_error`: `{ code, message }` (GDP-FR-FDHQ).

`container_id` is an item id or `null` for the top level. `updated_at` is the value of the tracker facts that the edit was made against; an edge edit names the blocked item's value.

Errors are typed: `no_project_open`, `not_github_source`, the configuration and request errors of `GPP-github-polling.md` GPP-FR-SUFH, `changed_on_tracker` with the value of the tracker where the edit names the value seen, `github_write_forbidden`, `assignee_refused`, `label_invalid`, `dependency_refused`, `milestone_has_open_issues`, `milestone_title_taken`, `issue_type_unavailable`, `kind_change_unsupported`, `milestone_edge_unsupported`, `label_unknown`, `priority_unavailable`, `status_unknown`, `no_change`, `tracker_item_not_found`, `already_in_plan`, `type_unmapped`, `partial_edit` with the error that stopped it and its partial result, `github_rate_limited`, `github_unavailable`, `github_outcome_unknown`, `tracker_url_refused`, `invalid_overlay` from `DMS-delivery-machine-state.md`, and `store_unavailable` from `RMS-repository-machine-storage.md`.

The read cache is `delivery/github/<project-node-id>.json` in the repository store. This module reads the delivery settings through `DSR-delivery-source.md`, tasks through `DRS-task-storage.md`, run states through `GRD-graduation.md`, and the overlay through `DMS-delivery-machine-state.md`.

## Non-functional requirements
- A load with `refresh` false answers from the cache without a network request, so the Map tab opens on the plan before GitHub answers.
- A read of a Project of several hundred issues uses paged GraphQL requests and does not issue one request for each issue.
- A read of the milestones of a repository uses paged requests and does not issue one request for each milestone.
- The read cache is a copy of what GitHub said. It is never the source of a write, and losing it costs one read.
- The waits of GDP-FR-CJVB come from a sleep and a random source that a test replaces, so no test waits for a real backoff.
