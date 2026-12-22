# Synthesis conventions (load-bearing)

These are the project-specific rules that are easy to miss and expensive to get wrong. Honor them while implementing, and hand this file to the review sub-agents so they check against it. The authoritative source is the repo's `CLAUDE.md`; this is the short list that bites in practice.

## Cross-process contract (Tauri)

- The frontend talks to the backend **only** via `invoke("op_name", { args })` from `@tauri-apps/api/core`. Each call maps to a Rust `#[tauri::command]` of the same name. Tauri auto-converts `camelCase` (JS) ↔ `snake_case` (Rust) for parameter and command names — treat that as matching, not a mismatch.
- **Operation names are a spec contract.** The names in a UI spec's "Delegated to backend (abstract)" section must match, byte-for-byte, the operation in the paired core spec's "Contract surface" (modulo the snake/camel auto-conversion). Derive names from the spec, not from intuition.
- **Every `#[tauri::command]` must be registered** in `tauri::Builder::invoke_handler(tauri::generate_handler![ ... ])` in `src-tauri/src/lib.rs`. A command that isn't registered does not exist for the frontend — it fails at runtime, not compile time.

## Capabilities / ACL

- New Tauri plugins or APIs (`opener`, `fs`, `dialog`, …) require a permission identifier in `src-tauri/capabilities/default.json`. A missing permission surfaces at runtime as a "not allowed by ACL" error — not a compile error, so it's easy to ship broken. Add only the permission you need; an over-broad permission is a security smell worth flagging.

## Don't break these

- **Crate name `synthesis_lib`.** The library crate's `_lib` suffix avoids a Windows binary-name clash. Renaming it is a regression.
- **Port 1420 coupling.** `vite.config.ts` (`strictPort: true`) and `src-tauri/tauri.conf.json` (`devUrl`) must agree on port 1420. Don't change one without the other; if a spec demands a port change, surface it to the user rather than silently editing both.
- **Vite watcher ignores `src-tauri/**`.** Keep that ignore — removing it causes HMR loops on Rust build artifacts.
- **Rust toolchain is pinned** via `src-tauri/rust-toolchain.toml` (edition 2024 / rustc ≥ 1.95). The dep tree requires it; use the pinned toolchain.
- **Outcomes go to toasts.** Report the result of an author's action with `showToast` from `src/state/toasts.ts` (`NTF-notifications.md` NTF-FR-TSRL): an Info toast for a success, an Error toast for a failure, and a toast link (NTF-FR-XNCG) for a route. Do not add a notice, banner, or note of a surface's own that floats or waits for a manual dismissal. A failure line inside the dialog the action was made in, a row's refusal, and a panel's output log stay where they are.

## Logging

The application has exactly one diagnostic channel: the session logging facility
(`specifications/core/LGC-logging.md`, surfaced by `specifications/ui/LOG-logs.md`). It is what the
Logs panel reads. A `println!`, an `eprintln!`, or a `console.log` reaches nobody once the app is
packaged, so a module that reports itself that way is silent in the only place anyone will look.

- **Backend** (`src-tauri/**`): `crate::logging::log_info(sink, &crate::logging::BUFFER, &[Domain::Backend], "message", fields)`
  — and the `log_debug` / `log_warn` / `log_error` siblings. `sink` is the `AppHandle` the command
  already holds. Emitting never blocks the caller, so it is safe inside a tight loop.
- **Frontend** (`src/**`): `logInfo(["frontend"], "message", { … })` and its siblings from
  `src/logging.ts`. Emission is batched and never awaited, so it is safe on a render path.

**Emit where a reader would want an explanation**, not at every function boundary: an operation
starting and finishing, a decision that changed what the user sees, an external call and its
outcome, and every error path — especially the handled ones, which are otherwise invisible precisely
because they were handled. The buffer is a bounded ring, so noise costs real evidence: every
uninteresting record pushes an interesting one out.

**Pick the level by what a reader should do about the record.** `ERROR` — something failed and the
user is affected. `WARN` — the application recovered, but the cause is worth knowing. `INFO` — a
milestone of normal operation. `DEBUG` — detail that only matters once you are already investigating.

**Domains describe what a record is _about_, not which process emitted it.** A model call the backend
makes on the user's behalf is `ai` and `remote` together. Every record carries at least one (a record
with none is rejected), and the panel's filters are built on them.

