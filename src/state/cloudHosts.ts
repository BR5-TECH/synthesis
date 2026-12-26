/**
 * The cloud hosts of this laptop, as the backend last told them
 * (`../../specifications/core/CLH-cloud-hosts.md`). The badge, the line of a VM
 * that starts, the dialogs, and the settings read the same list.
 */
import { useSyncExternalStore } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";

import * as api from "../api";
import { logWarn } from "../logging";
import type { CloudHost } from "../types";

let hosts: readonly CloudHost[] = [];
let loaded = false;
let following: Promise<UnlistenFn> | null = null;
/** Ends the reads of an earlier test, and of a read that a newer one replaced. */
let turn = 0;
const listeners = new Set<() => void>();

export async function refreshCloudHosts(): Promise<void> {
  const mine = ++turn;
  try {
    const list = await api.listCloudHosts();
    if (mine !== turn || !Array.isArray(list)) return;
    hosts = list;
    loaded = true;
    for (const listener of listeners) listener();
  } catch (error) {
    logWarn(["frontend", "remote"], "cloud hosts could not be read", { error: String(error) });
  }
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  if (!following) {
    following = api.onCloudHostsChanged(() => void refreshCloudHosts());
    following.catch(() => {
      following = null;
    });
    void refreshCloudHosts();
  }
  return () => {
    listeners.delete(listener);
    if (listeners.size > 0) return;
    void following?.then((stop) => stop()).catch(() => {});
    following = null;
  };
}

export function useCloudHosts(): readonly CloudHost[] {
  return useSyncExternalStore(subscribe, () => hosts);
}

export function useCloudHostsLoaded(): boolean {
  return useSyncExternalStore(subscribe, () => loaded);
}

/** The cloud host of an environment, or `null` for a host of the author. */
export function useCloudHostOf(environment: string | null): CloudHost | null {
  return useCloudHosts().find((one) => environment !== null && one.environment === environment) ?? null;
}

export function resetCloudHostsForTest(): void {
  turn += 1;
  hosts = [];
  loaded = false;
  void following?.then((stop) => stop()).catch(() => {});
  following = null;
  listeners.clear();
}
