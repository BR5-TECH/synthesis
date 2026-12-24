/**
 * The remote environments of this laptop, as the backend last told them
 * (`../../specifications/ui/RNU-remote-environments-ui.md`).
 *
 * A module store: the badge, the line of a lost connection, the picker, and the
 * settings all read the same list.
 */
import { useSyncExternalStore } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";

import * as api from "../api";
import { onEnvironmentChanged } from "../environmentEvents";
import { logWarn } from "../logging";
import type { Environment } from "../types";
import { parseAddress } from "./environmentAddress";

let environments: readonly Environment[] = [];
let loaded = false;
let following: Promise<UnlistenFn> | null = null;
/** Ends the reads of an earlier test. */
let life = 0;
const listeners = new Set<() => void>();

function publish(next: readonly Environment[]): void {
  environments = next;
  for (const listener of listeners) listener();
}

export async function refreshEnvironments(): Promise<void> {
  const mine = life;
  try {
    const list = await api.listEnvironments();
    if (mine !== life || !Array.isArray(list)) return;
    loaded = true;
    publish(list);
  } catch (error) {
    logWarn(["frontend"], "environments could not be read", { error: String(error) });
  }
}

function follow(): void {
  if (following) return;
  following = onEnvironmentChanged((change) => {
    if (change.id === null) return;
    if ("removed" in change) {
      publish(environments.filter((known) => known.id !== change.id));
      return;
    }
    const known = environments.some((one) => one.id === change.id);
    publish(
      known
        ? environments.map((one) => (one.id === change.id ? change : one))
        : [...environments, change],
    );
  });
  following.catch(() => {
    following = null;
  });
  void refreshEnvironments();
}

function unfollow(): void {
  void following?.then((stop) => stop()).catch(() => {});
  following = null;
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  follow();
  return () => {
    listeners.delete(listener);
    // The next reader follows again, and reads the list again.
    if (listeners.size === 0) unfollow();
  };
}

export function useEnvironments(): readonly Environment[] {
  return useSyncExternalStore(subscribe, () => environments);
}

export function useEnvironmentsLoaded(): boolean {
  return useSyncExternalStore(subscribe, () => loaded);
}

/** One environment, or `null` where the id names none. */
export function useEnvironment(id: string | null): Environment | null {
  return useEnvironments().find((one) => one.id === id) ?? null;
}

const never = () => () => {};

/** The name of an environment. Without an id it asks the backend for nothing. */
export function useEnvironmentName(id: string | null): string | null {
  return useSyncExternalStore(
    id === null ? never : subscribe,
    () => environments.find((one) => one.id === id)?.name ?? null,
  );
}

/** The name of the environment of a project path, or `null` for a local one. */
export function environmentNameOf(
  path: string,
  known: readonly Environment[],
): string | null {
  const address = parseAddress(path);
  if (!address) return null;
  return known.find((one) => one.id === address.environment)?.name ?? "Remote environment";
}

export function resetEnvironmentsForTest(): void {
  life += 1;
  environments = [];
  loaded = false;
  unfollow();
  listeners.clear();
}
