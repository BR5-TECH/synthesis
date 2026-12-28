/** The entry **Plan this** of the menus of notes and tasks (NTS-FR-CERX, DRP-FR-DFGI). */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
const onDone = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { resetLogBufferForTest } from "../logging";
import { resetFactoryPostsForTest, takeFactoryPost } from "../state/factoryPosts";
import { resetFactoryTabsForTest } from "../state/factoryTabs";
import type { PlanSource } from "../state/planThis";
import { factoryState } from "../test/factoryFixtures";
import { PlanThisEntry } from "./PlanThisEntry";

let source: unknown;
let unpublished: { taskId: string }[];

beforeEach(() => {
  resetLogBufferForTest();
  onDone.mockClear();
  resetFactoryPostsForTest();
  resetFactoryTabsForTest();
  source = { kind: "file", flowId: "p", path: "p" };
  unpublished = [];
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "get_delivery_source") return Promise.resolve(source);
    if (cmd === "get_factory_state") return Promise.resolve({ ...factoryState(), unpublished });
    if (cmd === "open_factory_discussion") return Promise.resolve({ id: "d" });
    return Promise.reject(new Error(`unexpected ${cmd}`));
  });
});
afterEach(cleanup);

const TASK: PlanSource = { kind: "task", taskId: "d-1", name: "Alerts" };
const show = (about: PlanSource, refusal: string | null = null) =>
  render(
    <PlanThisEntry source={about} refusal={refusal} onDone={onDone}>
      {(label, reason, run) => (
        <button title={reason} disabled={reason !== undefined} onClick={run}>
          {label}
        </button>
      )}
    </PlanThisEntry>,
  );
const entry = () => screen.getByRole("button", { name: /^Plan this with @/ });

describe("PlanThisEntry", () => {
  it.each([
    ["NTS-FR-CERX: a note posts its text", { kind: "note", text: "Send alerts." } as PlanSource, "> Send alerts."],
    ["DRP-FR-DFGI: a task posts its name and id", TASK, 'the task "Alerts" (id d-1)'],
  ])("%s to the roadmap discussion", async (_name, about, text) => {
    show(about);
    await waitFor(() => expect(entry()).toBeEnabled());
    await userEvent.click(entry());
    expect(onDone).toHaveBeenCalled();
    expect(takeFactoryPost({ kind: "factory", surface: "roadmap", subject: null })).toContain(text);
  });

  it("NTS-FR-CERX, DRP-FR-DFGI: it is disabled with its reason", async () => {
    source = { kind: "none", reason: "no_source" };
    show(TASK);
    await waitFor(() => expect(entry()).toHaveAttribute("title", "The project has no delivery source"));
    cleanup();
    source = { kind: "file", flowId: "p", path: "p" };
    unpublished = [{ taskId: "d-1" }];
    show(TASK);
    await waitFor(() => expect(entry()).toHaveAttribute("title", "This task belongs to a feature already"));
    cleanup();
    show(TASK, "This note has no text");
    expect(entry()).toBeDisabled();
  });
});
