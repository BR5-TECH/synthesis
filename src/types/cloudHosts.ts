/**
 * Cloud hosts: VMs of a vendor that hold projects
 * (`../../specifications/core/CLH-cloud-hosts.md`, "Contract surface").
 */
import type { CpuKind } from "./compute";

/** CLH-FR-CRYV: the least that the author needs. */
export interface HostNeed {
  cpus: number;
  memoryGb: number;
  diskGb: number;
  /** One of the areas of MSZ-FR-ZDER. */
  area: string;
  /** As Docker names it. Absent for each one. */
  architecture?: string;
  cpu?: CpuKind;
}

/** CLH-FR-RACB. */
export interface FirstHostNeed {
  need: HostNeed;
  source: "last" | "dev_container" | "laptop";
}

/** CLH-FR-FWUP: one machine with its price. It goes back unchanged. */
export interface HostOffer {
  serverType: string;
  location: string;
  cores: number;
  memoryGb: number;
  diskGb: number;
  architecture: string;
  cpu?: CpuKind;
  hourly: number;
  monthly: number;
  /** The price while the VM is stopped, where that is less. */
  stoppedMonthly?: number;
  currency: string;
  extraCost: boolean;
  /** CLH-FR-NVHE. */
  stopsWhenIdle: boolean;
  /** What the price is for. */
  terms: string;
}

export type NeedMiss = "cpus" | "memory" | "disk" | "area" | "architecture" | "cpu";

export interface CloudHostFailure {
  code: string;
  message: string;
}

export interface ProviderOffers {
  providerId: string;
  label: string;
  /** From the lowest price to the highest. */
  offers: HostOffer[];
  /** CLH-FR-UGFN: only where nothing meets the need. */
  nearest?: HostOffer & { misses: NeedMiss[] };
  failure?: CloudHostFailure;
}

export type CloudHostState =
  | "creating"
  | "incomplete"
  | "running"
  | "starting"
  | "stopping"
  | "stopped"
  | "resizing"
  | "deleting"
  | "gone"
  | "unknown";

export type CloudHostPhase = "create_vm" | "set_up" | "install_service";

export interface CloudHost {
  id: string;
  name: string;
  providerId: string;
  environment?: string;
  state: CloudHostState;
  offer: HostOffer;
  idleStop: boolean;
  /** When this laptop saw the stop for the first time, in Unix milliseconds. */
  stoppedAt?: number;
  phase?: CloudHostPhase;
  /** What the step does now, as a sentence. */
  detail?: string;
  /** CLH-FR-AHML: why the last delete did not succeed. */
  failure?: CloudHostFailure;
  /** CLH-FR-RXVQ: the vendor holds the VM, and the application has no record. */
  unrecorded: boolean;
}

export interface CreatedCloudHost {
  host: CloudHost;
  /** The id of its environment. */
  environment: string;
}

/** CLH-FR-CDLH: what a delete of the host loses. */
export interface CloudHostWork {
  /** The host answered. */
  known: boolean;
  projects: {
    name: string;
    path: string;
    commits: number;
    uncommitted: number;
    records: number;
    stashes: number;
  }[];
  /** The projects with a run or a turn that works. */
  working: string[];
}
