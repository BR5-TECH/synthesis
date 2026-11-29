/**
 * The shared set-up of the Graduation runs section tests
 * (`../components/GraduationRuns/index*.test.tsx`).
 *
 * Each test file mocks `@tauri-apps/api/core` and `@tauri-apps/api/event`
 * with `vi.fn()` and calls `resetRunsBackend()` in `beforeEach`. A test sets
 * what the backend answers through `backend`.
 */
import { act, render, screen, waitFor } from "@testing-library/react";
import { expect, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { GraduationRuns } from "../components/GraduationRuns";
import { resetLogBufferForTest } from "../logging";
import { resetAppPreferencesCache } from "../state/appPreferences";
import { forgetEveryDraft } from "../state/escalationDrafts";
import { forgetEverything } from "../state/graduationSelection";
import type { GraduationQueue } from "../types";
import { makeQueue, makeRun } from "./graduationFixtures";
import { pickSelector } from "./selectors";

export const invoked = vi.mocked(invoke);
export const listened = vi.mocked(listen);

/** What the backend answers with, per command. */
export const backend: {
  queue: GraduationQueue;
  railFraction: number;
  refusals: Record<string, string>;
} = {
  queue: makeQueue([]),
  railFraction: 0.2,
  refusals: {},
};

/** Puts the backend and every module store the section reads back to the start. */
export function resetRunsBackend(): void {
  backend.queue = makeQueue([makeRun("r1", "working")]);
  backend.railFraction = 0.2;
  backend.refusals = {};
  invoked.mockReset();
  invoked.mockImplementation(async (command: string) => {
    if (backend.refusals[command]) throw backend.refusals[command];
    switch (command) {
      case "list_graduation_queue":
        return backend.queue;
      case "load_app_preferences":
        return { graduationRailWidthFraction: backend.railFraction };
      case "list_work_streams":
        return [];
      default:
        return undefined;
    }
  });
  listened.mockReset();
  listened.mockImplementation(async () => () => {});
  resetAppPreferencesCache();
  forgetEverything();
  forgetEveryDraft();
  resetLogBufferForTest();
}

/** The command names the section has invoked, in order. */
export function commands(): string[] {
  return invoked.mock.calls.map(([command]) => command as string);
}

/** Whether a command is a read of the listing. */
export const isListing = (command: string) => command === "list_graduation_queue";

/** Render the section and wait for its first read of the queue. */
export async function open(props: Parameters<typeof GraduationRuns>[0] = {}) {
  render(<GraduationRuns {...props} />);
  await screen.findByTestId("graduation-section");
  await waitFor(() => expect(commands()).toContain("list_graduation_queue"));
  return props;
}

/**
 * Open the section and put the rail in **All**.
 *
 * The rail rests on **In-flight** (GRH-FR-WIMY), so a test about a run that has
 * ended has to ask for the position that lists it, exactly as its author would.
 */
export async function openAll(props: Parameters<typeof GraduationRuns>[0] = {}) {
  const opened = await open(props);
  await pickSelector("Run view", "all");
  return opened;
}

/** Fire one of the two events the section reloads on. */
export async function fire(event: string) {
  const handlers = listened.mock.calls
    .filter(([name]) => name === event)
    .map(([, handler]) => handler as (payload: unknown) => void);
  expect(handlers.length).toBeGreaterThan(0);
  await act(async () => {
    for (const handler of handlers) handler({ payload: {} });
  });
}

/** The full path of every path row a list renders, in order. */
export function leafPaths(list: HTMLElement): string[] {
  return Array.from(list.querySelectorAll<HTMLElement>("[data-path]")).map(
    (row) => row.dataset.path ?? "",
  );
}
