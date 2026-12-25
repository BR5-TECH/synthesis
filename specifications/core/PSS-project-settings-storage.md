# Project settings storage

**Spec code:** `PSS`
**HLD:** DR-2, GR-5, GR-7

## Intent
The persistence home for every **project-scoped** setting, partitioned into the two project storage scopes so the right fact lives in the right file: settings that are part of the project and committed to its `synthesis` branch, and settings that are per-machine state for the current checkout. The project-public store lives in the project's **synthesis root** (`SBS-synthesis-branch-storage.md`), so it is the same from every worktree. The project-local store lives inside the **active worktree**, so a fact that legitimately differs between checkouts — the comparison target a branch is reviewed against — differs with the checkout. Exposes typed Tauri commands per UI section so that the per-section dirty/save behaviour of `../ui/SET-project-settings.md` has a one-to-one backend counterpart. User-global (cross-project) settings, and the per-project facts that must stay stable across worktrees, live in the paired `GSS-global-settings-storage.md`.

## Contract surface
The module owns two persisted stores and one set of Tauri commands per UI consumer.

### Storage scopes
The project-public store is resolved in the synthesis root (per `SBS-synthesis-branch-storage.md` SBS-FR-HQEU). The project-local store is resolved inside the project's active worktree (per `WTC-worktree-context.md` WTC-FR-03).

- **Project-public** — `.synthesis/project.toml` inside the synthesis root, and the **Project agent files** in `.synthesis/agents/` beside it (PSS-FR-AGFL). Committed to the `synthesis` branch. Holds **target repo bindings**, **adapter configuration by id**, **plugin enablement** (which installed plugins are active in this project), **MCP server records** (PSS-FR-09), the **line-ending convention** every artifact write obeys, the optional **draft template** every new draft is created holding, the **Docker image configuration** the project's agentic work runs in — one entry per agentic CLI vendor (PSS-FR-22) — the three **shared loop settings** the conversation loop is bounded by (PSS-FR-TQMV, PSS-FR-HDBN, PSS-FR-WPKS), the four **graduation loop settings** every graduation run is bounded by (PSS-FR-QBNE, PSS-FR-HVSM, PSS-FR-RKTW, PSS-FR-JFCB), the **OpenSpec mode setting** (PSS-FR-IMDN), the **GitHub polling settings** — the selected GitHub Project, the polling interval, and the names of the Ready status and the In Progress status (PSS-FR-OPQD) — the **GitHub publication settings** — the parent issue Types, the sub-issue Type, the sub-issue milestone policy, and the root issue Type (PSS-FR-HWBG) — the **delivery settings** — the delivery source choice and the mapping between issue Types and plan kinds (PSS-FR-KZGG) — the **Factory settings** (PSS-FR-MOQI) — and other project-shared configuration.
- **Project-local** — `.synthesis/local.toml` inside the active worktree. **Gitignored**. Holds the **Commits panel state** (the selected mode and the configured target branch), the **Project panel state** (which folders the tree renders expanded and the panel's two local filters), the **Notes panel state** (the scope selector's position and the panel's filter text), the **publication remote selection** (the GitHub remote a draft publication reuses), the **GitHub pending claims** (PSS-FR-TXBB), the **Changes panel state** (which drafts folders the tree renders expanded and the panel's two filters), the **Docker-in-Docker settings** (PSS-FR-DIND), the **agent environment** (PSS-FR-VNPU), the **AI image checks** (PSS-FR-KWIM), and any other state specific to this machine for this checkout.

