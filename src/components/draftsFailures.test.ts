/**
 * The line and the log record of a refused inline change in the Drafts panel
 * (`DRP-drafts-panel.md` DRP-FR-11, DRP-FR-23, DRP-FR-24).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import { flushLogs, resetLogBufferForTest } from "../logging";
import { inlineFailureText } from "./draftsFailures";

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  invokeMock.mockResolvedValue(undefined);
});
afterEach(() => resetLogBufferForTest());

function records(): Array<{ fields: Record<string, unknown> }> {
  flushLogs();
  return invokeMock.mock.calls
    .filter((c) => c[0] === "append_log_records")
    .flatMap((c) => (c[1] as { records: Array<Record<string, unknown>> }).records)
    .filter((r) => r.message === "drafts panel: inline change refused") as never;
}

describe("inlineFailureText", () => {
  it("DRP-FR-23, DRP-FR-24: a known refusal is a sentence, and the record has its code and no name", () => {
    expect(inlineFailureText("create-folder", 'a folder called "Secret plans" is already here')).toBe(
      "A folder with that name is already here.",
    );
    expect(records()[0].fields).toEqual({ operation: "create-folder", code: "folder_exists" });
    expect(JSON.stringify(records())).not.toContain("Secret plans");
  });

  it("DRP-FR-11: a collision of the prompt's file name is a sentence", () => {
    expect(inlineFailureText("rename-draft", new Error("already exists in this change: notes.md"))).toBe(
      "The change already holds a file with that name.",
    );
  });

  it("DRP-FR-24: an unknown refusal is the sentence of its operation, with the leading code logged", () => {
    expect(inlineFailureText("rename-folder", "draft_store_unwritable: io error at /Users/me")).toBe(
      "The folder could not be renamed.",
    );
    expect(records()[0].fields).toEqual({ operation: "rename-folder", code: "draft_store_unwritable" });
  });

  it("DRP-FR-11: an unknown refusal that has no code logs unknown", () => {
    expect(inlineFailureText("rename-draft", "Permission denied at /Users/me")).toBe(
      "The change could not be renamed.",
    );
    expect(records()[0].fields).toEqual({ operation: "rename-draft", code: "unknown" });
  });
});