**Put variable data in `fields`, not in the message.** The message is what a reader scans down a
column, so keep it short and roughly constant; the path, the count, the id, the duration belong in
the structured map beside it. That is also what makes a record searchable on terms the emit site
never anticipated — the panel matches against field keys and values as well as the message. Build the
map with `log_fields! { "key" => value, … }` on the Rust side, and an object literal on the frontend.

### Never put sensitive data in a log

The facility stores exactly what it is handed: it inspects nothing, redacts nothing, and masks
nothing (`LGC-FR-16`). There is no scrubber downstream to catch a mistake, and a record travels
further than it looks — into the Logs panel, onto the clipboard, and into any file the user exports
and attaches to a bug report. **The emit site is the only place this can be enforced, which makes it
your responsibility on every call.**

- Never log a token, API key, password, secret, `Authorization` header value, cookie, or session id
  — not in the message, not in a field, not embedded in a URL, and not inside an error value you are
  passing through.
- Log the *reference* instead of the credential: a token's id or its stored description, a provider's
  name, the masked hint a record already exposes elsewhere. `GTS-FR-01`, `AAP-FR-07`, `AIC-FR-20`,
  and `AGC-FR-26` state this for the modules that hold credential material today; the same rule binds
  every new emit site.
- Watch the values that *carry* a secret without being one: a remote URL with credentials in it, a
  request body, a serialized settings record, an exception from an HTTP client that echoes the
  request it made. Log a field you chose over a blob you did not read.
- User content deserves the same judgement as credentials: an artifact's path is fine to log, its
  contents are not.

The two rules meet at almost every interesting emit site — a failed authenticated request:

```rust
// Leaks the credential through the URL, and buries what you would filter on in prose.
log_error(&app, &BUFFER, &[Domain::Remote],
          &format!("push to {remote_url_with_token} failed: {err}"), Fields::new());

// Says what happened, keeps the searchable parts structured, and names the
// token without revealing it.
log_error(&app, &BUFFER, &[Domain::Remote, Domain::Backend], "push rejected",
          log_fields! { "remote" => "origin", "status" => 403, "token_id" => token.id });
```

When you are unsure whether a value is sensitive, log its **shape** rather than its value — a length,
a boolean, a kind, a count. That is usually what helps debugging anyway, and it cannot leak.

## Test layers and redundant tests

`specifications/infra/TLR-test-layers.md` defines the layers and the rules. In practice:

- **Rust, one rule with many cases (L1).** Use one test with a table, and put the name of the row in the message:

  ```rust
  for (name, input, expected) in [
      ("empty", "", Err(Refusal::Empty)),
      ("trailing slash", "a/", Ok("a")),
  ] {
      assert_eq!(parse(input), expected, "{name}");
  }
  ```

- **TypeScript, one rule with many cases (L1).** Use `it.each` with a named row. A test of pure logic renders no component.
- **A refusal that several commands share.** Test the shared validator at L1 one time. Each command has one L2 test that shows it calls the validator and maps the error.
- **A rule on both sides.** Keep the cases in one JSON file that both tests read, as `src/text/spokenPart.cases.json` does.
- **L3 modules.** The default nextest profile leaves them out, also when a filter names them. Use `--profile ci`.

## Tests that pass on a slow runner

CI is always slower than the machine where you write the test. The `ui-tests` lane runs each Vitest area (`src/test/testAreas.ts`) as its own job, with 1 worker on a 2-vCPU runner. A test there can take 5 times longer than locally. So a green local run does not prove that a test is correct when its result depends on time.

**The example.** A token-change handler called `logDebug`. The log module (`src/logging.ts`) flushes its buffer on a real 200 ms timer. Locally, the rest of the test file finished in less than 200 ms, the worker closed, and the timer never fired. In CI the timer fired during a later test. The flush called `invoke("append_log_records")`, the test's `invoke` mock threw synchronously for an unknown command, and the throw in the timer callback was an uncaught exception. All 1814 tests passed, but the lane failed on "1 error".

Rules:

