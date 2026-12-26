/**
 * What the author needs of a new VM, and the words for what a provider offers
 * (`../../../specifications/ui/MPU-move-project-ui.md` MPU-FR-PPCD … MPU-FR-LUIU).
 */
import type { CpuKind, FirstHostNeed, HostNeed, HostOffer, NeedMiss, ProviderOffers } from "../../types";
import { formatHourly } from "../compute/computeText";
import { placeName } from "../compute/places";

export type NeedPart = "cpus" | "memoryGb" | "diskGb";

/** The stops of each slider. */
export const NEED_STEPS: Record<NeedPart, readonly number[]> = {
  cpus: [1, 2, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192],
  memoryGb: [2, 4, 8, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512, 768, 1024],
  diskGb: [20, 40, 60, 80, 100, 150, 200, 300, 400, 500, 750, 1000, 1500, 2000, 4000, 8000],
};

export const NEED_PARTS: readonly [NeedPart, string][] = [
  ["cpus", "CPUs"],
  ["memoryGb", "Memory"],
  ["diskGb", "Disk"],
];

/** The stops, with a value that is between them, such as the memory of a laptop. */
export const stepsWith = (part: NeedPart, extra: Iterable<number>): number[] =>
  [...new Set([...NEED_STEPS[part], ...extra])].sort((a, b) => a - b);

export const partText = (part: NeedPart, value: number): string =>
  part === "cpus" ? `${value}` : value >= 1000 && value % 1000 === 0 ? `${value / 1000} TB` : `${value} GB`;

export const AREAS: readonly [string, string][] = [
  ["europe", "Europe"],
  ["north_america", "North America"],
  ["south_america", "South America"],
  ["asia", "Asia"],
  ["oceania", "Oceania"],
  ["middle_east", "Middle East"],
  ["africa", "Africa"],
];

export const ARCHITECTURES: readonly [string, string][] = [
  ["", "x86 or Arm"],
  ["amd64", "x86"],
  ["arm64", "Arm"],
];

const CPU_TEXT: Record<CpuKind, string> = {
  shared: "Shared CPUs",
  dedicated: "Dedicated CPUs",
  burstable: "Burstable CPUs",
};

export const CPU_CHOICES: readonly [string, string][] = [
  ["", "Any"],
  ["shared", "Shared"],
  ["dedicated", "Dedicated"],
  ["burstable", "Burstable"],
];

/** MPU-FR-PPCD: where the first values come from. */
export const SOURCE_TEXT: Record<FirstHostNeed["source"], string> = {
  last: "As the last time for this project",
  dev_container: "From the dev container of this project",
  laptop: "Like this computer",
};

const architectureText = (name: string) => (name === "arm64" ? "Arm" : name === "amd64" ? "x86" : name);

export const machineText = ({ cores, memoryGb, diskGb }: HostOffer): string =>
  `${cores} CPUs, ${memoryGb} GB, ${partText("diskGb", diskGb)} disk`;

/** The machine with no disk, as a step or a badge names it. */
export const sizeText = ({ cores, memoryGb }: HostOffer): string => `${cores} CPUs, ${memoryGb} GB`;

/** MPU-FR-HJOP. */
export const lifeText = (offer: HostOffer): string =>
  `${placeName(offer.location)}, ${offer.stopsWhenIdle ? "stops when idle" : "stays on"}`;

/** MPU-FR-LMYG. */
export const kindText = (offer: HostOffer): string =>
  [offer.cpu && CPU_TEXT[offer.cpu], architectureText(offer.architecture), placeName(offer.location)]
    .filter(Boolean)
    .join(", ");

export const hourText = ({ hourly, currency }: Pick<HostOffer, "hourly" | "currency">): string =>
  formatHourly(hourly, currency);

export const monthPrice = (price: number, currency: string): string =>
  `about ${currency} ${price < 10 ? price.toFixed(1) : Math.round(price)}/month`;

/** The price that stays when nobody works: the one that the author forgets. */
export const monthText = (offer: HostOffer): string =>
  offer.stopsWhenIdle && offer.stoppedMonthly !== undefined
    ? `${monthPrice(offer.stoppedMonthly, offer.currency)} while stopped`
    : monthPrice(offer.monthly, offer.currency);

const MISS_TEXT: Record<NeedMiss, string> = {
  cpus: "enough CPUs",
  memory: "enough memory",
  disk: "a large enough disk",
  area: "a location in this area",
  architecture: "this processor",
  cpu: "this type of CPU",
};

/** MPU-FR-LUIU. */
export function missText({ label, nearest }: ProviderOffers): string {
  const missed = (nearest?.misses ?? []).map((part) => MISS_TEXT[part] ?? part);
  if (missed.length === 0) return `${label} has no machine for this.`;
  const list =
    missed.length === 1 ? missed[0] : `${missed.slice(0, -1).join(", ")} and ${missed[missed.length - 1]}`;
  return `${label} has no machine with ${list}.`;
}

export const needText = ({ cpus, memoryGb }: HostNeed): string =>
  `${cpus} CPUs and ${memoryGb} GB`;

/** The name of a new VM: the project, as a host name. */
export function vmNameOf(project: string): string {
  const name = project
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 40)
    .replace(/-+$/, "");
  return name ? `${name}-vm` : "synthesis-vm";
}
