# Code scanning

**Spec code:** `CQL`

## Intent
The CodeQL analysis of the repository: a security scan of the code that ships, in each language the repository holds. The ruleset of `main` waits for its result, so its duration is part of the time that each pull request waits. The analysis thus reads the code that ships and leaves out the Rust test code, which is approximately half of the Rust code. Out of scope: the verification lanes and their gate, which `CIP-ci-pipeline.md` owns.

## Functional requirements
1. **CQL-FR-WMRD** The workflow `.github/workflows/codeql.yml`, named `CodeQL`, runs on each pull request into `main`, on each push to `main`, and one time each week. It declares no `paths` filter.
   - *Why:* The ruleset of `main` waits for a CodeQL result, so a pull request with a skipped analysis could not merge.
2. **CQL-FR-HJBU** The workflow analyzes `actions`, `javascript-typescript`, `python`, and `rust`, each in its own job with the default query suite and without a build. A failed job does not cancel the others.
3. **CQL-FR-KPVN** The Rust analysis leaves out the test code: it disables `cfg(test)`, and `.github/codeql/rust.yml` ignores the files that hold only tests or test tools. It ignores no file that the application or the server ships.
4. **CQL-FR-ZTHE** A new commit on a pull request cancels the analysis in progress for that pull request. An analysis of `main` is never canceled.
5. **CQL-FR-QXOL** The workflow grants `contents: read`. Only its analysis job also holds `security-events: write`.

## Contract surface
- **Checks** — `Analyze (actions)`, `Analyze (javascript-typescript)`, `Analyze (python)`, `Analyze (rust)`. None of them is a dependency of `CI / gate`.
- **Result category** — `/language:<language>`, one for each language.
- **Repository setting** — the CodeQL default setup is off. GitHub refuses the results of a workflow while it is on.

## Non-functional requirements
- The analysis of a language with an unusual duration is measured from the job times in GitHub Actions, never on a developer machine.
