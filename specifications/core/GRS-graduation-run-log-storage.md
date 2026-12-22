# Graduation run log storage

**Spec code:** `GRS`
**HLD:** GR-4

## Intent
The private, durable record of what the agents of a graduation run did, kept per run so that an author can read it while a phase is working and after the run has moved on. It exists because a graduation turn is minutes or hours of work inside a container nobody can see into, and the two accounts that already exist answer different questions: `AGV-agent-activity.md` holds a session-lifetime, memory-bounded stream that is evicted, forgotten, and lost on relaunch, and `GOB-graduation-observability.md` holds the run's own account of its passes without a line of what any of them did. This module holds **two append-only streams per run**: the **activity stream**, which is the safe normalized agent activity the executor reports, and the **structured stream**, which holds the graduation observability records. Each is written into the run's own directory under the application's private storage. Every record names the run, the phase, and the pass it belongs to, so a surface selects a run, a phase, and a pass without reading the text. The activity stream holds a kind and a bounded one-line summary for each record, the text of a message, and the facts of a call. It never holds task input, internal reasoning, or a raw event. The command, the output, and the patch of a call are its **detail**, which a third file holds, and which is read one call at a time. This module joins the records of a call into one row, so no surface joins them again. Persistence here is **mandatory**: a record that cannot be written stops the agent work rather than being dropped, because activity that vanishes silently is worse than a run that stops and says why. Out of scope: how the activity stream is rendered, searched, and followed on screen, which is `../ui/GLW-graduation-log-window.md`'s; the run's state machine, its queues, and its interruption record, which are `GRD-graduation.md`'s and which this module reports into rather than decides; what the structured records mean, which is `GOB-graduation-observability.md`'s; the normalization and the masking of the activity, which are `../tools/EAC-execute-agent-cli.md`'s and are done before a record reaches this module; and the application's own session diagnostic buffer, which is `LGC-logging.md`'s and is neither read nor written here.

## Contract surface

The module owns two files per run, the indexes and the persistence status those files are read through, the sinks that write them, and the Tauri command and event below.

### Storage

```text
short_data_dir()/g/<run-id>/logs/activity.jsonl     safe normalized agent activity, one JSON object per line
short_data_dir()/g/<run-id>/logs/structured.jsonl   structured observability records, one per line
short_data_dir()/g/<run-id>/logs/detail.jsonl       the detail of the calls, one JSON object per line
```

The files sit beside the run's `run.toml` in the run's own directory (per `GRD-graduation.md` GRD-FR-OSCG) and outside every checkout that run owns. Nothing here is written into a project's repository, into its `.synthesis/`, into a graduation or implementation worktree, or into Git history. All access is through `FSA-filesystem-access.md` rather than through a bare filesystem call.

### The streams

```text
GraduationLogStream = "activity" | "structured"
```

Exactly two, named on every read, every append, every change event, and every search. The log window reads the activity stream alone.

### The activity record

One JSON object per safe activity the executor reported for a graduation turn:

```
GraduationActivityRecord {
  schema_version,   // 1
  record_id,        // opaque, assigned once by the executor, unique within the run
  sequence,         // integer, assigned here, ascending within this run and stream
  at,               // RFC 3339 UTC, when the activity arrived
  run_id,
  phase_id,         // one of the four of GRS-FR-MEPZ
  pass,             // the pass number, or null for a run-level record
  origin,           // GraduationLogOrigin
  producer,         // the component that emitted it (GRS-FR-NUXT)
  channel,          // "stdout" | "stderr" | "executor"
  kind,             // one of the safe kinds of GRS-FR-WJIA
  summary,          // one line, masked, bounded by EAC-FR-32
  turn?,            // the execution that reported it
  text?,            // the text of a message, where the summary does not hold all of it
  parent_call_id?,  // the call that started the subagent the activity belongs to
  call?,            // CallFacts of ../tools/EAC-execute-agent-cli.md
  detail?           // { offset, length } in detail.jsonl, or { not_kept: true }
}
```

A field with a question mark is absent from the line where it holds nothing. The record has no payload field, no task field, and no reasoning field.

### The detail record

```
GraduationCallDetailRecord {
  record_id,        // of the activity record that points to it
  input,            // CutText or null: the command, or the arguments of the call
  output,           // CutText or null
  patch             // CallPatch or null
}

CutText   { text, cut }                       // cut: bool, true where the middle was left out
CallPatch { lines: [{ kind, old, new, text }], cut }
                    // kind: "hunk" | "context" | "add" | "del"; old and new: line number or null
```

### The structured record

```
GraduationStructuredRecord {
  schema_version,   // 1
  record_id,        // opaque, assigned once by the producer, unique within the run
  sequence,         // integer, assigned here, ascending within this run and stream
  at,               // RFC 3339 UTC
  run_id,
  phase_id,         // one of the four of GRS-FR-MEPZ
  pass,             // the pass number, or null for a run-level record
  origin,           // GraduationLogOrigin
  producer,         // the component that emitted it (GRS-FR-NUXT)
  level,            // "debug" | "info" | "warn" | "error"
  event,            // a short stable name for what happened
  fields            // a flat map of JSON values; may be empty
}
```

### The attribution

```text
GraduationLogOrigin = "agent" | "executor" | "application"

phase_id  = "queued" | "working" | "review" | "done"
```

### The attribution of every producer

`phase_id` and `pass` are settled by **what is producing the record**, and this table is the whole of that mapping. Every value of `phase_id` is one of the four progress-bar ids and no other value exists (GRS-FR-KJVN):

