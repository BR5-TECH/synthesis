/**
 * The draft creation of a Flow task (`../../../specifications/ui/FLO-flow.md`
 * FLO-FR-NRBV), through the shell's draft actions.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("../../logging", async (original) => ({
  ...(await original<typeof import("../../logging")>()),
  logWarn: vi.fn(),
}));

import { logWarn } from "../../logging";
import { DraftSessionStore } from "../../state/draftSessions";
import { createDraftTabActions } from "./draftActions";

/** The actions over a strip that a test can watch. */
function actions() {
  const deps = {
    drafts: new DraftSessionStore(),
    tabsRef: { current: [] },
    setTabs: vi.fn(),
    setActiveTab: vi.fn(),
    activateTab: vi.fn(),
    bumpDrafts: vi.fn(),
  };
  return { deps, ...createDraftTabActions(deps) };
}

let createAnswer: () => Promise<unknown>;
const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd);

beforeEach(() => {
  vi.mocked(logWarn).mockClear();
  createAnswer = () =>
    Promise.resolve({
      draft: { id: "d-9", name: "Tokenize", promptPath: "Tokenize.md", status: "active" },
      file: "Tokenize.md",
    });
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "create_draft") return createAnswer();
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
});

describe("createDraft (GRU-FR-WTWI)", () => {
  it("GRU-FR-WTWI, GRU-FR-GLSO, DRS-FR-MUWV: a follow-up draft names the run it follows, opens its tab, and starts nothing", async () => {
    const { deps, createDraft } = actions();

    await createDraft({ followsRunId: "r1" });

    expect(calls("create_draft")).toEqual([
      ["create_draft", { name: null, folder: null, followsRunId: "r1" }],
    ]);
    expect(invokeMock.mock.calls.filter((c) => String(c[0]).startsWith("start_"))).toEqual([]);
    expect(deps.activateTab).toHaveBeenCalled();
  });
});

describe("createNamedDraft (FLO-FR-NRBV)", () => {
  it("FLO-FR-NRBV: a created draft is returned with its id and name, and no tab opens", async () => {
    const { deps, createNamedDraft } = actions();

    await expect(createNamedDraft("Tokenize")).resolves.toEqual({
      ok: true,
      draft: { id: "d-9", name: "Tokenize" },
    });
    expect(calls("create_draft")).toEqual([["create_draft", { name: "Tokenize", folder: null }]]);
    expect(deps.setTabs).not.toHaveBeenCalled();
    expect(deps.activateTab).not.toHaveBeenCalled();
    expect(deps.bumpDrafts).toHaveBeenCalledTimes(1);
  });

  it("FLO-FR-NRBV: a refused creation returns the refusal's text, and logs its code alone", async () => {
    createAnswer = () =>
      Promise.reject({ code: "draft_name_taken", message: "A draft named Tokenize exists." });
    const { deps, createNamedDraft } = actions();

    await expect(createNamedDraft("Tokenize")).resolves.toEqual({
      ok: false,
      error: "A draft named Tokenize exists.",
    });
    expect(logWarn).toHaveBeenCalledWith(["frontend"], "draft creation for a Flow item failed", {
      code: "draft_name_taken",
    });
    expect(deps.setTabs).not.toHaveBeenCalled();
  });
});