The third scope, **user-global**, is not owned here; it lives in `GSS-global-settings-storage.md` (recent projects, app preferences — theme and the main window's full-screen state — plugin and adapter registries, the GitHub token registry, the agentic integration registry, the AI API provider registry, the Docker backend configuration and its verification state, and the per-project slot holding layout preferences, the workspace state, the active worktree, the GitHub token binding, the agentic integration override, and the AI API integration override).

### Tauri commands

Shell / layout (per `../ui/SNV-shell-navigation.md`; persisted in the user-global per-project slot, not in either project store — payload per `GSS-global-settings-storage.md` GSS-FR-17, with the vertical panel's width carried as a fraction of the shell's inner width):
- `"load layout preferences"` → `load_layout_preferences`
- `"save layout preferences"` → `save_layout_preferences`

Workspace state (per `../ui/TAB-tabs.md` TAB-FR-WQPN, TAB-FR-HRVA; persisted in the user-global per-project slot, not in either project store — payload per `GSS-global-settings-storage.md` GSS-FR-WKST):
- `"load workspace state"` → `load_workspace_state` → `WorkspaceState | null`
- `"save workspace state"` → `save_workspace_state(state)` — whole-record write

```
WorkspaceState {
  version:    number,          // the shape of the record the shell wrote
  active_tab: string,          // the id of the active tab
  tabs:       PersistedTab[]   // in strip order
}
PersistedTab {
  id:     string,
  kind:   string,
  label:  string,
  pinned: bool,
  data:   string,                         // JSON the shell owns and validates
  scroll: { [surface: string]: number }   // scroll offsets of the tab
}
```

Settings window (per `../ui/SET-project-settings.md`):
- `"load project config"` → `load_project_config` (project-public)
- `"save project config"` → `save_project_config` (project-public)
- `"enable plugin"` → `enable_plugin` (writes project-public)
- `"disable plugin"` → `disable_plugin` (writes project-public)
- `"configure plugin (id, config)"` → `configure_plugin` (writes project-public)
- `"configure adapter (id, config)"` → `configure_adapter` (writes project-public)
- `"load project docker images"` → `load_project_docker_images` (project-public) → `ProjectVendorImageStatus[]`, one per agentic CLI vendor in a stable order, configured or not
- `"save project vendor image"` → `save_project_vendor_image(vendor, entry)` (writes project-public) → the updated `ProjectVendorImageStatus`, or a typed validation error
- `"build project vendor image"` → `build_project_vendor_image(vendor)` → `{ operation_id }`, or a typed refusal. Builds the vendor's configured Dockerfile locally, in the vendor's build context; publishes nothing
- `"cancel project vendor image build"` → `cancel_project_vendor_image_build(operation_id)` → the operation is asked to stop; the terminal result arrives on the event below

```
AgenticCliVendor = "claude_code" | "codex" | "opencode"

ProjectVendorImage {
  vendor:      AgenticCliVendor,
  image_name:  string,          // required
  tag:         string | null,   // optional; Docker's own default tag applies when absent
  dockerfile:  string | null    // optional; project-relative
}

ProjectVendorImageStatus {
  vendor,
  configuration:     "unset" | "configured",
  image_reference:   string | null,     // "<image_name>" or "<image_name>:<tag>"
  dockerfile:        string | null,
  dockerfile_state:  "absent" | "valid" | "invalid",
  dockerfile_problem:
      "absolute_path" | "escapes_project_root" | "not_a_regular_file" | null,
  graduation_state:  "usable" | "image_name_missing" | "dockerfile_invalid"
                   | "execution_unsupported"
}
```

The shared loop settings ride in the project-public payload `load_project_config` returns and `save_project_config` writes:

```
SharedLoopSettings {
  execution_timeout_ms:      integer | null,   // PSS-FR-TQMV; 1_000 ..= 21_600_000
  provider_call_deadline_ms: integer | null,   // PSS-FR-HDBN; 1_000 ..= 3_600_000
  retry_budget:              integer | null    // PSS-FR-WPKS; 1 ..= 10
}
```

`null` is the unset state of PSS-FR-ZLCF, in which each loop uses its own default.

The graduation loop settings ride in the same payload:

```
GraduationLoopSettings {
  graduation_pass_budget:         integer | null,   // PSS-FR-QBNE; 1 ..= 10
  graduation_stage_time_limit_ms: integer | null,   // PSS-FR-HVSM; 1_800_000 ..= 172_800_000,
                                                    //   a whole multiple of 1_800_000
  graduation_total_time_limit_ms: integer | null,   // PSS-FR-RKTW; 1_800_000 ..= 345_600_000,
                                                    //   a whole multiple of 1_800_000
  graduation_question_wait_ms:    integer | null    // PSS-FR-JFCB; 0 ..= 7_200_000,
                                                    //   a whole multiple of 300_000
}
```

`null` is the unset state of PSS-FR-YDCA, in which the graduation loop uses its own default. The settings of assisted work ride in the same payload, as `assisted_work: boolean | null` and `assist_attempts: integer | null` (PSS-FR-WQKD). In `project.toml` the keys are `graduationPassBudget`, `graduationStageTimeLimitMs` and `graduationTotalTimeLimitMs`. Typed errors of `save_project_config`: `graduation_pass_budget_invalid`, `graduation_stage_time_limit_invalid`, `graduation_total_time_limit_invalid` (PSS-FR-LFUZ).

The OpenSpec mode setting rides in the same payload:

```
ProjectConfigOpenSpec {
  openspec_mode: "auto" | "off"   // PSS-FR-IMDN; read: always present; write: absent leaves it unchanged
}
```

The graduation concurrency limit rides in the same payload:

```
GraduationConcurrencyLimit = integer | "unlimited"   // PSS-FR-JRWC; integer is 1 or more

ProjectConfigGraduation {
  graduation_concurrency_limit: GraduationConcurrencyLimit   // read: always present; write: absent leaves it unchanged
}
```

Validation refusals of `save_project_vendor_image`: `image_name_empty`, `dockerfile_absolute`, `dockerfile_escapes_project_root`, `dockerfile_not_a_regular_file`. Refusals of `build_project_vendor_image`: `dockerfile_unset`, `image_name_empty`, `build_already_running`, and `docker_backend_unverified` carried through from `GSS-global-settings-storage.md` GSS-FR-40.

Commits panel (per `../ui/CHG-changes.md`; project-local scope):
- `"load changes panel state"` → `load_changes_panel_state`
- `"save changes panel state"` → `save_changes_panel_state`

Project panel (per `../ui/LIB-library.md`; project-local scope):
- `"load library panel state"` → `load_library_panel_state`
- `"save library panel state"` → `save_library_panel_state`

Notes panel (per `../ui/NTS-notes.md`; project-local scope):
- `"load notes panel state"` → `load_notes_panel_state`
- `"save notes panel state"` → `save_notes_panel_state`

Changes panel (per `../ui/DRP-drafts-panel.md`; project-local scope):
- `"load drafts panel state"` → `load_drafts_panel_state`
- `"save drafts panel state"` → `save_drafts_panel_state`

Agent group settings (per `../ui/SET-project-settings.md` SET-FR-WOSJ, SET-FR-AGRZ; stored in the user-global per-project slot, PSS-FR-PARJ):
- `"load agent group settings"` → `load_agent_group_settings` → `AgentGroupSettings`, with the switch on and the timeout 60 when nothing was written
- `"save agent group settings"` → `save_agent_group_settings(settings)` → `AgentGroupSettings`, or the typed error `join_timeout_out_of_range` (PSS-FR-CQML)

Delegation settings (per `../ui/SET-project-settings.md` SET-FR-GHNK; stored in the user-global per-project slot, PSS-FR-PARJ):
- `"load delegation settings"` → `load_delegation_settings` → `DelegationSettings { time_limit_secs }`, 300 when nothing was written
- `"save delegation settings"` → `save_delegation_settings(settings)` → `DelegationSettings`, or the typed error `time_limit_out_of_range` (PSS-FR-RBDQ)

Docker-in-Docker (per `../ui/SET-project-settings.md` SET-FR-21; project-local scope):
- `"load docker in docker settings"` → `load_docker_in_docker_settings`
- `"save docker in docker settings"` → `save_docker_in_docker_settings`

Every save of a project-local section, the internal ones included, can return the refusal `local_store_unreadable` (PSS-FR-ZYDN).

### Events (Tauri event bus)

- `"project image build progress"` — emitted while a build runs. Payload: `{ vendor, operation_id, phase, completed?, total?, message }`.
- `"project image build finished"` — emitted exactly once per build. Payload: `{ vendor, operation_id, outcome: "succeeded" | "failed" | "cancelled", image_reference?, diagnostic? }`.

### Internal (Rust API, not registered as a Tauri command)

- `load_publication_remote_selection()` → `{ name, url } | null` and `save_publication_remote_selection(selection)` — the project-local GitHub remote a draft publication reuses, `null` clearing it (PSS-FR-TQFB). Neither is registered as a Tauri command; `GHP-github-publication.md` (GHP-FR-PWXA) is the only caller.
- `load_github_polling_settings()` → `{ project_node_id, interval_minutes, ready_status, in_progress_status }` and `save_github_polling_settings(settings)` — the project-public GitHub polling settings (PSS-FR-OPQD). Neither is registered as a Tauri command; `GPP-github-polling.md` (GPP-FR-NLPG) is the only caller.
- `load_github_publication_settings()` → `{ parent_issue_types, sub_issue_type, sub_issue_milestone_policy, root_issue_type, note_issue_type }` and `save_github_publication_settings(settings)` — the project-public GitHub publication settings (PSS-FR-HWBG). Neither is registered as a Tauri command; `GHP-github-publication.md` (GHP-FR-KVRH) is the only caller.
- `load_delivery_settings()` → `{ source, create_types, read_entries, untyped }` and `save_delivery_settings(settings)` — the project-public delivery settings (PSS-FR-KZGG). Neither is registered as a Tauri command; `DSR-delivery-source.md` reaches them in-process.
- `load_factory_settings()` → `FactorySettingsRecord` and `save_factory_settings(record)` — the project-public Factory settings (PSS-FR-MOQI). Neither is registered as a Tauri command; `FOR-factory-orchestrator.md` and `SPL-spend-and-limits.md` reach them in-process.

```
FactorySettingsRecord {               // the `factory` table of project.toml
  autonomy,                           // "step" | "batch" | "next_gate"
  milestoneAutonomy,                  // { itemId, level }[]
  hldPaths,                           // project-relative paths, or unset
  components,                         // { name, path }[]; path project-relative
  roles,                              // { planning, floor, reconcile, architecture }: agent id, each optional
  limits,                             // { scope: { kind: "milestone", itemId } | { kind: "release", name },
                                      //   money?: number, tokens?: integer }[]
  proofOfDelivery,                    // boolean
  maintainerActs                      // boolean (MNT-maintainer.md MNT-FR-RWWD)
}
```
- `load_github_pending_claims()` → `GithubPendingClaim[]` and `save_github_pending_claims(claims)` — the project-local pending claims (PSS-FR-TXBB), in the shape `GPP-github-polling.md` declares. Neither is registered as a Tauri command; `GPP-github-polling.md` (GPP-FR-DHQM) is the only caller.
- `read_docker_in_docker_settings()` → `{ enabled, socket_path, host_gateway, under_microsandbox, effective_socket_path }` — the project-local Docker-in-Docker settings with the socket path the platform default fills in (PSS-FR-MTJE). It is not registered as a Tauri command. `load_docker_in_docker_settings()` returns `{ enabled, socket_path, host_gateway, under_microsandbox, default_socket_path, support }` (PSS-FR-QWTN).
- `read_build_folders()` → the valid build folders of PSS-FR-FYLN, in their stored order. It is not registered as a Tauri command, and no user interface shows or changes the value.
- `resolve_project_vendor_image(vendor)` — returns the image reference the open project's committed configuration holds for that vendor, or the typed refusal `vendor_image_unconfigured`. It is the single read path an execution takes to the project's image (PSS-FR-30), it is not registered as a Tauri command, and it resolves to nothing but what `.synthesis/project.toml` records.

This module exposes **no recently-edited artifacts list** and no command that records or serves one (PSS-FR-12, PSS-FR-13). The Dashboard's Recently edited widget is served from the project's current artifact records and the filesystem instead, by `PST-project-storage.md`'s `list_recently_edited_artifacts` (PST-FR-31).

The registry reads `list_installed_plugins` and `list_agent_adapters` are owned by `GSS-global-settings-storage.md`; the Settings window consumes them to render its enablement/configuration controls but the enablement/configuration **writes** above are owned here.

## Functional requirements
1. **PSS-FR-01** Project-public and project-local are two independent stores; together with the user-global store (`GSS-global-settings-storage.md` GSS-FR-02) the three scopes are mutually exclusive — a key appears in exactly one scope, and if a value must be observed in more than one scope the spec designates the canonical one.
2. **PSS-FR-02** Project-public config is read from `<synthesis_root>/.synthesis/project.toml`. The file is created by `PST-project-storage.md::create_project` (PST-FR-02) and is always present for an opened project. It is committed to the `synthesis` branch (per `SBY-synthesis-branch-sync.md`), so every worktree of the repository reads the same file.
3. **PSS-FR-03** Project-local config is read from `<active_worktree>/.synthesis/local.toml`. The file is gitignored via `FSA-filesystem-access.md::ensure_gitignored`. If missing on open, defaults are returned and the file is created on first save. Because it is gitignored it is genuinely per-worktree: each checkout accumulates its own, and none is ever copied between worktrees.
4. **PSS-FR-04** Every save command writes its store atomically via `FSA-filesystem-access.md::write_toml_atomic`.
4. **PSS-FR-GHXF** Every change to `local.toml` is one read-modify-write. One in-process lock is held from the read of the file to the write of the new file, and the change replaces only its own section. So two saves of different sections that run at the same time both persist, and neither loses the section of the other.
4. **PSS-FR-ZYDN** In the read of a change to `local.toml`, only a missing file reads as an empty store. When the file exists but cannot be read or parsed, the save is refused with `local_store_unreadable`, the failure is logged, and the file is not written.
    - *Why:* A repair here replaces every other section of the file with its defaults to record one value.
5. **PSS-FR-05** Each save command corresponds to one logical section of `../ui/SET-project-settings.md` so that the UI's per-section dirty/save model (SET-FR-08 of that spec) is one-to-one with backend operations. `save_layout_preferences`, `save_workspace_state`, `save_changes_panel_state`, `save_library_panel_state`, and `save_notes_panel_state` are independent of every other save command and are not tied to any Project settings tab section — they are driven by the shell, the tab strip, the Commits panel, the Project panel, and the Notes panel respectively, not by the settings UI. `save_docker_in_docker_settings` is independent in the same way: the Docker section writes it at once from its Docker-in-Docker controls and it takes no part in the per-section dirty state.
6. **PSS-FR-06** `load_layout_preferences` and `save_layout_preferences` read and write the open project's layout through the user-global per-project slot (`GSS-global-settings-storage.md` GSS-FR-17) rather than either project store, so the shell's shape is a property of the project and survives a change of active worktree unchanged. When no project is open, the pair falls back to a global default slot under `FSA-filesystem-access.md::app_data_dir()`, so the first project opened inherits a sensible layout.
6. **PSS-FR-HQZO** `load_workspace_state` and `save_workspace_state` read and write the open project's workspace state through the user-global per-project slot (`GSS-global-settings-storage.md` GSS-FR-WKST), so the state is the same for every worktree of the project. `load_workspace_state` returns nothing when no state is saved or no project is open. `save_workspace_state` with no project open is a typed error.
7. **PSS-FR-07** Plugin **enablement** lives in project-public; `enable_plugin`, `disable_plugin`, and `configure_plugin` mutate only project-public. Plugin **installation** is user-global and owned by `GSS-global-settings-storage.md` GSS-FR-11.
8. **PSS-FR-08** Adapter **configuration** lives in project-public; `configure_adapter` mutates only project-public. Adapter **installation** is user-global and owned by `GSS-global-settings-storage.md` GSS-FR-12.
9. **PSS-FR-09** MCP server records are project-public: the `mcpServers` array of tables in `.synthesis/project.toml`. Their shape, their validation, and the commands that read and write them are `MCS-mcp-server-connections.md`'s (MCS-FR-EKPA).
10. **PSS-FR-10** Reading a missing or malformed project-local file is repaired to defaults; reading a missing or malformed project-public file is reported as a typed error (since it implies a damaged or wrong-versioned project), which `../ui/SET-project-settings.md` surfaces inline.
11. **PSS-FR-11** All commands listed above exist with typed payloads in the walking-skeleton build. Stub implementations may keep state in memory and persist nothing, provided the same shape is returned to the UI.
12. **PSS-FR-12** The project-local store holds **no recently-edited artifacts list**. No command of this module writes one, no artifact save records into one (per `PST-project-storage.md` PST-FR-17), and `.synthesis/local.toml` gains no such key however much a project is edited. The Dashboard's Recently edited widget reads the project's current artifact records and the modification times of their source files instead (per `PST-project-storage.md` PST-FR-31), so what the widget shows is the state of the project rather than a per-machine history of what this application saved.
13. **PSS-FR-13** This module's contract surface carries **no recently-edited command**: nothing here records an artifact as recently edited and nothing here serves an ordered list of artifact ids for that purpose. There is therefore no operation for a caller to invoke, and no second opinion anywhere about which artifacts are recent.
14. **PSS-FR-14** A `recently_edited` key found in an existing `.synthesis/local.toml` is **ignored on every read and dropped on the next write**. Reading the project-local store never applies it to any returned value, so persisted data from an earlier layout influences no command and no widget; and the next `save_*` command that rewrites that file writes the store without it, through `FSA-filesystem-access.md::write_toml_atomic` (PSS-FR-04), so the key does not survive. No migration command exists and none is needed: the key is dropped by the ordinary write path, and a project never written to again keeps a key that changes nothing.
15. **PSS-FR-15** The project-local store holds the **Commits panel state**: the panel's selected mode (`uncommitted` or `branch`) and its configured target branch name. `save_changes_panel_state(state)` persists it and `load_changes_panel_state()` returns it, so each machine — and each worktree, since the store is per-worktree (PSS-FR-03) — keeps its own comparison target rather than committing it to the repository. When no state has been persisted for the active worktree, `load_changes_panel_state()` returns the `uncommitted` mode with no target branch, and `../ui/CHG-changes.md` CHG-FR-06 supplies the initial target from the repository's default branch. This store never validates that the persisted branch still exists; a stale branch surfaces in the UI per `../ui/CHG-changes.md` CHG-FR-24.
15. **PSS-FR-MXLU** The Commits panel state also holds `artifact_type_filter` (`all_artifacts`, `all_files`, or one of the built-in artifact types), `text_filter`, and `collapsed_paths` (the folder keys the panel renders collapsed). Each field reads on its own, so one bad value resets only itself. With nothing saved they are `all_artifacts`, `""`, and `[]` (per `../ui/CHG-changes.md` CHG-FR-07).
16. **PSS-FR-16** Changing the project's active worktree (per `WTC-worktree-context.md` WTC-FR-08) re-resolves the project-local store against the new content root: the next load of each panel state and of the Docker-in-Docker settings reads the new worktree's file, and every save writes there. The project-public store is not re-resolved. No value is copied between worktrees.

17. **PSS-FR-17** The project-public store holds the project's **line-ending convention** — `lf` or `crlf` — read through `load_project_config` and written through `save_project_config`. It is project-public because it is a convention of the project that everyone who checks it out shares, and it defaults to `lf` when the key is absent. `PST-project-storage.md` PST-FR-22 normalises every artifact write to it, and it is the single value edited by both `../ui/STB-status-bar.md` STB-FR-16 and `../ui/SET-project-settings.md` SET-FR-10. Because `save_project_config` is a whole-store write, persisting a change to the convention carries every other project-public section through unchanged, and persisting any other section carries the convention through unchanged.

18. **PSS-FR-18** The project-local store holds the **Project panel state**: `expanded_paths` (the worktree-root-relative paths of the folders the Project panel renders expanded), `artifact_type_filter` (`all_artifacts`, `all_files`, or one of the ten built-in artifact types of `ASC-artifact-scanning.md` ASC-FR-02), and `text_filter` (the panel's in-tree search string). `save_library_panel_state(state)` writes the record whole — a caller changing one field supplies the other two unchanged — and `load_library_panel_state()` returns it, so each machine and each worktree keeps its own tree shape rather than committing it to the repository. When nothing has been persisted for the active worktree, `load_library_panel_state()` returns `{ expanded_paths: [], artifact_type_filter: "all_artifacts", text_filter: "" }`, the state `../ui/LIB-library.md` LIB-FR-12 and LIB-FR-15 render for a project first opened on this machine. This store never validates that a persisted path still names an existing folder: an absent path is returned unchanged rather than pruned, and `../ui/LIB-library.md` LIB-FR-16 decides what the tree does with it.

19. **PSS-FR-19** The project-local store holds the **Notes panel state**: `scope_position` (`entity`, `project`, or `all`) and `text_filter` (the panel's filter string). `save_notes_panel_state(state)` writes the record whole — a caller changing one field supplies the other unchanged — and `load_notes_panel_state()` returns it, so each machine and each worktree keeps its own view of the Notes panel rather than committing it to the repository. When nothing has been persisted for the active worktree, `load_notes_panel_state()` returns `{ scope_position: "entity", text_filter: "" }`. This store never validates that the persisted position is renderable: `entity` is returned unchanged even when no entity-scoped tab is active, and `../ui/NTS-notes.md` NTS-FR-09 decides what the panel renders in that case.

20. **PSS-FR-20** The project-local store holds the **Changes panel state**: `status_filter` (`active`, `archived`, `graduated`, `all`, or `published`), `text_filter` (the panel's filter string), and `expanded_folders` (the drafts-root-relative paths of the drafts folders the panel renders expanded, per `DRS-draft-storage.md` DRS-FR-29). `save_drafts_panel_state(state)` writes the record whole — a caller changing one field supplies the other two unchanged — and `load_drafts_panel_state()` returns it, so each machine and each worktree keeps its own view of the drafts tree rather than committing it to the repository. When nothing has been persisted for the active worktree, `load_drafts_panel_state()` returns `{ status_filter: "active", text_filter: "", expanded_folders: [] }`, the state `../ui/DRP-drafts-panel.md` DRP-FR-07 and DRP-FR-14 render for a worktree first opened on this machine. This store never validates that a persisted path still names an existing drafts folder: an absent path is returned unchanged rather than pruned, and `../ui/DRP-drafts-panel.md` DRP-FR-14 decides what the tree does with it. The paths recorded here name the panel's own folders and never a path inside a draft's file tree, which no store holds.

21. **PSS-FR-21** The project-public store holds the project's optional **draft template**: the Markdown text a new draft is created holding (per `DRS-draft-storage.md` DRS-FR-39). It is project-public because it is a convention of the project that everyone who checks it out shares, so it is committed with `.synthesis/project.toml` and resolves from the synthesis root like every other project-public value (PSS-FR-02, PSS-FR-16). It is read through `load_project_config` and written through `save_project_config`, which is a whole-store write on the terms of PSS-FR-17: persisting a template carries every other project-public section through unchanged, and persisting any other section carries the template through unchanged. **Unset and stored are distinct states.** While no template is configured the key is absent from `project.toml` and `load_project_config` reports the template as unset rather than as empty text, which is what tells `DRS-draft-storage.md` to create a draft on its empty-prompt terms (DRS-FR-06). A `save_project_config` carrying a template whose text is empty **removes the key** rather than recording an empty value, so deleting a template's content returns the project to the unset state and no configured empty template is ever persisted. A missing or malformed `project.toml` is the typed error of PSS-FR-10 rather than an absent template, so a damaged store is never read as a cleared one and `../ui/SET-project-settings.md` SET-FR-18 surfaces it instead of replacing what is configured. This store holds the template's text and nothing about how it is edited: the template is bytes here, exactly as the line-ending convention is a value here.

22. **PSS-FR-22** The project-public store holds the project's **Docker image configuration**: one entry per agentic CLI vendor — `claude_code`, `codex`, and `opencode` — each carrying an image name, an optional tag, an optional project-relative Dockerfile path, and an optional build context (PSS-FR-BCTX). It is project-public because the image a project's agentic work runs in is a property of the project that everyone who checks it out shares, so it is committed with `.synthesis/project.toml` and resolves from the synthesis root like every other project-public value (PSS-FR-02, PSS-FR-16). `load_project_docker_images()` returns one status per vendor whether or not that vendor is configured, so a caller never has to reason about an absent record, and `save_project_vendor_image(vendor, entry)` writes one vendor's entry on the whole-store terms of PSS-FR-17: persisting an image entry carries every other project-public section through unchanged, and persisting any other section carries every image entry through unchanged. No Docker backend value is stored here — the mode, the endpoint, and the CLI path are user-global and live in `GSS-global-settings-storage.md` (GSS-FR-35).
23. **PSS-FR-23** The **image name is required** and the **tag is optional**. An entry whose image name is empty once trimmed is refused with `image_name_empty` and nothing is written. Where a tag is configured the entry's image reference is `<image_name>:<tag>`; where it is omitted the reference is the image name alone and Docker applies its own default tag, `latest`. The reference this store composes is the single string a build targets (PSS-FR-26) and an execution resolves (PSS-FR-30), so neither composes one of its own.
24. **PSS-FR-24** The **Dockerfile path is optional and project-relative**. A configured path is validated through `FSA-filesystem-access.md` rather than a bare path predicate, against the project root `PST-project-storage.md` PST-FR-21 resolves every path against, and three things are refused: an absolute path with `dockerfile_absolute`, a path that escapes the project root with `dockerfile_escapes_project_root`, and a path that does not identify a regular file with `dockerfile_not_a_regular_file`. A refused save writes nothing and leaves the entry exactly as it was. An entry that configures a Dockerfile must also carry an image name, because that name is the build target and the reference graduation runs (PSS-FR-23). These rules do not depend on the build context (PSS-FR-BCTX): a Dockerfile lies inside the project whatever context the entry names.
25. **PSS-FR-25** `load_project_docker_images()` reports **what each vendor's entry is worth to this project**, in fields a surface can render without a second opinion. `configuration` is `unset` while the committed project holds no entry for that vendor and `configured` once it holds one. `dockerfile_state` tells an **absent optional Dockerfile** (`absent`) apart from a **configured one that is invalid for this project** (`invalid`, carrying the problem of PSS-FR-24) and from one that is valid here (`valid`). `graduation_state` is `execution_unsupported` for `opencode`, whose configuration is accepted and stored but which cannot be executed; `image_name_missing` where no image name is configured; `dockerfile_invalid` where a configured Dockerfile fails PSS-FR-24; and `usable` otherwise. `build_context` carries the configured value, or nothing, and `build_context_state` is `absent`, `valid`, or `invalid` on the same terms (PSS-FR-BCTX); the build context takes no part in `graduation_state`. Reading the store validates and mutates nothing: a Dockerfile that has been deleted since it was configured is reported `invalid` rather than removed from the entry.
26. **PSS-FR-26** `build_project_vendor_image(vendor)` builds the vendor's configured Dockerfile **locally**, using the entry's image reference as the build target and the entry's **build context** (PSS-FR-BCTX) as the build context, through the verified backend `GSS-global-settings-storage.md`'s `resolve_docker_backend()` returns (GSS-FR-40); an unverified backend refuses with `docker_backend_unverified` and starts nothing. In Bollard / Docker Engine mode the build runs over the Docker Engine connection at the configured endpoint and streams that connection's image-build output, and the Docker CLI path takes no part in it. In Docker CLI mode the build invokes the verified executable from the project root with the equivalent of `docker build --file <project-relative-Dockerfile> --tag <image[:tag]> <build-context>`, so a Dockerfile outside the context needs no other step. In Bollard mode a Dockerfile outside the context is placed as PSS-FR-BDFX states. Whichever backend runs it, the build **does not push, publish, log in to a registry, or modify registry state** — no `--push`, no registry login, no publish operation — and it writes neither an image reference nor a digest into the shipped vendor-image manifest (per `../infra/AVI-agent-vendor-images.md` AVI-FR-07). A vendor with no configured Dockerfile refuses with `dockerfile_unset`. A build context that no longer names an existing folder refuses with `build_context_not_a_directory` and starts nothing. The **project root** is the active worktree root at the time of the build (per `WTC-worktree-context.md` WTC-FR-03).
27. **PSS-FR-27** A build **starts as an indeterminate operation and may become determinate** once the backend reports a total. Each `"project image build progress"` event carries the vendor, the operation id, the phase the build is in, the optional completed and total values, and a message written to be displayed to the author. Backend output is read and republished as it arrives rather than at the end, and reporting never blocks the build or the window: a build that produces output faster than a consumer reads it still runs at the speed of the build. The operation additionally attributes through `PRG-progress-reporting.md` on that module's opt-in terms (PRG-FR-11), so the status bar shows a build in flight without this module reporting progress twice to one surface.
28. **PSS-FR-28** A build has **exactly one terminal result** — `succeeded`, `failed`, or `cancelled` — delivered once as `"project image build finished"`. A success names the image reference that was built. A failure carries a safe, user-displayable diagnostic: it names what the backend reported and carries no credential, no registry secret, and nothing the Docker daemon holds beyond the build's own output. A cancellation is explicit — it follows `cancel_project_vendor_image_build` and nothing else — and leaves the project's image configuration exactly as it was. No terminal result of any kind rewrites `.synthesis/project.toml`: a build reads the entry and never edits it.
29. **PSS-FR-29** **At most one build runs for a project at a time.** A second `build_project_vendor_image` while one is running refuses with `build_already_running` and starts nothing. A terminal result of any kind releases the project at once, so a failed build neither blocks nor delays a later one; and nothing here retries a build, whatever it failed on — another build happens because the author asked for one.
30. **PSS-FR-30** `resolve_project_vendor_image(vendor)` is the single read path an execution takes to the project's image, and it resolves **only what the committed project configures**: the entry's image reference, or `vendor_image_unconfigured` where the project holds no entry or no image name for that vendor. There is no fallback to the shipped vendor image of `../infra/AVI-agent-vendor-images.md` and no other source it can resolve from, so a project that configures nothing runs nothing. It is not registered as a Tauri command, so no frontend call reaches it; `../tools/EAC-execute-agent-cli.md` calls it on every launch (EAC-FR-38).
30. **PSS-FR-KWIM** The project-local store holds the **AI image checks** of `AAP-ai-api-integrations.md` AAP-FR-VKMX in a section of its own: one entry per provider, normalised base URL, and model id, with the result, the check time, and `images_enabled`. It is never written to `.synthesis/project.toml`. An entry of another shape is ignored on read and costs only itself.
30. **PSS-FR-VNPU** The project-local store holds the **agent environment** of `DVC-devcontainer-environment.md` DVC-FR-EVZD in a section of its own. It is never written to `.synthesis/project.toml`, and because the store is per worktree (PSS-FR-03), the value is per worktree. Where it is `devcontainer`, no launch reads `resolve_project_vendor_image`, and the vendor image entries stay stored unchanged.
31. **PSS-FR-JRWC** The project-public store holds the **graduation concurrency limit**: how many graduation runs may hold a project slot at the same time (per `GRD-graduation.md` GRD-FR-KKKN). Stream runs and direct runs count together. The limit is a positive integer or the named value `unlimited`, and it defaults to one.
    - *Why:* One is the safe default because a second agent working at the same time competes for the machine, and the author raises it only when they want that.
32. **PSS-FR-KMBT** A stored integer below one, a stored value that is not an integer, and a stored text other than `unlimited` are repaired to one on read, on the terms PSS-FR-10 repairs any malformed project-public value. A stored positive integer is read as it is, even where the Implementation section does not list it.
33. **PSS-FR-FHQU** `unlimited` is stored as the text `unlimited` and never as an integer. `load_project_config` returns the limit as a positive integer or the text `unlimited`. `save_project_config` writes an integer below one as one.
34. **PSS-FR-ZVSD** A `save_project_config` payload that names no concurrency limit leaves the stored limit as it stands. A payload that names one stores it. A saved limit that is higher than the stored one offers every graduation queue a dispatch at once (per `GRD-graduation.md` GRD-FR-IJKV).
35. **PSS-FR-LGKY** A project that stores its limit under the earlier key `streamConcurrencyLimit` keeps that limit. Where `graduationConcurrencyLimit` is absent, `load_project_config` reads `streamConcurrencyLimit` as the graduation concurrency limit, and PSS-FR-KMBT repairs it in the same way. Where `graduationConcurrencyLimit` is present, it is the limit and `streamConcurrencyLimit` is not read. A `save_project_config` payload that names a limit stores it under `graduationConcurrencyLimit` and removes `streamConcurrencyLimit` from `project.toml`. A payload that names no limit leaves both keys as they stand.
36. **PSS-FR-TQMV** The project-public store holds one shared **execution timeout**: how long one agent turn may run before it is stopped, in milliseconds. It governs every conversation turn whose provider stores no turn timeout of its own (per `../ai/CVL-conversation-loop.md` CVL-FR-16). No graduation turn reads it (per `../ai/GRL-graduation-loop.md` GRL-FR-REPL). Valid values are integers from 1,000 to 21,600,000.
37. **PSS-FR-HDBN** The project-public store holds one shared **provider-call deadline**: how long one call to a model may run before it is abandoned, in milliseconds. It governs every loop that calls a model, which today is `../ai/CVL-conversation-loop.md` alone (CVL-FR-17). Valid values are integers from 1,000 to 3,600,000.
38. **PSS-FR-WPKS** The project-public store holds one shared **retry budget**: how many physical attempts the conversation loop may spend on one provider call (per `../ai/CVL-conversation-loop.md` CVL-FR-19). Valid values are integers from 1 to 10. The graduation loop does not read it.
39. **PSS-FR-ZLCF** Each shared setting is **unset or stored**, and the two states are distinct. An unset setting has no key in `project.toml` and leaves each loop at its own default. A value outside its bounds, or one that is not an integer, is repaired to unset on read; a malformed file stays the typed error of PSS-FR-10.
    - *Why:* One value for two loops is only safe where the author chose it, so an absent setting must leave each loop at the bound its own module states.
40. **PSS-FR-JXOU** The three shared settings, the three graduation loop settings and the graduation concurrency limit are read through `load_project_config` and written through `save_project_config`, which is a whole-store write on the terms of PSS-FR-17. A caller that reads a setting reads the committed project and no cache, so every read reports what the store holds at that moment.

40. **PSS-FR-QBNE** The project-public store holds the **graduation pass budget**: how many passes a graduation run that is not a merge run may take before it rests for the author (per `../ai/GRL-graduation-loop.md` GRL-FR-ARPX). Valid values are the integers from 1 to 10. The default is 2. A merge run does not read it.
40. **PSS-FR-HVSM** The project-public store holds the **graduation stage time limit**: how long one graduation turn may run, in milliseconds. It bounds every work, review, merge work, merge review and semantic rebase turn. Valid values are the whole multiples of 1,800,000 from 1,800,000 to 172,800,000. The default is 10,800,000, which is 3 hours.
40. **PSS-FR-RKTW** The project-public store holds the **graduation total time limit**: how much working and reviewing time one graduation run may use, in milliseconds (per `GRD-graduation.md` GRD-FR-UTTX). It applies to merge runs too. Valid values are the whole multiples of 1,800,000 from 1,800,000 to 345,600,000. The default is 18,000,000, which is 5 hours.
40. **PSS-FR-JFCB** The project-public store holds the **question wait**: how long a turn waits inside an escalation call for the author's answer, in milliseconds (per `../tools/ESU-escalate-to-user-tool.md` ESU-FR-MAWY). Valid values are the whole multiples of 300,000 from 0 to 7,200,000. The default is 1,800,000, which is 30 minutes. The value 0 means that the call does not wait.
40. **PSS-FR-YDCA** Each graduation loop setting is **unset or stored**. An unset setting has no key in `project.toml` and takes its default. A stored value outside its bounds, not an integer, or not a valid step is repaired to unset on read. A malformed file stays the typed error of PSS-FR-10.
40. **PSS-FR-OWGI** A `save_project_config` payload that names no graduation loop setting leaves it as it stands. A payload that names one as `null` clears it to unset. A payload that names one with a valid value stores it.
40. **PSS-FR-LFUZ** A `save_project_config` payload that names a graduation loop setting with a value that is not valid is refused whole with the typed error of that setting, and nothing is written.
40. **PSS-FR-WQKD** The project-public store holds the two settings of assisted work (per `AWK-assisted-work.md` AWK-FR-BHTR): `assistedWork`, a boolean, unset as off, and `assistAttempts`, 1 to 10, unset as 3. A payload that names neither leaves them; `null` clears one. A number out of range is refused with `assist_attempts_invalid`, and nothing is written.
40. **PSS-FR-IMDN** The project-public store holds the **OpenSpec mode setting**: `auto` or `off` (per `OSM-openspec-mode.md` OSM-FR-UILN). `auto` is the unset state and has no key in `project.toml`. `off` is stored as `openspecMode = "off"`.
40. **PSS-FR-JXKK** A stored `openspecMode` that is not the text `off` reads as `auto`, and the next write of the project-public store drops it.
40. **PSS-FR-HVUZ** A `save_project_config` payload that names no `openspec_mode` leaves the setting as it stands. A payload that names `off` stores it, and a payload that names `auto` removes the key. Any other value is refused whole with `openspec_mode_invalid`, and nothing is written.

41. **PSS-FR-TQFB** The project-local store holds the **publication remote selection**: the `name` of a configured Git remote and its canonicalized `url`, written by `save_publication_remote_selection(selection)` and read by `load_publication_remote_selection()`. It is project-local because it is one author's choice on one machine rather than a convention of the project.
42. **PSS-FR-NKRE** The selection is a **hint and never an authority**: this module validates neither the remote's presence nor the token's access, and returns a stored selection unchanged for its reader to reject (per `GHP-github-publication.md` GHP-FR-HVQG). `save_publication_remote_selection(null)` clears it, and a missing or malformed value reads as `null`.
43. **PSS-FR-OPQD** The project-public store holds the **GitHub polling settings**: the selected GitHub Project's stable node ID, the polling interval in minutes, the Ready status name, and the In Progress status name. Each is unset or stored, an unset value has no key, and writing one carries every other project-public section through unchanged on the terms of PSS-FR-17.
44. **PSS-FR-CNZO** A stored interval that is not one of `1`, `5`, `15`, `30`, and `60`, and a stored Project node ID or status name that is not a non-empty string, each read as unset. A polling settings table that holds no status name reads both status names as unset. A malformed file stays the typed error of PSS-FR-10.
45. **PSS-FR-TXBB** The project-local store holds the **GitHub pending claims**: a list of records, each naming a repository host, owner, and name, an issue number, an issue URL, a Project node ID, an optional shadow draft ID, and the claim instant. Writing the list carries every other project-local section through unchanged.
46. **PSS-FR-TXJV** A pending claim record that is malformed or incomplete is dropped on read. A record without a repository host reads as `github.com`. A missing list reads as empty. The pending claims are never written to the project-public store, so they are never committed.
47. **PSS-FR-HWBG** The project-public store holds the **GitHub publication settings** in a table of their own, apart from the polling settings: the parent issue Types, the sub-issue Type, the sub-issue milestone policy, the root issue Type, and the note issue Type. An unset value reads as its default: `Feature`, `Task`, `inherit_parent`, no root issue Type, and `Feature`.
48. **PSS-FR-RDXE** A stored publication value that is not valid reads as its default: an empty Type list, a blank Type name, and an unknown milestone policy. A blank root issue Type reads as no Type, and no Type is stored as an absent value. A Type GitHub does not list is valid. A malformed file is the typed error of PSS-FR-10.
48. **PSS-FR-EKOV** An absent note issue Type reads as `Feature`. A note issue Type of No Type is stored as an empty string and reads as No Type, so No Type stays distinct from the unset default.
49. **PSS-FR-VCZM** Writing the publication settings carries every other project-public section through unchanged on the terms of PSS-FR-17, the polling settings included. Writing the polling settings carries the publication settings through unchanged. The settings are never written to the project-local store.
49. **PSS-FR-KZGG** The project-public store holds the **delivery settings** in a table of their own: the source choice, the create Type of each issue kind, the read entries, and the untyped choice (per `DSR-delivery-source.md` DSR-FR-HOEW and DSR-FR-ZJMC). An unset create Type reads as `Epic`, `Feature`, `Task`, and `Bug`, and an unset source choice reads as `automatic`.
49. **PSS-FR-KZYD** Writing the delivery settings carries every other project-public section through unchanged on the terms of PSS-FR-17, and writing any other section carries the delivery settings through unchanged.
49. **PSS-FR-MOQI** The project-public store holds the **Factory settings** in a `factory` table of their own (per `FOR-factory-orchestrator.md` FOR-FR-KQRA): `autonomy`, `itemAutonomy`, `mergeRule`, `featureMergeRules`, `shelf`, `focus`, `hldPaths`, `components`, `roles`, `limits`, `proofOfDelivery`, and `maintainerActs`. They are project-public because the whole team works to one HLD, one set of rules, and one set of limits.
49. **PSS-FR-YIKN** A save of the Factory settings is refused whole with `factory_settings_invalid` and the key, where: a level or a merge rule is not one of its values; an HLD path or a component path is empty, absolute, or holds a `..` segment; two HLD paths are equal; a component name is empty or repeats; a shelf date is no date; or a limit breaks `SPL-spend-and-limits.md` SPL-FR-OPOU.
49. **PSS-FR-BDKK** An entry of `itemAutonomy`, `featureMergeRules`, or `shelf` that names an empty id is refused the same way, with its key.
49. **PSS-FR-FEPC** A stored `milestoneAutonomy` is read as entries of `itemAutonomy`. Where both name one item, `itemAutonomy` wins. The next write of the Factory settings stores `itemAutonomy` alone.
49. **PSS-FR-GIIE** Each Factory key has a default: `autonomy` is `step`, `mergeRule` is `ask`, `itemAutonomy`, `featureMergeRules`, `shelf`, `components`, and `limits` are empty, `focus`, `hldPaths` (per `HLI-hld-index.md` HLI-FR-MNWL), and each role slot are unset, `proofOfDelivery` is true, and `maintainerActs` is false. An unset role slot takes the default agent of `FDS-factory-discussions.md` FDS-FR-DIKX.
49. **PSS-FR-IAOY** On read, a stored Factory value that is not valid reads as its default, and an entry of `itemAutonomy`, `featureMergeRules`, `shelf`, `components`, or `limits` that is not valid is dropped. The next write of the Factory settings drops what the read repaired.
49. **PSS-FR-PSOP** Writing the Factory settings carries every other project-public section through unchanged on the terms of PSS-FR-17, and writing any other section carries the Factory settings through unchanged.
49. **PSS-FR-FYLN** The project-public store holds the project's **build folders**: the project-relative folders that hold build output or installed dependencies, such as `node_modules`. They are the array of texts `buildFolders` in `project.toml`, which the author edits in the file. An absent key is an empty list. A Docker launch puts each of them on a Docker volume (per `../tools/EAC-execute-agent-cli.md` EAC-FR-BRBW). They are project-public because the folders are a property of the project's build.
49. **PSS-FR-NJSG** On read, an entry of `buildFolders` is dropped with a `WARN` where it is not a text, is empty or absolute, holds a `.` or `..` segment, a comma, a backslash or a line break, starts with `.git` or `.synthesis` as its first segment, or equals, lies in, or holds an earlier entry. Entries after the first 16 valid ones are dropped in the same way. A slash at the end is removed. A `project.toml` that cannot be read gives an empty list. A write of another section carries the stored array through unchanged on the terms of PSS-FR-17.
50. **PSS-FR-BCTX** The **build context** is optional and names a folder. An absent or empty value means the project root. A value is either project-relative or absolute. A relative value resolves against the project root and may leave it, for example `../certs`. An absolute value is machine-specific, is stored exactly as given, and is committed with the entry. The folder must exist and must be reachable through `FSA-filesystem-access.md` as a grant limited to that folder. A value that does not name an existing folder is refused with `build_context_not_a_directory`. A refused save writes nothing and leaves the entry as it was.
51. **PSS-FR-BDFX** In Bollard mode the build sends the build context as a tar archive. When the Dockerfile lies inside the context, the build sets the `dockerfile` option to the Dockerfile path relative to the context and adds no other file. When it lies outside the context, the build adds the Dockerfile to the archive under the name `.pss-Dockerfile`, sets `dockerfile` to that name, and leaves the Dockerfile bytes unchanged. The archive then holds no other entry of that name. The build sees the context only.
52. **PSS-FR-DIGN** The application reads `.dockerignore` from the root of the build context only. In Bollard / Docker Engine mode no other ignore file takes part in a build, because the application packs the context itself. A Dockerfile-specific ignore file (`<Dockerfile>.dockerignore`) is out of scope: the application neither reads nor writes it, and in Docker CLI mode the Docker CLI decides whether it applies.
53. **PSS-FR-AGFL** The project-public scope holds the **Project agents**, one file per agent: `<synthesis_root>/.synthesis/agents/<id>.toml`, where `<id>` is the agent's opaque id (per `AGR-agent-registry.md` AGR-FR-03). The files are committed to the `synthesis` branch. A create writes one new file, an update rewrites that one file, and a delete removes that one file. Two contributors who change different agents cause no merge conflict.
54. **PSS-FR-AGKY** A Project agent file holds persona fields only, as TOML keys: `nickname`, `title`, `modelId`, `reasoning`, `instructions`, `voice`, `skills`, the array of selected project skill paths (per `AGR-agent-registry.md` AGR-FR-IGIL), and `disabledSkills`, the array of the synthesis skill paths the agent turns off (per AGR-FR-HMVQ). A file with no `skills` or `disabledSkills` key reads that key as an empty list. It holds no id, no timestamp, no provider, no URL, no key, and no secret. A key not named here is ignored on read and is dropped on the next write of that file. Every write goes through the atomic write of PSS-FR-04.
55. **PSS-FR-AGRD** Listing the Project agents reads every `*.toml` file of `.synthesis/agents/`. An absent folder is an empty list rather than an error. A file that cannot be parsed, whose name is not a valid id, or whose nickname fails the nickname rule (per `AGR-agent-registry.md` AGR-FR-04) is skipped and logged, and it does not stop the other files from loading.
56. **PSS-FR-AGWT** The Project agents are the same from every worktree (per `SBS-synthesis-branch-storage.md` SBS-FR-MJRC). A change of the active worktree lists the same agents.
57. **PSS-FR-DIND** The project-local store holds the project's **Docker-in-Docker settings** in a section of their own: `enabled` (a boolean), `socket_path` (text), `host_gateway` (a boolean), and `under_microsandbox` (one of `vm_daemon` and `host_socket`). `enabled` and `host_gateway` default to `false`. An empty `socket_path` means the platform default. `under_microsandbox` defaults to `vm_daemon`. It selects how a graduation launch gets Docker where the isolation is Microsandbox: `vm_daemon` keeps the launch in the VM with a Docker daemon of its own, and `host_socket` gives up the VM and makes the launch a Docker launch with the host Docker socket (per `../tools/EAC-execute-agent-cli.md` EAC-FR-SNMS). It has no effect while the isolation is None. They are project-local because the Docker socket is a fact of one machine, and a setting that gives a container access to the host Docker daemon is never committed or shared. They are never written to `.synthesis/project.toml`. Because the store is per worktree (PSS-FR-03), the values are per worktree.
58. **PSS-FR-QWTN** `save_docker_in_docker_settings(settings)` writes the four values whole, as one record, and leaves every other section of `local.toml` unchanged. `load_docker_in_docker_settings()` returns the four stored values and two values the application reads from the platform: `default_socket_path` and `support`. `default_socket_path` is `/var/run/docker.sock` on Linux and on macOS, and empty on Windows. `support` is `supported` on Linux, `best_effort` on macOS and `unsupported` on Windows. When nothing is stored, or no project is open, the load returns the defaults. Each stored value is read on its own, so one damaged value costs only itself and reads as its default.
59. **PSS-FR-VRHC** The save trims the socket path. A non-empty path must be absolute and must hold no comma and no line break. A path that breaks this rule is refused with `docker_socket_path_invalid` and nothing is written. A save that sets `enabled` on a platform whose `support` is `unsupported` is refused with `docker_in_docker_unsupported` and nothing is written. A save whose `under_microsandbox` is not `vm_daemon` or `host_socket` is refused and nothing is written. The save never checks that the socket exists, because the author may start Docker after the save. The check belongs to the start of a run (per `GSU-graduation-start.md` GSU-FR-RQDS) and to the launch (per `../tools/EAC-execute-agent-cli.md` EAC-FR-HWQN).
60. **PSS-FR-MTJE** The application reads the Docker-in-Docker settings through one internal function that returns the stored values and the effective socket path: the stored path, or `default_socket_path` when the stored path is empty. `GSU-graduation-start.md` (GSU-FR-RQDS) and the graduation driver, which hands the settings to the executor (per `../tools/EAC-execute-agent-cli.md` EAC-FR-DKRS), are its callers. The function is not a Tauri command. The model, a task field and an agent output have no route to it.
61. **PSS-FR-CQML** The project has **agent group settings**: a switch, on by default, and a join timeout in seconds, 60 by default. A value that was saved stays as it was saved. "load agent group settings" and "save agent group settings" read and write them. A save refuses a timeout below 5 or above 600.
62. **PSS-FR-PARJ** Agent group settings are stored in the user-global per-project slot (per `GSS-global-settings-storage.md` GSS-FR-ARIP) and never in a file of the project. A project that is cloned to another machine starts with the switch on.
63. **PSS-FR-RBDQ** The project has a **delegation time limit** in whole seconds, 300 by default. A save refuses a value below 30 or above 3600. It is stored in the user-global per-project slot and never in a file of the project.
64. **PSS-FR-XTGT** The project-local store holds the **executor pool** of the project, with its image way (per `EXP-executor-pool.md` EXP-FR-STOR). A missing or damaged field reads on the terms of EXP-FR-STOR.
65. **PSS-FR-HGLC** The project-local store holds the **machine sizes** of the project in a section of their own, with the provider id as the key. Each entry holds the size, its confirmed price, its architecture, and a digest of the terms of the confirmation (per `MSZ-machine-size.md` MSZ-FR-ELES). It holds no account id. A write of one entry leaves the others unchanged.

## Non-functional requirements
- All project settings load on project open without network access.
- Settings reads on the hot path (e.g. layout-preferences load during window mount) must complete in a single round-trip via Tauri commands; no chained loads.
- Missing project-local files are repaired silently; missing project-public files surface as typed errors.
- `load_project_docker_images` completes without network access, without reaching a Docker daemon, and without running any executable: it reads the committed configuration and stats the paths that configuration names.
- A build is the one operation here that reaches a container runtime, and it reaches the one the author already verified rather than probing for one of its own.