```text
producer                        phase_id        pass
--------------------------------------------------------------
queue_wait                      queued          null
work_turn                       working         that pass
clarification_judgement         working         that pass
review_turn                     review          that pass
commit                          done            null
semantic_merge_turn             done            null
stage_transition                the phase being left     null
```

The activity stream takes records from the producers `work_turn`, `clarification_judgement`, `review_turn`, and `semantic_merge_turn` alone, because only an agent turn reports activity. Its `origin` is `executor` for the executor's own `finished` activity and for every record whose `pass` is null (GRS-FR-NUXT), and `agent` for every other record.

### The indexes and the persistence status

Held on the run record, beside the run state, and holding no log payload:

```
GraduationStreamIndex {
  stream: GraduationLogStream,
  latest_sequence,            // 0 for a stream with no record
  record_count,
  durable_through_sequence,   // the newest sequence the file holds durably
  byte_length,                // the durable length of the file
  segments: [                 // append-only; one entry per phase and pass the
                              //   stream holds records for, in first-sequence order
    { phase_id, pass, first_sequence, last_sequence, record_count }
  ]
}

GraduationLogPersistence {
  status,            // "healthy" | "failed"
  failure,           // GraduationLogFailure; null while status is "healthy"
  pending_count,     // records accepted from a producer and not yet durable
  updated_at         // RFC 3339 UTC
}

GraduationLogIndexes {
  log_storage_version: 1,
  activity: GraduationStreamIndex,
  structured: GraduationStreamIndex,
  persistence: GraduationLogPersistence,
  last_read_failure  // GraduationLogFailure of kind "read", retained from the most recent
                     //   read that met corruption; null where no read has met any. It is
                     //   a record of a damaged file and never a persistence status
                     //   (GRS-FR-EYNU)
}

GraduationLogFailure {
  kind,              // "write" | "read": which side of the stream failed
  code,              // write:  "log_storage_unavailable" | "log_stream_create_failed"
                     //         | "log_append_failed" | "log_flush_failed"
                     //   read: "log_stream_corrupt" | "log_stream_unreadable"
  stream,            // the stream the failure is about
  message,           // one sentence naming the act that clears it
  at,                // RFC 3339 UTC
  stopped_sequence,  // read failures: the newest sequence read whole before the failure,
                     //   and 0 where none was; null for every write failure (GRS-FR-EYNU)
  byte_offset,       // read failures: where in the file decoding stopped; null otherwise
  pending_record_ids // write failures: the records still to be written, in append order;
                     //   empty for every read failure
}
```

### The read

```
read_graduation_logs(run_id, phase_id, pass, stream, cursor, limit, query, kinds) -> GraduationLogPage

GraduationLogCursor {
  run_id,
  stream,
  direction,         // "after" | "before"
  sequence
}

GraduationLogPassScope =                 // what a read's pass scope names
    { kind: "pass", pass }                 // one pass's own records
  | { kind: "run_level" }                  // the records whose pass is null
  | { kind: "phase" }                      // every record the selected phase holds

GraduationLogPageEntry {
  record,            // the persisted record, verbatim and unchanged
  presentation: {    // computed for this read alone and written to neither file
    run_level             // true exactly where record.pass is null
  }
}

GraduationLogPage {
  run_id,
  stream,
  phase_id,
  scope,             // GraduationLogPassScope: the scope the page answers for
  entries,           // [GraduationLogPageEntry], ascending by record.sequence,
                     //   whichever cursor produced them
  next_cursor,       // the cursor for the next page in the requested direction; null at the end
  older_cursor,      // the "before" cursor for the page preceding this one; null where
                     //   this page already holds the scope's oldest record (GRS-FR-OWDT)
  matched_total,     // every record the request matches, whether or not this page holds it
  oldest_reached,    // bool: this page holds the scope's oldest matching record
  latest_sequence,   // the newest sequence this run and stream holds
  status,            // GraduationLogReadStatus
  search,            // GraduationLogSearchResult
  failure            // GraduationLogFailure; present for "unavailable" and for
                     //   "persistence_failed", and absent for the other two (GRS-FR-EYNU)
}

GraduationLogReadStatus =
    "available"          // the scope holds records and they were read
  | "empty"              // the scope holds no record at all
  | "unavailable"        // the stream could not be read
  | "persistence_failed" // a write of this stream failed and the run is interrupted

GraduationLogSearchResult =
    "not_requested"      // the read carried no query
  | "matched"            // the query matched at least one record in the scope
  | "search_no_match"    // the query matched none
```

### The rows, the outline, and the detail

```
read_graduation_log_rows(run_id, phase_id, pass, cursor, limit, query, filter, protocol, parent) -> GraduationLogRowPage

GraduationLogRowFilter = "all" | "messages" | "calls" | "problems"

GraduationLogRow {
  sequence,          // of the record that began the row; its identity in the run
  updated_sequence,  // of the newest record that changed it
  at,                // of the record that began it
  type,              // "message" | "call" | "event" | "protocol"
  kind,              // the kind of the record that began it
  text,              // the text of a message; the summary of any other row
  step,              // the title of the step that owns it, or null
  parent,            // { sequence, label } of the call it belongs to, or null
  call: {            // null for a row that is no call
    tool, title, target,
    outcome,         // "running" | "ok" | "finished" | "failed" | "stopped" | "no_result"
    exit_code, added, removed,
    ended_at,        // null where the call has no end
    child_count,     // the rows of its subagent
    detail           // "kept" | "not_kept" | "none"
  }
}

GraduationLogRowPage {
  run_id, phase_id, scope,
  rows,              // ascending by sequence
  older_cursor,      // as in GraduationLogPage
  matched_total,     // rows, not records
  next_after,        // the sequence for the next "after" read
  oldest_reached, latest_sequence, status, search, failure
}

read_graduation_log_outline(run_id, phase_id, pass) -> GraduationLogOutline

GraduationLogOutline {
  run_id, phase_id, scope,
  started_at, ended_at,      // of the first and of the newest record, or null
  steps: [{
    title,                   // null for the rows from before the first step
    status,                  // "pending" | "in_progress" | "done" | "skipped" | "dropped"
    call_count,
    duration_ms,             // the time it was in progress and is no more
    active_since,            // null where it is not in progress
    first_sequence           // of its first row, or null where it holds none
  }],
  spans: [{ sequence, step, tool, title, target, outcome, exit_code, started_at, ended_at }],
  protocol_count,
  live,                      // bool: a turn of the scope goes on
  latest_sequence, status, failure
}

read_graduation_call_detail(run_id, phase_id, pass, sequence) -> GraduationCallDetail

GraduationCallDetail {
  sequence,
  state,             // "kept" | "not_kept" | "none"
  input, output,     // CutText or null
  patch              // CallPatch or null
}
```

