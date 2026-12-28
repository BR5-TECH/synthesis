/**
 * The task creation of a Flow task (`../../../specifications/ui/FLO-flow.md`
 * FLO-FR-NRBV), through the shell's task actions.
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
import { TaskSessionStore } from "../../state/taskSessions";
import { createTaskTabActions } from "./taskActions";

/** The actions over a strip that a test can watch. */
function actions() {
  const deps = {
    tasks: new TaskSessionStore(),
    tabsRef: { current: [] },
    setTabs: vi.fn(),
    setActiveTab: vi.fn(),
    activateTab: vi.fn(),
    bumpTasks: vi.fn(),
  };
  return { deps, ...createTaskTabActions(deps) };
}

let createAnswer: () => Promise<unknown>;
const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd);

beforeEach(() => {
  vi.mocked(logWarn).mockClear();
  createAnswer = () =>
    Promise.resolve({
      task: { id: "d-9", name: "Tokenize", promptPath: "Tokenize.md", status: "active" },
      file: "Tokenize.md",
    });
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "create_task") return createAnswer();
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
});

describe("createTask (GRU-FR-WTWI)", () => {
  it("GRU-FR-WTWI, GRU-FR-GLSO, DRS-FR-MUWV: a follow-up task names the run it follows, opens its tab, and starts nothing", async () => {
    const { deps, createTask } = actions();

    await createTask({ followsRunId: "r1" });

    expect(calls("create_task")).toEqual([
      ["create_task", { name: null, folder: null, followsRunId: "r1" }],
    ]);
    expect(invokeMock.mock.calls.filter((c) => String(c[0]).startsWith("start_"))).toEqual([]);
    expect(deps.activateTab).toHaveBeenCalled();
  });
});

describe("createNamedTask (FLO-FR-NRBV)", () => {
  it("FLO-FR-NRBV: a created task is returned with its id and name, and no tab opens", async () => {
    const { deps, createNamedTask } = actions();

    await expect(createNamedTask("Tokenize")).resolves.toEqual({
      ok: true,
      task: { id: "d-9", name: "Tokenize" },
    });
    expect(calls("create_task")).toEqual([["create_task", { name: "Tokenize", folder: null }]]);
    expect(deps.setTabs).not.toHaveBeenCalled();
    expect(deps.activateTab).not.toHaveBeenCalled();
    expect(deps.bumpTasks).toHaveBeenCalledTimes(1);
  });

  it("FLO-FR-NRBV: a refused creation returns the refusal's text, and logs its code alone", async () => {
    createAnswer = () =>
      Promise.reject({ code: "task_name_taken", message: "A task named Tokenize exists." });
    const { deps, createNamedTask } = actions();

    await expect(createNamedTask("Tokenize")).resolves.toEqual({
      ok: false,
      error: "A task named Tokenize exists.",
    });
    expect(logWarn).toHaveBeenCalledWith(["frontend"], "task creation for a Flow item failed", {
      code: "task_name_taken",
    });
    expect(deps.setTabs).not.toHaveBeenCalled();
  });
});
