/** Fixed answers of the backend about cloud hosts. */
import type { CloudHost, HostNeed, HostOffer } from "../types";

export const NEED: HostNeed = { cpus: 8, memoryGb: 32, diskGb: 100, area: "europe" };

/** A machine that stays on. */
export const hostOffer = (over: Partial<HostOffer> = {}): HostOffer => ({
  serverType: "cx53",
  location: "fsn1",
  cores: 16,
  memoryGb: 32,
  diskGb: 320,
  architecture: "amd64",
  cpu: "shared",
  hourly: 0.036,
  monthly: 26.3,
  currency: "EUR",
  extraCost: false,
  stopsWhenIdle: false,
  terms: over.serverType ?? "cx53",
  ...over,
});

/** A machine that stops when idle. */
export const idleOffer = (over: Partial<HostOffer> = {}): HostOffer =>
  hostOffer({
    serverType: "m7i.2xlarge",
    location: "eu-central-1",
    cores: 8,
    diskGb: 100,
    cpu: "dedicated",
    hourly: 0.483,
    monthly: 352,
    stoppedMonthly: 9.52,
    currency: "USD",
    stopsWhenIdle: true,
    ...over,
  });

export const cloudHost = (over: Partial<CloudHost> = {}): CloudHost => ({
  id: "clh-1",
  name: "acme-vm",
  providerId: "cp-aws",
  environment: "c10d",
  state: "running",
  offer: idleOffer(),
  idleStop: true,
  unrecorded: false,
  ...over,
});