### The sinks

Two run-scoped sinks, constructed against one run identifier and the scope its records belong to, and handed to the producer rather than the producer being told a run identifier:

- **the activity sink** — handed to `../tools/EAC-execute-agent-cli.md` as `AgentExecutionRequest.durable_output` (per EAC-FR-VSNM). It accepts one safe activity at a time and answers each with a durable acknowledgement or a typed failure. It is bound to the run, the turn's producer, and the turn's pass.
- **the structured sink** — reached by `GOB-graduation-observability.md`'s producers and by `../ai/GRL-graduation-loop.md`'s drives. It accepts one record at a time on the same terms.

### Tauri commands

- `"read graduation logs (run id, phase id, pass, stream, cursor, limit, query, kinds)"` → `read_graduation_logs(run_id, phase_id, pass, stream, cursor, limit, query, kinds)` → one `GraduationLogPage`. `pass` is the `GraduationLogPassScope` above. `kinds` is a list of activity kinds or null (GRS-FR-RNKT). Read-only, and it writes nothing to either file.

- `"read graduation log rows (run id, phase id, pass, cursor, limit, query, filter, protocol, parent)"` → `read_graduation_log_rows` → one `GraduationLogRowPage`. Read-only.
- `"read graduation log outline (run id, phase id, pass)"` → `read_graduation_log_outline` → one `GraduationLogOutline`. Read-only.
- `"read graduation call detail (run id, phase id, pass, sequence)"` → `read_graduation_call_detail` → one `GraduationCallDetail`. Read-only.

### Events (Tauri event bus)

- `"graduation log records appended"` — one or more records became durable for one run and one stream. Payload: `{ run_id, stream, latest_sequence }`. It carries no record content, so a consumer re-reads under its own cursor rather than rendering what the emitter sent.

### Internal (Rust API, not registered as Tauri commands)

- `initialize_graduation_log_storage(run_id)` — creates the run's `logs/` directory and both files, and writes the run's `GraduationLogIndexes`.
- `append_graduation_activity_record(record)` — appends one `GraduationActivityRecord` and returns when it is durable.
- `append_graduation_structured_record(record)` — appends one `GraduationStructuredRecord` and returns when it is durable.
- `recover_graduation_log_storage(run_id)` — repairs a partial tail and replays the pending set idempotently.

### Typed errors

`read_graduation_logs` returns `no_project_open`, `run_not_found`, `unknown_phase` naming the value it was given, `unknown_stream` naming the value it was given, `unknown_scope` naming a pass scope kind it does not hold, `kinds_not_for_stream` where a read of the structured stream names `kinds`, and `cursor_not_for_this_scope` where a cursor names another run or another stream. It returns no error for a scope that holds no record and none for a query that matches none: each is a status of the page.

The three reads of rows, outline, and detail return `no_project_open`, `run_not_found`, `unknown_phase`, `unknown_scope`, and `cursor_not_for_this_scope` on the same terms. `read_graduation_log_rows` returns `unknown_filter` naming the value it was given, and `read_graduation_call_detail` returns `unknown_call` where the scope holds no call at that sequence.

Both append operations return one `GraduationLogFailure`.

### Where each concern of this feature is specified

This module owns the storage, and the behaviour around it is settled across the specifications below. The map is here so that the whole of a graduation run's logging is reachable from one place rather than reassembled by a reader who has to guess which module took which part:

