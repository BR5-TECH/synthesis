# Test layers

**Spec code:** `TLR`
**HLD:** none

## Intent
The three layers of the project's automated tests, and the rules that decide where a test belongs and when a new one is worth its cost. Each layer proves a different thing, so a fault has one place where a test finds it, and the suite grows with the behavior of the application instead of with the number of changes. The layers also decide what a developer runs on each change and what only CI runs. Out of scope: the harness of the graduation end-to-end suite, which `GTE-graduation-end-to-end-tests.md` owns, the CI lanes, which `CIP-ci-pipeline.md` owns, and the browser verification of a UI change.

## Functional requirements
1. **TLR-FR-RKGV** The L3 modules of `src-tauri/` are `graduation::tests::e2e`, `tools::agent_exec::tests::mock_tests`, and `terminals::tmux::real_tests`. Each of them exists in the crate and holds at least one test. Every Rust test outside them is an L1 or L2 test.
2. **TLR-FR-XNOR** The default nextest profile of `src-tauri/` runs every test that is not ignored, except the tests of the L3 modules (TLR-FR-RKGV). It names each L3 module by its full path, so a module with a similar name is not excluded.
3. **TLR-FR-NJUP** The `ci` nextest profile of `src-tauri/` runs every test that is not ignored, in all three layers.
4. **TLR-FR-GDWK** A nextest setup script builds the `agentic-cli-mock` executable one time before the tests that launch it, and does not run when the run selects none of them. A test never starts a build. It fails with the build command in its message when the executable is absent.
   - *Why:* Each test is its own process, so each of these tests would start a build and wait for the same lock.
5. **TLR-FR-UHCA** The test that takes every Markdown document of the repository through the editor and back is an L3 test. It runs only when the `CI` variable is set.

## Contract surface

### The layers

| Layer | Proves | Where | Shape |
| --- | --- | --- | --- |
| **L1 unit** | One rule of pure logic: a parse, a validation, a decision | Rust `#[cfg(test)]` modules; `*.test.ts` files | No file, repository, process, mock application, or rendered component. The cases of one rule are the rows of one table |
| **L2 integration** | One command, module, or component together with its direct collaborators, and the contract between the frontend and the backend | The Rust `tests` modules of a domain; component and hook tests; the case files that the tests of both sides read | A temporary folder, a git repository, a mock application, or a mocked `invoke` is available. Checks the wiring and the error mapping |
| **L3 end-to-end** | One user journey through more than one part of the application, or through a real external process | The L3 modules (TLR-FR-RKGV) | Few tests, each one a journey |

The contract between the two sides is the shape of a payload, the name of a command, a limit, an error vocabulary, or a rule that both sides apply.

### The commands

| Command, from `src-tauri/` | Layers |
| --- | --- |
| `cargo nextest run` | L1 and L2 |
| `cargo nextest run --profile ci` | L1, L2, and L3 |
| `cargo nextest run --profile ci <L3 module>` | One L3 module |

## Non-functional requirements
- A test protects a behavior that no other test protects. If its removal lets no fault through, it is redundant, and it is not written or it is removed.
- One rule is proved at one layer: the lowest layer that can see it. A higher layer proves that the rule is connected, with one case that passes and one case that fails, and does not list the cases of the rule again.
- A new case of a rule that has a test is a new row in the table of that test, not a new test function. Each row names itself in the failure message.
- One test can verify more than one requirement. A requirement needs at least one test, not a test of its own.
- A change that replaces a behavior updates or removes the tests of the old behavior in the same change. A change that makes an existing test redundant removes that test.
- A frontend test uses fixed data for the answers of the backend. It holds no copy of a backend algorithm, and it does not verify a rule that only the backend applies.
- A rule that both sides apply has one case file, and the tests of both sides read it.
- A change to code that an L3 module drives runs that module one time before the change is complete. CI runs all three layers for each change.
- A new L3 test covers a journey that no L3 test covers. A variation of a covered journey is an L1 or L2 test of the part that varies.