- **No real time in a result.** Do not use fixed sleeps, real-time limits, or the order of two independent async events. Wait for a state with `findBy*` / `waitFor`, or use `vi.useFakeTimers()` and advance the timers. A test that is correct only when the code is fast is a defect.
- **Know the background timers.** Production code can start a timer that the test does not see: the log flush in `src/logging.ts` (`FLUSH_DELAY_MS`), debounces, and scheduled writes (`src/state/writeSchedule`). Every `logDebug` / `logInfo` / `logWarn` / `logError` starts the log flush timer, or adds its record to the batch of a timer that is already pending.
- **Nothing goes to the next test.** A timer, an unresolved promise, or a module-level value from one test must not reach the next one. In `beforeEach`, reset each module store that the code under test touches, for example `resetLogBufferForTest()`, `resetProjectIdentity()`, `resetSharedCommentIdentity()`, `resetAgentRegistry()`.
- **`invoke` mocks answer background commands and reject the others.** A strict mock that routes by command name must answer `append_log_records` (`Promise.resolve()`). For a command it does not expect, it returns `Promise.reject(new Error(...))`. A synchronous `throw` escapes any `.catch` that the caller attaches, and from a timer callback it is an uncaught exception that no test owns. A mock that answers every command with one shared promise (for example `() => new Promise((res) => (release = res))`) depends on the order of the calls. Route it by command name.
- **An unhandled error fails the lane.** Vitest exits 1 on an unhandled error or rejection, also when every test passes. It names "the latest test", which is often not the test that caused the error.
- **Run the area as CI does.** When a change adds a timer, a debounce, a background call, or a log emit on an async path, run the tests of the changed files with one worker, once, after the full run: `pnpm exec vitest related <changed source files> --project "<area>" --maxWorkers=1 --run`, with the **one** area that holds that code. `related` selects the test files that import the changed files, so a timer of the change that outlives its test runs beside the next test of the same worker. Do not run a whole area or loop over every area: a one-worker area takes ten minutes or more, and a test the change does not reach shows nothing new. To find a timing defect, make each test slower in a temporary copy (for example an `afterEach` that waits 40 ms). Do not commit that change.
- **Rust has the same problem.** A test result must not depend on the speed of the machine or on the length of a temporary path. Run `TMPDIR=/tmp cargo nextest run` when a result can depend on where text falls against a length limit.
- **Every test has a time limit.** Vitest stops a test after 5 s and a hook after 10 s (`vitest.config.ts`, CIP-FR-EEVU). nextest stops a Rust test after 60 s (`.config/nextest.toml`, CIP-FR-VITB). Run Rust tests with `cargo nextest run`, never with `cargo test`, which waits for ever on a test that does not end. A test that needs more time names a longer limit of its own, and never removes the limit.

## Build / test — definition of done

Run the checks that match what you touched, and get them green before declaring done. Never declare done on red, and never retry silently past a real failure — surface it.

While you work, run narrow checks (one test file, one `cargo nextest run <filter>`, `cargo check`). Run the full list below **once** at the end, and once more after the review fixes, and record the results in a file the review agents read. **A review agent runs none of these commands**: it reads the results file and the code.

**Frontend changes** (anything under `src/**`, `index.html`, Vite/TS config):
1. `pnpm test` — Vitest (jsdom). UI tests mock `invoke`; they must not need the Tauri runtime.
2. `pnpm build` — typechecks **production** sources via `tsc` and builds.
3. `pnpm exec tsc -p tsconfig.test.json --noEmit` — typechecks **test files** (`src/**/*.test.ts(x)`, `src/test/**`).

Step 3 is not optional: `pnpm build` excludes test files from typechecking, so type errors in tests (missing jest-dom matchers, wrong mock signatures, undeclared globals) slip past steps 1–2. This third check is the only thing that catches them, and the repo's definition-of-done lists all three.

**Backend changes** (anything under `src-tauri/**`), from `src-tauri/`:
1. `cargo nextest run` — the L1 and L2 tests, in colocated `#[cfg(test)] mod tests`. When the change touches code that an L3 module drives, also `cargo nextest run --profile ci <L3 module>`. For `#[tauri::command]` fns that need the runtime, factor logic into a pure helper and test that.
2. `cargo check` — clean.
3. `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` — both clean, as CI runs them (`task lint` checks all three Rust crates). A Clippy finding that the code cannot avoid gets `#[allow(clippy::<lint>)]` on the smallest item, with a comment that gives the reason.