- **The two private streams, their files, and the run directory they sit in** — GRS-FR-MABD, GRS-FR-KDOY, GRS-FR-LXGT, GRS-FR-CGSP, and `GRD-graduation.md` GRD-FR-OSCG.
- **The activity record, its schema, and its safe-content boundary** — GRS-FR-SQGZ, GRS-FR-WJIA, GRS-FR-VZUZ, GRS-FR-RDJP; `../tools/EAC-execute-agent-cli.md` EAC-FR-DWGS, EAC-FR-IRKZ.
- **The structured record and its schema** — GRS-FR-NPIB, GRS-FR-TCKD, and `GOB-graduation-observability.md` GOB-FR-UASF.
- **Attribution: phase, pass, origin, and producer** — GRS-FR-KJVN, GRS-FR-ZQEM, GRS-FR-XUOA, GRS-FR-HBQT, GRS-FR-WNRC, GRS-FR-URSZ, GRS-FR-NUXT, GRS-FR-GBLC; `../ai/GLG-graduation-loop-logging.md` GLG-FR-FZHN, GLG-FR-FBKP.
- **Phase visibility, and the phase a transition record carries** — GRS-FR-BSJQ, GRS-FR-EPPM.
- **The run-level scope, and the records whose `pass` is null** — GRS-FR-JXRV, GRS-FR-NKZP, GRS-FR-TQAO, GRS-FR-BWQK, GRS-FR-HVUJ, GRS-FR-EMTV, and `../ui/GLW-graduation-log-window.md` GLW-FR-CQXJ, GLW-FR-DDXJ, GLW-FR-DKWB.
- **Reads, cursors, paging, statuses, and search** — GRS-FR-PQVK, GRS-FR-RZXA, GRS-FR-UEIL, GRS-FR-GSUY, GRS-FR-DYPS, GRS-FR-OWDT, GRS-FR-CTQI, GRS-FR-IQUA, GRS-FR-NSGX, GRS-FR-THZA, GRS-FR-OYIC, GRS-FR-WRAS, GRS-FR-RNKT.
- **Rows, the outline, and the detail of a call** — GRS-FR-DZFW, GRS-FR-MOSR, GRS-FR-XLMB; `../tools/EAC-execute-agent-cli.md` EAC-FR-XVPD.
- **Durability, backpressure, recovery, idempotency, and corruption** — GRS-FR-RGPN, GRS-FR-CYAP, GRS-FR-KQHY, GRS-FR-MXDJ, GRS-FR-MQEQ, GRS-FR-KYWE, GRS-FR-EYNU.
- **Mandatory persistence, the interruption it causes, and the same-pass Continue** — GRS-FR-EIXS, GRS-FR-DDSB, GRS-FR-OVCO, GRS-FR-ITWJ, and `GRD-graduation.md` GRD-FR-IKVE.
- **Retention, and the exclusion of the bounds that govern other records** — GRS-FR-JQOO, GRS-FR-FORV, GRS-FR-NFLO; `GRD-graduation.md` GRD-FR-OSCG; `AGV-agent-activity.md` AGV-FR-XLZI, AGV-FR-EFNP, AGV-FR-VZBU; `../ui/RUN-runs.md` RUN-FR-DTJO, RUN-FR-GTEU, RUN-FR-MVTX.
- **Redaction before persistence** — GRS-FR-YXVY, GRS-FR-JWBW; `../tools/EAC-execute-agent-cli.md` EAC-FR-FKCN; `../ai/GLG-graduation-loop-logging.md` GLG-FR-YGCI.
- **The two run-scoped sinks and the durable acknowledgement they answer with** — `GXD-graduation-execution.md` GXD-FR-IOZU; `../ai/GLG-graduation-loop-logging.md` GLG-FR-QKVI, GLG-FR-AVVZ, GLG-FR-XQTM, GLG-FR-UCRL; `../tools/EAC-execute-agent-cli.md` EAC-FR-VSNM, EAC-FR-CXUE, EAC-FR-DUTR, EAC-FR-RLIW.
- **Which progress-bar phase may be opened, and what opening one does** — `../ui/GRU-graduation-runs.md` GRU-FR-TQJW; `../ui/RPV-run-progress.md` RPV-FR-JSQW; `GRD-graduation.md` GRD-FR-LGDV.
- **The log window: its scoping, its row presentation, its search, its follow mode, its states, its focus, and the isolation of one run's window from another's** — `../ui/GLW-graduation-log-window.md` GLW-FR-BLWH, GLW-FR-BVYN, GLW-FR-ELJO, GLW-FR-FCVA, GLW-FR-FPUX, GLW-FR-KHGP, GLW-FR-IMKM, GLW-FR-KTWX, GLW-FR-NMOD, GLW-FR-ONEV, GLW-FR-OOYK, GLW-FR-QDWA, GLW-FR-QMRV, GLW-FR-WBTE, GLW-FR-XZQM, GLW-FR-YVKD, GLW-FR-ZPUH.
- **The separation from the application's own session diagnostics** — GRS-FR-TCKD; `LGC-logging.md` LGC-FR-SFVS, LGC-FR-TCZC; `../ui/GLW-graduation-log-window.md` GLW-FR-TIKK.

## Functional requirements

