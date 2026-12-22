/**
 * Conformance tests for the CodeQL workflow
 * (`specifications/infra/CQL-code-scanning.md`). A lost trigger, language, or
 * test exclusion fails no check: it blocks each merge, hides alerts, or makes
 * each analysis slower.
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { parse } from "yaml";

import { ROOT, triggersOf, workflowsByFile } from "./ciWorkflowModel";

const workflow = workflowsByFile.get("codeql.yml");
const job = workflow.jobs.analyze;

const stepOf = (action: string) =>
  job.steps.find((step: { uses?: string }) => step.uses?.includes(`/${action}@`));

describe("the CodeQL workflow", () => {
  it("CQL-FR-WMRD: runs on pull requests into main, on main, and each week, without a path filter", () => {
    expect(workflow.name).toBe("CodeQL");
    const on = triggersOf(workflow);
    expect(on).toEqual({
      pull_request: { branches: ["main"] },
      push: { branches: ["main"] },
      schedule: [{ cron: expect.stringMatching(/^\d+ \d+ \* \* \d$/) }],
    });
  });

  it("CQL-FR-HJBU, CQL-FR-QXOL: analyzes each language in a job with the least permissions", () => {
    const languages = job.strategy.matrix.include.map((row: { language: string }) => row.language);
    expect(languages).toEqual(["actions", "javascript-typescript", "python", "rust"]);
    expect(job.strategy["fail-fast"]).toBe(false);
    // No `queries` input: the default suite.
    expect(stepOf("init").with).toEqual({
      languages: "${{ matrix.language }}",
      "build-mode": "none",
      "config-file": "${{ matrix.config-file }}",
      "dependency-caching": true,
    });
    expect(Object.keys(workflow.jobs)).toEqual(["analyze"]);
    expect(workflow.permissions).toEqual({ contents: "read" });
    expect(job.permissions).toEqual({ contents: "read", "security-events": "write" });
  });

  it("CQL-FR-KPVN: leaves out Rust test code and no other code", () => {
    const rust = job.strategy.matrix.include.at(-1);
    const config = parse(readFileSync(resolve(ROOT, rust["config-file"]), "utf8"));
    // The exact list: a wider pattern hides shipped code, such as
    // `server/src/testing.rs`, and no check fails.
    expect(config["paths-ignore"]).toEqual([
      "**/tests/**",
      "**/*_tests/**",
      "**/tests.rs",
      "**/*_tests.rs",
      "**/tests_*.rs",
      "**/test_support.rs",
      "src-tauri/src/terminals/tmux/fake.rs",
      "src-tauri/src/tools/agent_exec/sandbox/fake_stdio.rs",
      "tools/agentic-cli-mock/**",
    ]);
    expect(stepOf("analyze").env.CODEQL_EXTRACTOR_RUST_OPTION_CARGO_CFG_OVERRIDES).toBe("-test");
  });

  it("CQL-FR-ZTHE: cancels an outdated analysis of a pull request only", () => {
    expect(workflow.concurrency).toEqual({
      group:
        "${{ github.workflow }}-${{ github.event_name == 'pull_request' && github.ref || github.run_id }}",
      "cancel-in-progress": true,
    });
  });
});
