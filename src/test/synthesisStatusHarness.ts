/**
 * Shared parts of the synthesis status control tests: status builders, an event
 * bus for `listen`, and an `invoke` mock that routes by command name.
 */
import { vi } from "vitest";
import type { SynthesisOldCopies, SynthesisStatus } from "../types";

export const QUIET: SynthesisStatus = {
  migration: { state: "none" },
  sync: { state: "synced", pendingCommits: 0 },
};

export function withSync(
  sync: Partial<SynthesisStatus["sync"]> & Pick<SynthesisStatus["sync"], "state">,
): SynthesisStatus {
  return { migration: { state: "none" }, sync: { pendingCommits: 0, ...sync } };
}

export function withMigration(migration: SynthesisStatus["migration"]): SynthesisStatus {
  return { migration, sync: { state: "synced", pendingCommits: 0 } };
}

/** A migrated project whose code branch still tracks old copies (SBM-FR-PVQN). */
export function withOldCopies(oldCopies: Partial<SynthesisOldCopies> = {}): SynthesisStatus {
  return withMigration({
    state: "done",
    oldCopies: { base: "origin/main", count: 234, ...oldCopies },
  });
}

type Handler = (event: { payload: unknown }) => void;

/** The handlers `listen` registered, by event name. */
export function createBus() {
  let handlers: Record<string, Handler[]> = {};
  return {
    listen: (name: string, handler: Handler) => {
      (handlers[name] ??= []).push(handler);
      return Promise.resolve(() => {
        handlers[name] = (handlers[name] ?? []).filter((h) => h !== handler);
      });
    },
    emit: (name: string, payload: unknown) =>
      (handlers[name] ?? []).forEach((h) => h({ payload })),
    count: (name: string) => (handlers[name] ?? []).length,
    reset: () => {
      handlers = {};
    },
  };
}

/**
 * An `invoke` mock that answers the synthesis commands from `answers` and
 * the background log flush, and rejects every other command.
 */
export function createInvoke(initial: SynthesisStatus | Error) {
  const answers: Record<string, () => Promise<unknown>> = {
    get_synthesis_status: () =>
      initial instanceof Error ? Promise.reject(initial) : Promise.resolve(initial),
  };
  const mock = vi.fn((cmd: string, _args?: unknown): Promise<unknown> => {
    if (cmd === "append_log_records") return Promise.resolve();
    const answer = answers[cmd];
    if (answer) return answer();
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
  return {
    mock,
    answer: (cmd: string, run: () => Promise<unknown>) => {
      answers[cmd] = run;
    },
    calls: (cmd: string) => mock.mock.calls.filter((c) => c[0] === cmd).length,
  };
}