1. **GRS-FR-MABD** Every graduation run owns **two append-only JSONL streams** in its own run directory: `logs/activity.jsonl` for the safe normalized agent activity and `logs/structured.jsonl` for structured graduation observability records. One line is one JSON object, and a line is never rewritten, reordered, or removed.
2. **GRS-FR-KDOY** Both files are created when the run's private log storage is **initialized**, which happens once, in the durable write that creates the run record, so a run that has emitted nothing still has two readable streams.
3. **GRS-FR-LXGT** The files live under `FSA-filesystem-access.md::short_data_dir()` in the run's own directory and **never in the repository, in a project's `.synthesis/`, in a graduation or implementation worktree, or in Git history**, and every read and write of them goes through `FSA-filesystem-access.md` rather than through a bare filesystem call.
4. **GRS-FR-CGSP** `run.toml` keeps the run state, the **log indexes**, and the **latest persistence status**, and it holds **no log payload**: no activity summary, no structured field value, and no excerpt of either.
5. **GRS-FR-MEPZ** Every record of either stream carries `schema_version`, `record_id`, `sequence`, `at`, `run_id`, `phase_id`, `pass`, `origin`, and `producer`. `phase_id` is exactly one of the four progress-bar ids of `GOB-graduation-observability.md`: `queued`, `working`, `review`, and `done`.
6. **GRS-FR-JAPO** An **activity** record additionally carries `channel`, `kind`, and `summary`. `channel` is `stdout`, `stderr`, or `executor`. `kind` is one of the safe kinds of GRS-FR-WJIA. `summary` is one masked line. It can carry `turn`, `text`, `parent_call_id`, `call`, and `detail`, each as the executor delivered it.
7. **GRS-FR-SQGZ** An activity record holds **no other field** than the attribution of GRS-FR-MEPZ and the fields of GRS-FR-JAPO. It holds no payload, no task input, no reasoning text, no invocation text, and no raw event. A command, an output, and a patch stand in the detail file alone, beyond the one line that `call` holds.
7. **GRS-FR-XSRH** The detail of a call is appended to `logs/detail.jsonl` **before** the activity record that points to it. The file is created by its first append. It is append-only and it is retained as the two streams are (GRS-FR-FORV).
7. **GRS-FR-VSYG** A detail that cannot be written **stops nothing**. The activity record then says that its detail was not kept, a `WARN` log record names the run and the error kind, and the run goes on. The mandatory persistence of GRS-FR-EIXS covers the two streams alone.
7. **GRS-FR-TWLF** A record without the optional fields stays valid and readable. A log that holds none of them reads as events and messages, and no record of it is lost, joined, or guessed at.
8. **GRS-FR-WJIA** The activity stream accepts a record of these **safe kinds** alone: `started`, `message`, `milestone`, `tool_call`, `tool_result`, `command`, `file_change`, `retry`, `usage`, `finished`, `error`, `diagnostic`, `plan`, `steering`, `permission_request`, `permission_decision`, and `exchange`. A record of any other kind is refused before it reaches the file. A `milestone` record's summary is one milestone snapshot of at most 40960 characters (per `../tools/EAC-execute-agent-cli.md` EAC-FR-ZNBD).
9. **GRS-FR-VZUZ** The kinds `invocation`, `task`, `reasoning`, and `unrecognized` are **excluded kinds**. An excluded kind is never persisted and never rendered, because it carries task input, invocation contents, internal reasoning, or an unread raw protocol line. Excluding it leaves the live Agent Output stream of `AGV-agent-activity.md` unchanged.
10. **GRS-FR-RDJP** Only an agent turn writes an activity record. A work turn, a review turn, a clarification judgement, and a semantic merge turn produce activity, attributed by the producer table above. A queue wait, a commit, and a stage transition produce none.
9. **GRS-FR-NPIB** A **structured** record additionally carries `level`, `event`, and `fields`. `fields` is a flat map holding the structured values a surface renders, and the order of the stream is the append order of the stream.
10. **GRS-FR-TCKD** `structured.jsonl` holds the **graduation observability records of `GOB-graduation-observability.md`** and holds no record of `LGC-logging.md`'s session diagnostic buffer. The two channels stay separate: nothing this module writes reaches that buffer, and nothing that buffer holds reaches either file.
11. **GRS-FR-BSJQ** `phase_id` is persisted on **every** record and is **authoritative for phase visibility**. No reader infers a phase from the text of a record, from its position, or from the pass it belongs to.
12. **GRS-FR-EPPM** A record emitted by a **phase-transition action** uses the phase being **left** as its `phase_id`, and a record emitted after the transition uses the new current phase.
13. **GRS-FR-URSZ** `pass` is the number of the pass the record belongs to, or **null** for a run-level record.
14. **GRS-FR-NUXT** A record with `pass = null` carries an explicit `origin` and a non-empty `producer` naming its **non-agent source**, and its `origin` is `executor` or `application` rather than `agent`. `producer` is a stable identifier of the component that emitted the record rather than a sentence composed per call.
15. **GRS-FR-KJVN** **Every record carries a `phase_id`, whatever produced it**, and the attribution table of the contract surface is the authoritative mapping from producer to both. A producer the table does not name is a producer this module does not accept a record from, and no record is ever written with a `phase_id` outside the four progress-bar ids — there is no `null` phase, no `unknown` phase, and no fifth value for work that happens between phases.
16. **GRS-FR-ZQEM** A **semantic merge turn** carries `phase_id = done` and `pass = null`. It is the reconciliation turn of a stream update, work that belongs to a stream and to no run, so it stands in no pass of any run. Only a stream update produces it: no turn of a pull run is a semantic merge turn.
17. **GRS-FR-XUOA** The remaining producers are attributed as the table sets out and by no other rule: a **queue wait** carries `queued`; a **commit** carries `done` and `pass = null`, whether it is the commit step of a draft run or the apply step of a pull run (GRS-FR-WNRC); and a **stage transition** carries the phase being **left** (GRS-FR-EPPM).
18. **GRS-FR-GBLC** The application **never rewrites this attribution for display**: a record's persisted `pass`, `origin`, `producer`, and `phase_id` are what it was written with, for as long as the run record exists.
19. **GRS-FR-SXNY** `sequence` is assigned by this module, **ascends within one run and one stream**, and is never reused within it. The two streams number independently, so a cursor is meaningful only for the run and the stream it came from.
20. **GRS-FR-HZRP** `record_id` is assigned once by the producer, is unique within the run, and travels with the record through every retry, which is what makes a replay idempotent (GRS-FR-KQHY).
21. **GRS-FR-WFWD** Each stream carries a `GraduationStreamIndex` on the run record: its newest sequence, its record count, the sequence it is durable through, its durable length, and an append-only list of **segments**, one per phase and pass the stream holds records for. A read resolves its scope from the segments rather than by scanning the whole file.
22. **GRS-FR-MHJM** The index advances in the **same step** that makes the records it describes durable. While this process writes a run, this **live index** is the authority, so an index never names a record the file does not hold and a file never holds a record the index does not name.
22. **GRS-FR-FCRC** `run.toml` holds a **saved copy** of the live index. The copy is written when the run record is saved, and within a turn it can name fewer records than the files hold.
    - *Why:* a turn can run for hours, and only the loop's thread writes the run record, so the executor's output thread cannot save it.
