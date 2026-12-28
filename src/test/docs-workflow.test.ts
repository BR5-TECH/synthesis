/**
 * Conformance tests for the documentation lane and the publication of the site
 * (`specifications/infra/CIP-ci-pipeline.md` CIP-FR-DCSL, CIP-FR-PGWB,
 * CIP-FR-DPLY).
 */
import { describe, expect, it } from "vitest";
import { stepsOf, triggersOf, workflow, workflowsByFile } from "./ciWorkflowModel";

type Step = { run?: string; uses?: string };

const docs = workflowsByFile.get("docs.yml");
const runs = (steps: Step[]) => steps.flatMap((step) => (step.run ? [step.run] : []));

describe("CIP-FR-DCSL the documentation lane", () => {
  it("installs, checks, and builds the site in website/", () => {
    expect(workflow.jobs.docs.defaults.run["working-directory"]).toBe("website");
    expect(runs(stepsOf("docs"))).toEqual(["pnpm install --frozen-lockfile", "pnpm check", "pnpm build"]);
  });
});

describe("CIP-FR-PGWB, CIP-FR-DPLY the publication of the site", () => {
  it("runs on main alone, for the files that make the site", () => {
    const on = triggersOf(docs);
    expect(Object.keys(on).sort()).toEqual(["push", "workflow_dispatch"]);
    expect(on.push).toEqual({
      branches: ["main"],
      paths: ["website/**", "src/settingsCatalog.ts", ".github/workflows/docs.yml"],
    });
    expect(docs.jobs.build.if).toBe("github.ref == 'refs/heads/main'");
  });

  it("builds with the commands of the lane and a read-only token", () => {
    expect(docs.permissions).toEqual({ contents: "read" });
    expect(docs.jobs.build.permissions).toBeUndefined();
    expect(runs(docs.jobs.build.steps)).toEqual(runs(stepsOf("docs")));
  });

  it("deploys after the build, runs no code of the repository, and never cancels a deployment", () => {
    const { deploy } = docs.jobs;
    expect(deploy.needs).toBe("build");
    expect(deploy.permissions).toEqual({ pages: "write", "id-token": "write" });
    expect(deploy.steps.map((step: Step) => step.uses)).toEqual([expect.stringMatching(/^actions\/deploy-pages@v\d+$/)]);
    expect(docs.concurrency).toEqual({ group: "documentation", "cancel-in-progress": false });
  });
});
