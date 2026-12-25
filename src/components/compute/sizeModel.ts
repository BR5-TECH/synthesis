/**
 * The rows of the list of server types, for each vendor the same
 * (`../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-PKDG,
 * RXU-FR-KZOI).
 */
import type { CpuKind, DiskSize, MachineSize, ServerType } from "../../types/compute";

/** RXU-FR-KZOI. */
export const MOST_ROWS = 50;

export interface SizeRow {
  type: ServerType;
  /** `null` where the vendor has no price in the location. */
  hourly: number | null;
  offered: boolean;
  /** The other locations where a new machine can have this type. */
  elsewhere: string[];
}

export interface SizeFilter {
  text: string;
  cores: number;
  memoryGb: number;
  /** Empty for each one. */
  architecture: string;
  cpu: CpuKind | "";
}

export const NO_FILTER: SizeFilter = { text: "", cores: 0, memoryGb: 0, architecture: "", cpu: "" };

/** The types as a location offers them: the ones on offer first, then by price. */
export function rowsAt(types: ServerType[], location: string): SizeRow[] {
  const rows = types.map((type) => {
    const here = type.locations.find((entry) => entry.name === location);
    return {
      type,
      hourly: here?.hourly ?? null,
      offered: here?.offered ?? false,
      elsewhere: type.locations
        .filter((entry) => entry.offered && entry.name !== location)
        .map((entry) => entry.name),
    };
  });
  return rows.sort(
    (a, b) =>
      Number(b.offered) - Number(a.offered) ||
      (a.hourly ?? Infinity) - (b.hourly ?? Infinity) ||
      a.type.cores - b.type.cores ||
      a.type.name.localeCompare(b.type.name),
  );
}

/**
 * RXU-FR-SGQE: the type to use in a location: the wanted one, or the cheapest
 * offered one of its architecture with at least its processors and memory. The
 * wanted name stays where the vendor has no such type, and its price says why.
 */
export function typeAt(types: ServerType[], wanted: string, location: string): string {
  const base = types.find(({ name }) => name === wanted);
  if (!base) return wanted;
  const offered = rowsAt(types, location).filter((row) => row.offered);
  if (offered.some(({ type }) => type === base)) return wanted;
  const fit = offered.find(
    ({ type }) =>
      type.architecture === base.architecture &&
      type.cores >= base.cores &&
      type.memoryGb >= base.memoryGb,
  );
  return fit?.type.name ?? wanted;
}

/** The rows to show, and how many others match. The chosen type is always there. */
export function shownRows(
  rows: SizeRow[],
  filter: SizeFilter,
  chosen: string,
): { shown: SizeRow[]; others: number } {
  const text = filter.text.trim().toLowerCase();
  const matches = rows.filter(
    ({ type }) =>
      type.name.toLowerCase().includes(text) &&
      type.cores >= filter.cores &&
      type.memoryGb >= filter.memoryGb &&
      (!filter.architecture || type.architecture === filter.architecture) &&
      (!filter.cpu || type.cpu === filter.cpu),
  );
  const first = matches.slice(0, MOST_ROWS);
  const others = matches.length - first.length;
  if (first.some(({ type }) => type.name === chosen)) return { shown: first, others };
  const pinned = rows.filter(({ type }) => type.name === chosen);
  // A pinned match is one of the others that are not shown.
  const isMatch = matches.some(({ type }) => type.name === chosen);
  return { shown: [...pinned, ...first], others: isMatch ? others - 1 : others };
}

/** The steps of a "least" filter that keep at least one type. */
export const stepsUpTo = (steps: readonly number[], values: number[]) =>
  steps.filter((step) => values.some((value) => value >= step));

export const CPU_KINDS: Record<CpuKind, string> = {
  shared: "Shared",
  dedicated: "Dedicated",
  burstable: "Burstable",
};

export function diskText(disk: DiskSize | null | undefined): string {
  if (!disk) return "";
  const speed = [
    disk.iops ? `${disk.iops} IOPS` : "",
    disk.throughputMib ? `${disk.throughputMib} MiB/s` : "",
  ].filter(Boolean);
  return [`${disk.gb} GB disk`, ...speed].join(", ");
}

/** A size in one line, such as `m8g.large, 80 GB disk`. */
export const sizeText = (size: MachineSize) =>
  [size.serverType, diskText(size.disk)].filter(Boolean).join(", ");

export const sameSize = (a: MachineSize, b: MachineSize) => sizeText(a) === sizeText(b);