22. **GRS-FR-IOHF** The first use of a run's index in a process **reconciles** the saved copy against the files. Where the two disagree, the files are the authority, so a later append never reuses a sequence the files already hold.
22. **GRS-FR-ZTCF** Every read that returns a run record, and every `read_graduation_logs`, answers with the **live index** where this process holds one for the run, and with the saved copy otherwise. A read never creates a live index.
23. **GRS-FR-RGPN** **Every append is durable before the producer receives success.** A producer that has been told a record was written may rely on that record surviving an immediate loss of the process.
24. **GRS-FR-CYAP** The writer uses **bounded backpressure or a durable pending-write queue**, and it **never drops, truncates, evicts, or silently acknowledges** a record. A producer that outruns the writer waits; it is never told a record was stored that was not.
25. **GRS-FR-JQOO** No size limit, memory eviction rule, rotation, or truncation applies to either stream. **Activity is complete for the lifetime of the run record**, and the bounds `AGV-agent-activity.md` AGV-FR-05 and AGV-FR-06 place on its own in-memory stream govern nothing here.
26. **GRS-FR-KQHY** Records accepted from a producer and not yet durable are the **pending set**, and each carries its `record_id`. Recovery **replays the pending set idempotently**: it reads the stream back from the sequence the index records as durable, collects the `record_id`s the file already holds, discards every pending record whose id is among them, and appends the rest in their original order.
27. **GRS-FR-MXDJ** A retry therefore **appends no record twice and loses no record whose acknowledgement was interrupted**, which is the one guarantee that makes a mandatory-persistence stop safe to retry.
28. **GRS-FR-MQEQ** A **partial final line** — the tail of a write the process did not finish — is repaired by truncating the file back to its last complete record before anything further is appended. That record was never acknowledged, so no producer believes it was stored, and the pending set is what restores it.
29. **GRS-FR-KYWE** A line **inside** the file that does not decode is **corruption rather than a partial tail**. The read that reaches it returns `unavailable` carrying the typed read failure of GRS-FR-EYNU — its `stopped_sequence`, its `byte_offset`, and the act that clears it — and this module **rewrites nothing and removes nothing**: a stream that cannot be read whole is reported as such rather than silently shortened, and the records before the damage are named by the sequence the failure carries rather than quietly returned as though they were the whole scope.
30. **GRS-FR-EIXS** **Creating or appending either required stream is mandatory.** Where a file cannot be created or appended, the backend **stops or cancels the current agent action**, persists the typed `GraduationLogFailure` in the run's interruption record, and moves the run to `interrupted` **before it performs another agent action or another state transition** (per `GRD-graduation.md` GRD-FR-IKVE).
31. **GRS-FR-DDSB** The interruption **identifies the persistence failure** — its code, its stream, and the act that clears it — and **retains the pending records for retry**, naming them by `record_id`, so nothing is lost while the run rests.
32. **GRS-FR-OVCO** **Continue retries the pending log writes first.** Where every pending write then succeeds, the run resumes the **same** pass: it opens no new pass and replays no already-persisted output. Where persistence still fails, the run stays `interrupted` and Continue stays available.
33. **GRS-FR-ITWJ** The activity sink acknowledges an activity **only after the record is durable**, and it answers a failed append with the typed `GraduationLogFailure`. The run then moves to `interrupted` through the path of GRS-FR-EIXS, with the reason `log_persistence_failed`. A persistence failure is never shown to a reader as an empty activity stream.
33. **GRS-FR-FORV** Both streams are **retained for the lifetime of the run record**. Archiving a run, discarding one, interrupting one, and continuing one each leave both files where they are and readable, and the reclamation of a run's branches and working copies reclaims neither file (per `GRD-graduation.md` GRD-FR-GMTX).
34. **GRS-FR-NFLO** The rule that a discarded run is **forgotten** by `AGV-agent-activity.md` AGV-FR-12 governs that module's own in-memory stream alone and reaches neither file here: a discarded run's logs are read exactly as a completed run's are.
35. **GRS-FR-YXVY** Activity passes the **existing credential and session-identity masking** of `../tools/EAC-execute-agent-cli.md` EAC-FR-29 **before it reaches** `activity.jsonl`. This module applies **no second masking rule of its own** and inspects, masks, and rewrites nothing.
36. **GRS-FR-JWBW** It nevertheless **never writes an unredacted credential, session identity, login directory, or model transcript**: it accepts activity from the executor's masked durable delivery path and from no other, and it reads no vendor session-state directory (per `../tools/EAC-execute-agent-cli.md` EAC-FR-31). It refuses an excluded kind (GRS-FR-VZUZ) as a second defence.
37. **GRS-FR-PQVK** The module provides **these typed operations and no other route to its files**: `read_graduation_logs`, `read_graduation_log_rows`, `read_graduation_log_outline`, `read_graduation_call_detail`, the two append operations, and the event `"graduation log records appended"`. Every read names the run, the phase, and the pass scope. A read of rows, of the outline, or of a detail answers from the activity stream alone.
38. **GRS-FR-JXRV** **A record's scope is its persisted `pass` and nothing else.** A record whose `pass` is a number belongs to that pass. A record whose `pass` is `null` belongs to the **run-level scope**. This module assigns no run-level record to a pass, reads no phase-entry interval to place one, and returns no pass a record was not written with.
39. **GRS-FR-NKZP** **A read whose scope names one pass returns that pass's own records alone** — every record whose persisted `pass` is that number. **A read whose scope is `{ kind: "run_level" }` returns the run-level records alone** — every record whose persisted `pass` is `null`. Neither scope returns a record of the other.
40. **GRS-FR-TQAO** **Authoritative phase visibility narrows every scope alike.** A record is returned only where its persisted `phase_id` equals the phase the read names (GRS-FR-BSJQ). A run-level record of another phase is absent from the run-level scope of the phase being read, and a pass that never entered that phase holds no record there.
41. **GRS-FR-BWQK** **Each scope is one ordered result set.** Its records stand in ascending `sequence` order as the stream holds them, and `limit`, `next_cursor`, `older_cursor`, `oldest_reached`, `matched_total`, and the query all read that one set. A page holds no record twice, and a search of a scope searches every record that scope returns.
42. **GRS-FR-HVUJ** **The `presentation` object is computed for one read and is written to neither file.** It states whether the record is run-level and nothing more. The persisted `pass`, `origin`, `producer`, and `phase_id` are returned verbatim in `record`, so a record read through a pass scope and through a phase scope is byte-identical in both.
43. **GRS-FR-EMTV** A read whose scope is `{ kind: "phase" }` returns **every record of the named phase**, its pass-scoped records and its run-level records alike, in one ascending sequence order, each still carrying its own `presentation`. Nothing the phase holds is unreachable through it.
44. **GRS-FR-OWDT** **Paging reaches the whole scope in both directions.** Beside `next_cursor`, every page carries an `older_cursor` naming the `before` cursor for the page preceding it and an `oldest_reached` flag, so a caller that opened on the newest page can walk backwards to the scope's first record without guessing a sequence. `older_cursor` is null exactly where `oldest_reached` is true, a `before` page is returned in ascending sequence order like every other, and the two cursors of one page never overlap: the record set of a page and of the page before it are disjoint.
45. **GRS-FR-EYNU** **A read failure is reported on the page, is typed, and is never a persistence failure.** `unavailable` carries a `GraduationLogFailure` of kind `read` — `log_stream_corrupt` where a line inside the file did not decode, `log_stream_unreadable` where the file could not be read at all — carrying the `stopped_sequence` it read whole before stopping, the `byte_offset` it stopped at, and the act that clears it. `persistence_failed` carries a failure of kind `write` instead, with its pending record ids. The other two statuses carry no failure at all. A corrupt read **records that failure in the run's `last_read_failure`** and leaves `persistence.status` alone: a damaged file is not a failed write, so it interrupts no run, cancels no agent action, and moves no run state (GRS-FR-MRKO), and it stays readable in the run record until a later read succeeds.
46. **GRS-FR-RZXA** `read_graduation_logs` names the **run, the phase, the pass scope, and the stream** on every call, and a read answers for that combination alone. A read never crosses runs and never crosses streams.
47. **GRS-FR-UEIL** A **cursor is valid only for the run and the stream it names**. A cursor from another run or another stream is refused with `cursor_not_for_this_scope` rather than being answered from the wrong record set.
48. **GRS-FR-GSUY** An **absent cursor returns the newest page**, an **`after` cursor returns the records later than it in ascending sequence order**, and a **`before` cursor returns the page preceding it, also in ascending sequence order**, so a surface pages backwards without ever rendering a stream upside down.
49. **GRS-FR-DYPS** Every page carries its `entries`, `next_cursor`, `older_cursor`, `matched_total`, `oldest_reached`, `latest_sequence`, and the stream's own `status`, and each entry carries the persisted `record` beside the `presentation` computed for that read. `limit` bounds one page; `matched_total` counts everything the request matches whether or not the page holds it.
50. **GRS-FR-CTQI** A page's `status` is **exactly one of** `available`, `empty`, `unavailable`, and `persistence_failed`.
51. **GRS-FR-IQUA** `empty` means the **selected run, phase, pass, and stream hold no record**. It is never returned for a read that failed and never for a stream that could not be accessed.
52. **GRS-FR-NSGX** A search that matches nothing carries its own `search_no_match` result beside a status the scope's own records settle, so a query with no hit is never reported as the scope being empty and never as the **other** stream holding nothing.
53. **GRS-FR-THZA** `persistence_failed` carries the **typed persistence failure and the run's interruption state**, so a surface can say that output stopped rather than that a run produced none.
54. **GRS-FR-OYIC** **An activity search of `read_graduation_logs` matches the `kind` and the `summary` of a record**. A search of rows is GRS-FR-CKGK's. **Structured search matches the `event` and every structured field of a record.** Search is **case-insensitive substring** search, this surface having no other mode defined for it, and the selected stream is part of every search request.
55. **GRS-FR-WRAS** A record is **readable as soon as its append is acknowledged**. A read made while the turn that produced the record is still running returns it, so a surface shows activity before the turn, the phase, or the run changes state.
56. **GRS-FR-UCZL** `"graduation log records appended"` is emitted **after** records become durable, carrying `{ run_id, stream, latest_sequence }` and **no record content**, so a consumer re-reads under its own cursor rather than rendering an event.
57. **GRS-FR-KCAK** The event names a **stream**: there is no form of it saying only that a run's logs changed, because a consumer told that much would have to re-read both streams to learn which grew.
58. **GRS-FR-TYQK** A read of a run this module holds no storage for answers with an `empty` page rather than an error where the run exists, and with `run_not_found` where it does not.
59. **GRS-FR-MRKO** This module **starts nothing, cancels nothing, and decides nothing about a run**. It reports a persistence failure to `GRD-graduation.md`, which is what stops the work and moves the run.
60. **GRS-FR-MBED** `log_storage_version` is `1`. A reader that meets a version it does not recognise renders no log for that run rather than guessing at the shape of the files, and that is neither a read failure nor a reason to refuse the run record.
61. **GRS-FR-JUFY** **A read rewrites nothing it returns.** Naming a record run-level (per `../ui/GLW-graduation-log-window.md` GLW-FR-CQXJ) rewrites no `pass`, `origin`, `producer`, or `phase_id` this module holds, and a re-read returns the record exactly as it was written.
62. **GRS-FR-HBQT** A turn of a **pull run** is attributed as a turn of any run, by the producer table and by no other rule. A `merge_work` turn is a `work_turn` producer: every record it produces, activity and structured alike, carries `phase_id = working` and the number of the pass it belongs to. A `merge_review` turn is a `review_turn` producer: every record it produces carries `phase_id = review` and the number of its pass. The turn kind is not a producer, no producer named for a merge exists, and a clarification judgement taken over the questions of a merge turn is a `clarification_judgement` producer on the same terms. Pass numbers of a pull run ascend across a Continue and are never reused.
63. **GRS-FR-WNRC** The apply step of a pull run is a `commit` producer. It writes one structured record with the event `merge_applied` when the result of the pull reaches the local branch, and that record carries `phase_id = done` and `pass = null`, with `origin = application`. A refused or failed apply writes no `merge_applied` record, and the record holds the paths it names as project-relative paths and no file content.
63. **GRS-FR-RNKT** `read_graduation_logs` takes `kinds`, a list of activity kinds or null. A read of the activity stream that names kinds returns only the records of those kinds. The kinds narrow the scope as the phase does (GRS-FR-TQAO): the status, `matched_total`, the cursors, and the paging read the narrowed set.
   - *Why:* A search matches summary text, so a search for `milestone` also finds a message that says the word.
