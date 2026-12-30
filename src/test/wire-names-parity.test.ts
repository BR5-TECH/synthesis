import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

/**
 * PVC-FR-ODXM: the field names of the records that name a task, on both sides.
 *
 * A record of the backend has the stored name of a field (`draftId`), and a view
 * has the name of the code (`taskId`). A frontend type that has the other one
 * reads `undefined`, and no fixture shows it. This test reads the field names
 * from the two sources. A type that moves is a failure that names it.
 */

const read = (path: string) => readFileSync(resolve(process.cwd(), path), "utf8");
const RUST = "src-tauri/src";

/** The text between the braces that open after `head`. */
function bodyOf(path: string, head: RegExp): { before: string; body: string } {
  const text = read(path);
  const found = head.exec(text);
  if (!found) throw new Error(`${path} has no ${head.source}`);
  const start = found.index + found[0].length;
  let depth = 1;
  let end = start;
  while (depth > 0) {
    if (text[end] === "{") depth += 1;
    if (text[end] === "}") depth -= 1;
    end += 1;
  }
  return { before: text.slice(0, found.index), body: text.slice(start, end - 1) };
}

const withoutComments = (text: string) => text.replace(/\/\*[\s\S]*?\*\/|\/\/[^\n]*/g, "");

/** The fields of an interface, without those of a type inside it. */
function tsFields(path: string, name: string): string[] {
  let depth = 0;
  const fields: string[] = [];
  const { body } = bodyOf(path, new RegExp(`export interface ${name}\\b[^{]*\\{`));
  for (const line of withoutComments(body).split("\n")) {
    const field = /^\s*(\w+)\??:/.exec(line);
    if (depth === 0 && field) fields.push(field[1]);
    depth += (line.match(/[{([]/g) ?? []).length - (line.match(/[})\]]/g) ?? []).length;
  }
  if (fields.length === 0) throw new Error(`${name} has no field`);
  return fields;
}

const camel = (name: string) => name.replace(/_(\w)/g, (_, letter: string) => letter.toUpperCase());

