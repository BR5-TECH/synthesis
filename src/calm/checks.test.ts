/**
 * The checks of a CALM read that the backend runs too (`CLM-calm-model.md`
 * CLM-FR-IOJT). `src-tauri/src/diagram_source/calm.rs` runs the same cases.
 */
import { readFileSync, readdirSync } from "node:fs";

import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../logging", () => ({
  logDebug: vi.fn(),
  logInfo: vi.fn(),
  logWarn: vi.fn(),
  logError: vi.fn(),
}));

import cases from "./checks.cases.json";
import { readCalm, resetCalmForTest } from "./read";

interface Case {
  name: string;
  document: unknown;
  step: string | null;
  statement?: string;
  reason?: string[];
}

beforeEach(() => resetCalmForTest());

describe("the checks that both sides run", () => {
  it.each((cases as Case[]).map((c) => [c.name, c] as const))(
    "CLM-FR-IOJT, CLM-FR-BWGJ, CLM-FR-ODQZ, CLM-FR-DFFG, CLM-FR-DHXO, CLM-FR-EKSX: %s",
    async (_name, { document, step, statement, reason }) => {
      const result = await readCalm(JSON.stringify(document));
      expect(result.state === "error" ? result.step : null).toBe(step);
      if (statement) expect(result).toMatchObject({ summary: statement });
      for (const part of reason ?? []) {
        expect(result.state === "error" && result.detail).toContain(part);
      }
    },
    15_000,
  );

  it("CLM-FR-KDTA, CLM-FR-IOJT: the backend has the schema files of the package, unchanged", () => {
    const own = `${process.cwd()}/resources/calm`;
    const published = `${process.cwd()}/node_modules/@finos/calm-schema/schema`;
    const files = (folder: string) => readdirSync(folder).filter((f) => f.endsWith(".json")).sort();
    expect(files(own)).toEqual(files(published));
    for (const file of files(own)) {
      expect(readFileSync(`${own}/${file}`, "utf8"), file).toBe(readFileSync(`${published}/${file}`, "utf8"));
    }
  });
});
