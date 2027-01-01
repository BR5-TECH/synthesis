/**
 * The code scanning workflow and the configuration of its Rust scan
 * (CIP-FR-JGKF to CIP-FR-SAQR). A fault here is silent: the scan stays green
 * and reads less code.
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { parse } from "yaml";

import { ROOT, triggersOf, workflowsByFile } from "./ciWorkflowModel";

const codeql = workflowsByFile.get("codeql.yml");
const job = codeql.jobs.analyze;
const entries: { language: string; "config-file"?: string }[] = job.strategy.matrix.include;
const config = parse(readFileSync(resolve(ROOT, ".github/codeql/rust.yml"), "utf8"));

/** The inputs of the step that uses an action of `github/codeql-action`. */
function inputsOf(action: string) {
  return job.steps.find((step: { uses?: string }) =>
    step.uses?.startsWith(`github/codeql-action/${action}@`),
  ).with;
}

describe("the code scanning workflow", () => {
  it("CIP-FR-JGKF: scans each pull request, each push to main, and one time each week", () => {
    const on = triggersOf(codeql);
    expect(Object.keys(on).sort()).toEqual(["pull_request", "push", "schedule"]);
    expect(on.pull_request).toEqual({ types: ["opened", "synchronize", "reopened"] });
    expect(on.push).toEqual({ branches: ["main"] });
    expect(on.schedule).toHaveLength(1);
    // Each scan of `main` has a group of its own, so no other scan cancels it.
    expect(codeql.concurrency).toEqual({
      group:
        "codeql-${{ github.event_name == 'pull_request' && github.ref || github.run_id }}",
      "cancel-in-progress": true,
    });
  });

  it("CIP-FR-OTKR, CIP-FR-17: scans four languages and uploads each result", () => {
    expect(entries.map((entry) => entry.language)).toEqual([
      "actions",
      "javascript-typescript",
      "python",
      "rust",
    ]);
    expect(job.strategy["fail-fast"]).toBe(false);
    expect(job["timeout-minutes"]).toBeGreaterThan(0);
    expect(codeql.permissions).toEqual({ contents: "read" });
    expect(job.permissions).toEqual({ contents: "read", "security-events": "write" });
    expect(inputsOf("init")).toEqual({
      languages: "${{ matrix.language }}",
      "build-mode": "none",
      "config-file": "${{ matrix.config-file }}",
    });
    // No `upload` input: the ruleset waits for the uploaded result (CIP-FR-YCKR).
    expect(inputsOf("analyze")).toEqual({ category: "/language:${{ matrix.language }}" });
  });

  it("CIP-FR-SAQR: gives a configuration file to the Rust scan alone", () => {
    expect(entries.filter((entry) => entry["config-file"])).toEqual([
      { language: "rust", "config-file": "./.github/codeql/rust.yml" },
    ]);
  });
});

describe("the Rust scan", () => {
  it("CIP-FR-BCVL, CIP-FR-AJQC: leaves out test files and sets cfg(test) off", () => {
    expect(config["paths-ignore"]).toEqual([
      "**/tests/**",
      "**/*_tests/**",
      "**/tests.rs",
      "**/*_tests.rs",
      "**/tests_*.rs",
      "**/test_support.rs",
      "host/**",
      "tests/**",
      "tools/agentic-cli-mock/**",
    ]);
    expect(job.env).toEqual({ CODEQL_EXTRACTOR_RUST_OPTION_CARGO_CFG_OVERRIDES: "-test" });
  });

  it("CIP-FR-ATCG: leaves out internal counts only, and no security query", () => {
    expect(Object.keys(config).sort()).toEqual(["name", "paths-ignore", "query-filters"]);
    const ids: string[] = config["query-filters"].flatMap(
      (filter: { exclude: { id: string[] } }) => filter.exclude.id,
    );
    expect(ids.length).toBeGreaterThan(0);
    for (const id of ids) expect(id).toMatch(/^rust\/(diagnostics\/.+-consistency-counts|summary\/.+)$/);
  });
});