/** The names that serde writes for the fields of a struct in camelCase. */
function rustFields(path: string, name: string): string[] {
  const { before, body } = bodyOf(path, new RegExp(`pub struct ${name}\\s*\\{`));
  if (!/rename_all = "camelCase"/.test(before.slice(before.lastIndexOf("#[derive")))) {
    throw new Error(`${name} is not in camelCase`);
  }
  return [...withoutComments(body).matchAll(/((?:#\[[^\]]*\]\s*)*)(?:pub(?:\([a-z]+\))? )?(\w+):\s/g)].map(
    ([, attributes, field]) => /\brename = "(\w+)"/.exec(attributes)?.[1] ?? camel(field),
  );
}

/** The frontend type, its file, the struct, and its file. */
const TYPES: Array<[string, string, string, string]> = [
  ["GithubPollingView", "githubPolling", "GithubPollingView", "github_polling/records.rs"],
  ["GithubPendingClaim", "githubPolling", "GithubPendingClaim", "project_settings/github_polling.rs"],
  ["GithubShadowTaskRow", "githubPolling", "GithubShadowTaskRow", "github_polling/records.rs"],
  ["GithubClaimResult", "githubPolling", "GithubClaimResult", "github_polling/records.rs"],
  ["UnpublishedTask", "factory", "UnpublishedView", "factory/orchestrator/model.rs"],
  ["FeatureTasksAnswer", "factory", "FeatureTasksAnswer", "factory/orchestrator/model.rs"],
  ["FactoryItem", "factory", "FactoryItem", "factory/orchestrator/model.rs"],
  ["HldTrace", "factory", "HldTrace", "factory/hld/analysis.rs"],
  ["TaskCoverage", "factory", "TaskCoverage", "factory/coverage/model.rs"],
  ["BranchCompletedRun", "graduation", "BranchCompletedRun", "graduation/landings.rs"],
  ["CapturedGraduationInput", "graduation", "CapturedGraduationInput", "graduation/record.rs"],
  ["ProofRecord", "graduation", "ProofRecord", "graduation/record/proof.rs"],
  ["ProofStatus", "graduation", "ProofStatus", "graduation/proof/status.rs"],
  ["AgentNote", "runNotes", "AgentNote", "graduation/record/notes.rs"],
  ["FollowUp", "runNotes", "FollowUp", "graduation/record/notes.rs"],
  ["NewTaskProposal", "newTaskProposals", "NewTaskProposal", "new_task_proposals/model.rs"],
  ["TaskSequence", "newTaskProposals", "TaskSequence", "tasks/records.rs"],
  ["SupersededMarker", "newTaskProposals", "SupersededMarker", "tasks/records.rs"],
  ["TaskHistoryEntry", "tasks", "TaskHistoryEntry", "task_history.rs"],
  ["TaskMatch", "tasks", "TaskMatch", "tasks/records.rs"],
  ["TaskChangeProposal", "comments", "TaskChangeProposal", "task_proposals/record.rs"],
  ["Conflict", "conflicts", "Conflict", "synthesis_store/conflicts/ledger.rs"],
  ["ConflictVersion", "conflicts", "Version", "synthesis_store/conflicts/ledger.rs"],
  ["ConflictSuggestion", "conflicts", "Suggestion", "synthesis_store/conflicts/ledger.rs"],
  ["ConflictUnit", "conflicts", "Unit", "synthesis_store/conflicts/tree.rs"],
  ["ConflictPlanEntry", "conflicts", "PlanEntry", "synthesis_store/conflicts/desk.rs"],
  ["DriftCheck", "drift", "DriftCheck", "factory/drift/model.rs"],
  ["DriftCheckSummary", "drift", "DriftCheckSummary", "factory/drift/model.rs"],
  ["DriftDifference", "drift", "Difference", "factory/drift/model.rs"],
  ["DriftPart", "drift", "Part", "factory/drift/model.rs"],
  ["BranchWriteGuard", "mainBranchWrite", "BranchWriteGuard", "git/write_guard.rs"],
  ["DriftChangedPayload", "drift", "DriftChanged", "factory/drift/model.rs"],
  ["SynthesisSyncState", "synthesisStatus", "SyncState", "synthesis_store/status.rs"],
];

it("DRF-FR-OKNP, MBW-FR-YSMC: the error of a refused drift entry has the fields of a Factory error, the guard included", () => {
  const names = (struct: string) => [...withoutComments(bodyOf(`${RUST}/factory/error.rs`, new RegExp(`pub struct ${struct}\\s*\\{`)).body).matchAll(/pub (\w+):/g)].map(([, field]) => field);
  const backend = [...names("FactoryError"), ...names("MergeRefusal")];
  expect(tsFields("src/types/drift.ts", "DriftError").filter((field) => !backend.includes(field))).toEqual([]);
  expect(tsFields("src/types/drift.ts", "DriftOutcome")).toEqual([...withoutComments(bodyOf(`${RUST}/factory/drift/deciding.rs`, /pub struct DriftResult\s*\{/).body).matchAll(/pub (\w+):/g)].map(([, field]) => field));
});

it.each([
  ["DriftArea", "Area"],
  ["DriftKind", "Kind"],
  ["DriftGap", "Gap"],
  ["DriftLevel", "Level"],
  ["DriftEndReason", "EndReason"],
])("DRF-FR-HOOL, DRF-FR-XTBT, DRF-FR-OOVH: %s has the values that the core writes", (type, name) => {
  const values = new RegExp(`export type ${type} = ([^;]+);`).exec(read("src/types/drift.ts"))?.[1] ?? "";
  const { before, body } = bodyOf(`${RUST}/factory/drift/model.rs`, new RegExp(`pub enum ${name}\\s*\\{`));
  expect(before.slice(before.lastIndexOf("#[derive"))).toContain('rename_all = "snake_case"');
  const snake = (variant: string) => variant.replace(/(?!^)[A-Z]/g, "_$&").toLowerCase();
  expect([...values.matchAll(/"(\w+)"/g)].map(([, value]) => value)).toEqual([...withoutComments(body).matchAll(/^\s*([A-Z]\w+),/gm)].map(([, variant]) => snake(variant)));
});

describe("PVC-FR-ODXM: a record has one name for each field on both sides", () => {
  it.each(TYPES)("%s", (type, file, struct, path) => {
    const backend = rustFields(`${RUST}/${path}`, struct);
    const unknown = tsFields(`src/types/${file}.ts`, type).filter((field) => !backend.includes(field));
    expect(unknown).toEqual([]);
  });
});
