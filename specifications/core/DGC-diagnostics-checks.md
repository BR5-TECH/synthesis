# Diagnostics checks

**Spec code:** `DGC`

## Intent
The backend module that runs the read-only checks of the Diagnostics panel (`../ui/DGN-diagnostics.md`). Each check is a provider that gives one section of rows. A feature that needs a check of its own adds a provider to one fixed list, so the panel grows with the application. Every value passes one privacy step, because the user copies the report into bug reports as it is. Out of scope: a check that changes state, starts a service, or registers anything; and any upload of the report.

## Functional requirements
1. **DGC-FR-VDFD** `run_diagnostics()` takes no argument. It runs every provider of one fixed list and returns one section for each provider, in the order of the list. No provider reads a project, so the command gives the same sections in the Project picker and in a project window.
2. **DGC-FR-FMJG** Each provider runs on a blocking thread of its own, and all providers run at the same time. A provider that fails, or that runs longer than 5 seconds, gives a section with one row `check` whose value is `provider_failed` or `provider_timeout` and whose status is `fail`. The other sections still return.
3. **DGC-FR-PJXV** A value is a status word, a cause code, a number, a version, a process id, `yes` or `no`, an operating system or architecture name, a time, or the path of a tool. It is never a credential, an environment value, a project or file path or name, a terminal label, input or output, a URL, or error text.
4. **DGC-FR-TFLX** Every value passes one redaction step before the module returns it. A path under the home folder starts with `~` in place of the home folder. Any other value that holds a character outside letters, digits, space, and `._:/~+-_`, or that is longer than 120 characters, becomes `redacted`.
5. **DGC-FR-LQZB** Each row has a status: `ok`, `warn`, `fail`, or `info`. The label of a row is a constant of its provider.
6. **DGC-FR-ZBHK** The **Application** section shows the application version, the operating system and its version, the architecture, and whether the application runs from a bundle.
7. **DGC-FR-ZCND** The **Terminals** section shows the tmux that the module finds (per `TRS-terminal-sessions.md` TRS-FR-OMYR) with its path and version, or `not_found`; whether that tmux is usable; whether the server on the application socket answers; the server's process id, its parent process id, and its number of tmux sessions; and the persistence status (per `TRS-terminal-sessions.md` TRS-FR-YRLA).
8. **DGC-FR-MFET** On macOS, the Terminals section also shows: whether the bundle holds the plist of the launch agent; whether `SMAppService` is available; the agent's status (`enabled`, `not_registered`, `requires_approval`, or `not_found`); the state of its launchd job (`running`, `not running`, `not_loaded`, or `unknown`) and its process id; and **Server from launch agent**, `yes` where the server's process id is the job's.
9. **DGC-FR-FYSY** A row of the Terminals section is `warn` where the agent's status is `requires_approval`, where the server answers and is not from the launch agent while the agent is enabled, and where tmux is not usable. A row is `fail` where the bundle holds no plist.
10. **DGC-FR-DWQM** The Terminals section ends with one row for each of the last 10 log records whose message starts with `terminal tmux` or is `terminal not persistent`. A row has the label `Log` and the value of the record's time (HH:MM:SS, UTC), message, and `cause` field. A cause other than a code of lowercase letters, digits, `_`, and `:` is `redacted`.
11. **DGC-FR-WQPB** The **Logs** section shows the capacity of the log buffer, the number of records that it holds, and the number of records of each level.
12. **DGC-FR-EUTQ** A check writes nothing, registers nothing, and starts no service. The only processes it starts are the login shell lookup of tmux, `tmux -V`, tmux calls that start no server, and `launchctl print`.
13. **DGC-FR-HBBI** The module emits one `INFO` record under the `backend` domain for each run, with the number of sections and the time the run took, and a `WARN` record for each provider that fails or runs past its limit, with its section id. No record holds a value.

## Contract surface

### Tauri commands
- `"run diagnostics"` → `run_diagnostics()` → `[DiagnosticSection]`. No side effect.

### Payload shapes
```
DiagnosticSection {
  id,          // "application" | "terminals" | "logs"
  title,
  items: [DiagnosticItem]
}

DiagnosticItem {
  label,
  value,       // after the redaction of DGC-FR-TFLX
  status       // "ok" | "warn" | "fail" | "info"
}
```

### Internal (Rust API)
- The provider list: one function for each section, in the order of the sections.
- `redact(value)` — the step of DGC-FR-TFLX.

## Non-functional requirements
- A run takes at most 6 seconds.
- A run makes no network call.