63. **GRS-FR-XWHD** A null or empty `kinds` narrows nothing. A read of the structured stream that names `kinds` is refused with `kinds_not_for_stream`.
63. **GRS-FR-DZFW** `read_graduation_log_rows` answers with **one row for each call**, and one for each other activity record of the scope that is no `milestone` record. The start, the end, and each later change of a call are one row at the sequence of its start.
63. **GRS-FR-QUOL** Records join by `call.id` inside one `turn`, and by nothing else. No pair is made from the order of the records. An end whose start is not in the scope is a row of its own.
    - *Why:* Parallel calls end in any order, and a vendor can use an ID again in its next turn.
63. **GRS-FR-EUHL** A call that went to the background ends with its `settled` record, which gives the outcome and the end. Its first answer ends nothing. For every other call, a `settled` record changes nothing.
63. **GRS-FR-CVXF** A call with no end is `no_result` where its turn has ended: the executor recorded the end of the turn, a later record of the scope names another `turn`, or no turn of the scope runs. A proof turn is a turn of the working phase. Otherwise it is `running`. A call that ended with no error is `finished` where it is marked `shell`, and `ok` otherwise.
63. **GRS-FR-VIUD** A row is of the type `protocol` where its kind is `diagnostic`, `usage`, or `started`, or where its call is marked `protocol`. It is returned where the request sets `protocol` and the filter is `all`. A search also returns a `stderr` line that matches.
63. **GRS-FR-BZBG** A row whose record names a `parent_call_id` in the scope belongs to that call. A read without a query and with the filter `all` leaves such rows out, unless `parent` names their call. A read with `parent` returns the rows of that call alone. The call counts them in `child_count`.
63. **GRS-FR-UAXV** The **step** of a row is the milestone that was in progress when the row began, by the newest `milestone` record before it. Where several were, it is the one that started last. Where none was, it is the last one that was in progress. A row of a subagent has the step of its call.
63. **GRS-FR-YFXO** The filter `messages` keeps messages, and `calls` keeps calls and the events of the kinds `tool_call`, `tool_result`, `command`, and `file_change`. `problems` keeps the calls that are `failed`, `stopped`, or `no_result`, and the events `error` and `retry`. Each reads the whole scope, subagents included.
63. **GRS-FR-CKGK** A search of rows is case-insensitive substring search over the texts a row shows: the text of a message; the tool, the title, and the target of a call; the kind and the text of an event. It matches no detail. `matched_total` counts rows.
63. **GRS-FR-ENAT** An `after` cursor returns each row whose `updated_sequence` is later than it, also a row that began before it. The earliest changes come first where the limit cuts them. `next_after` is the sequence that the next such read names. A `before` cursor and an absent cursor read the rows by `sequence`.
63. **GRS-FR-MOSR** `read_graduation_log_outline` answers for the **whole scope**: the steps with their calls and their time, one span for each call that belongs to no subagent and is not `protocol`, and the count of the protocol rows. It carries no message, no output, and no patch.
63. **GRS-FR-NBJD** The steps stand in the order of the newest `milestone` record. A step that an earlier one named, that owns a row, and that the newest does not hold has the status `dropped`, and stands before the first step whose rows began after its own, or after the last one whose rows began before. The time of a step is its time in progress while a turn ran.
63. **GRS-FR-XLMB** `read_graduation_call_detail` answers for one call: the input that its start kept, and the output and the patch that its end kept. A detail that the file no longer gives reads as `not_kept`.

## Non-functional requirements
- The detail file is bounded for each call and not for the run. No read of a page or of an outline opens it.
- A read resolves its scope through the index segments, so opening a phase and a pass of a run that has written a million lines costs the page rather than the file.
- Appending never blocks the container's pipe from being drained beyond the bound backpressure sets: the writer's queue is what absorbs a burst, and a producer that must wait waits on the queue rather than on the disk for each line.
- Nothing here is a diagnostic channel and nothing here is a memory cache. `LGC-logging.md` holds the application's session diagnostics and `AGV-agent-activity.md` holds a run's in-memory stream; both are bounded and discarded, and this module is neither.
- The files are plain JSONL, so a run's whole output is readable with ordinary tools when the application is not running.
- Every behaviour here is exercisable with no container runtime, no agentic CLI, and no provider credential, the sinks being fed by whatever the caller hands them.
