# Spend and limits

**Spec code:** `SPL`
**HLD:** FA-10, FA-22

## Intent
The backend that records what the Factory spends and stops new work at the limit that the author set. It records the tokens of each agent turn always, and money only where the vendor reports it. It never estimates and never forecasts. It adds the spend up by plan item, milestone, release, and project, and it compares the spend of each milestone and release with its limit after each turn. At the first limit that is reached, it pauses new runs and asks the author; runs in flight continue. Out of scope: the task statistics of `DSS-task-statistics-storage.md`, which keep counting as they do, and any cost forecast.

## Functional requirements
1. **SPL-FR-VTQE** A **spend record** is written for each agent turn of a run of an item of `FOR-factory-orchestrator.md`: each work, review, proof, and merge turn. It holds the instant, the run id, the item id, the turn kind, the input and output tokens that the backend reported, and the money that the vendor reported, or none.
2. **SPL-FR-QAOP** A spend record is also written for each turn of a Factory discussion of `FDS-factory-discussions.md`, for each dream of the agent (per `DRM-dreaming.md` DRM-FR-AMOT), and for each triage of an event (per `MNT-maintainer.md` MNT-FR-YOAL). It holds the instant, the conversation id, and the tokens, and names no item. It counts in the project scope alone.
2. **SPL-FR-CGTX** A spend record is also written for each turn of a drift run (per `DRF-drift-checks.md`). It holds the instant, the run id, the turn kind `drift_check`, the tokens, and the money, and names no item, so its scope is the project.
3. **SPL-FR-MKSC** Money is recorded only where the backend reports it in its normalized result (per `GXD-graduation-execution.md`), or the AI API provider reports it for a discussion turn. Money is in US dollars. A turn with no reported money, or money in another currency, records none. No value is estimated.
4. **SPL-FR-NCAH** The spend records of a project are one append-only file in the folder of the project in `~/.synthesis`, beside the Factory state, written through `FSA-filesystem-access.md`. An append never blocks the run that caused it.
5. **SPL-FR-KZPE** The **scope** of a record is its item, the nearest milestone ancestor of the item, the release of that milestone, and the project. A defect that belongs to a release directly has that release and no milestone (per `FGV-flow-graph-validation.md` FGV-FR-ZUMC).
6. **SPL-FR-TNGS** `load_factory_spend(scope)` returns the tokens, the money, the count of runs, and the count of runs with at least one record with no money, for the records of the scope. The scope is the project, one milestone, or one release.
7. **SPL-FR-HYLY** The answer also holds the limit of the scope, or none, and `reached`: true where the tokens or the money of the scope are at or above a limit of that scope.
8. **SPL-FR-ZZMH** A **limit** belongs to one milestone or one release. It holds money, tokens, or both, and the Factory settings store it (per `PSS-project-settings-storage.md` PSS-FR-MOQI). The project scope has no limit.
9. **SPL-FR-OPOU** `set_factory_limit(scope, limit)` stores the limit of the scope, and a `null` limit removes it. It refuses a project scope with `limit_scope_unsupported`, a value that is not positive with `limit_invalid`, and a limit with neither money nor tokens with `limit_invalid`. Only the author's surface calls it: no agent tool reaches it.
10. **SPL-FR-VSIM** The **cost gate** is checked after each spend record is written. Where a scope of the record is `reached`, and the Factory is not paused, the module calls `pause_factory("cost_gate")` of `FOR-factory-orchestrator.md` FOR-FR-QJMR. The runs in flight continue.
11. **SPL-FR-NYMY** A `set_factory_limit` after which no scope with a limit is `reached` clears a pause whose reason is `cost_gate`. A pause with another reason stays.
    - *Why:* raising the limit is the author's own decision to go on, so a second click to resume adds a gate that decides nothing.
12. **SPL-FR-FAEL** `"factory spend changed"` is emitted after each spend record and each stored limit, with the scopes that changed.
13. **SPL-FR-ILGH** Each operation logs its outcome and every error, handled ones included, through `LGC-logging.md`. No record carries an item name, a prompt, or an agent message.
14. **SPL-FR-HLVV** Each operation refuses with `no_project_open` when no project is open, and logs the refusal.

## Contract surface
### Tauri commands
- `"load factory spend (scope)"` → `load_factory_spend(scope)` → `Spend`. Invoked by `../ui/PRL-project-line.md`, `../ui/BTD-batch-decision.md`, and `../ui/FRT-factory-run-tab.md`, and in-process by `../tools/FTL-factory-tools.md`.
- `"set factory limit (scope, limit)"` → `set_factory_limit(scope, limit)` → `Spend`. Invoked by `../ui/FRT-factory-run-tab.md` and `../ui/PRL-project-line.md`.

### In-process
- `record_spend(record)`: SPL-FR-VTQE, SPL-FR-CGTX, and SPL-FR-QAOP. Called by `GRD-graduation.md` after each turn of a Factory run and of a drift run, and by `FDS-factory-discussions.md` after each discussion turn.

### Events
- `"factory spend changed"` — payload `{ scopes: Scope[] }` (SPL-FR-FAEL).

```
Scope =
  | { kind: "project" }
  | { kind: "milestone", item_id }
  | { kind: "release", name }

Spend {
  scope,
  tokens: { input, output },
  money,                // amount in USD, or null where no record of the scope has money
  currency,             // "USD", or null
  runs,
  runs_without_money,
  limit,                // { money: number | null, tokens: integer | null } | null
  reached
}
```

Errors are typed: `no_project_open`, `limit_scope_unsupported`, `limit_invalid`, and `unknown_item`.

This module reads the plan through `DSR-delivery-source.md`, writes the pause through `FOR-factory-orchestrator.md`, and stores the limits through `PSS-project-settings-storage.md`.

## Non-functional requirements
- A total is the sum of the records on disk, so it never shows spend that a vendor did not report.
- Reading the spend of a scope needs no network request.
