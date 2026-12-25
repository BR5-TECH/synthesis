/**
 * Cloud hosts (`../../specifications/core/CLH-cloud-hosts.md`, "Contract
 * surface").
 */
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import { invoke } from "./invoke";
import type {
  CloudHost,
  CloudHostWork,
  CreatedCloudHost,
  FirstHostNeed,
  HostNeed,
  HostOffer,
  ProviderOffers,
} from "../types/cloudHosts";

export const suggestHostNeed = (project: string | null) =>
  invoke<FirstHostNeed>("suggest_host_need", { project });

/** With `host`, the sizes that this cloud host can change to. */
export const findHostOffers = (need: HostNeed, host: string | null = null) =>
  invoke<ProviderOffers[]>("find_host_offers", { need, host });

/** CLH-FR-YNAF: the offer carries the price that the author confirmed. */
export const createCloudHost = (
  providerId: string,
  offer: HostOffer,
  name: string,
  need: HostNeed | null,
  project: string | null,
) => invoke<CreatedCloudHost>("create_cloud_host", { providerId, offer, name, need, project });

export const continueCloudHostCreation = (host: string) =>
  invoke<CreatedCloudHost>("continue_cloud_host_creation", { host });

export const cancelCloudHostCreation = (host: string) =>
  invoke<void>("cancel_cloud_host_creation", { host });

export const listCloudHosts = () => invoke<CloudHost[]>("list_cloud_hosts");

export const startCloudHost = (host: string) => invoke<void>("start_cloud_host", { host });

export const stopCloudHost = (host: string, evenBusy = false) =>
  invoke<void>("stop_cloud_host", { host, evenBusy });

export const resizeCloudHost = (host: string, offer: HostOffer, evenBusy = false) =>
  invoke<void>("resize_cloud_host", { host, offer, evenBusy });

export const setCloudHostIdleStop = (host: string, on: boolean) =>
  invoke<void>("set_cloud_host_idle_stop", { host, on });

export const checkCloudHostWork = (host: string) =>
  invoke<CloudHostWork>("check_cloud_host_work", { host });

export const deleteCloudHost = (host: string) => invoke<void>("delete_cloud_host", { host });

/** CLH-FR-PFCG: only where the vendor has the VM no more. */
export const forgetCloudHost = (host: string) => invoke<void>("forget_cloud_host", { host });

export const onCloudHostsChanged = (handler: () => void): Promise<UnlistenFn> =>
  listen("cloud-hosts-changed", handler);
