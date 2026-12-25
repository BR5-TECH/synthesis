/**
 * The size of a VM: its server type and its disk (RXU-FR-PKDG, RXU-FR-KZOI,
 * RXU-FR-RSQP). It is the same for each vendor (RXU-FR-KOFD): the list and the
 * disk rules say what a vendor offers.
 */
import { useId, useMemo, useState } from "react";

import type { CpuKind, DiskRules, DiskSize, MachineSize } from "../../types/compute";
import { formatHourly } from "./computeText";
import { NumberField, OptionalNumberField, SelectField, TextField } from "./formFields";
import {
  CPU_KINDS,
  NO_FILTER,
  rowsAt,
  shownRows,
  stepsUpTo,
  type SizeFilter,
  type SizeRow,
} from "./sizeModel";
import type { ServerTypeList } from "./useServerTypes";

const CORES = [2, 4, 8, 16, 32, 64, 96, 128, 192];
const MEMORY_GB = [4, 8, 16, 32, 64, 128, 256, 512, 1024];

interface SizePickerProps {
  size: MachineSize;
  onChange: (size: MachineSize) => void;
  location: string;
  list: ServerTypeList;
  /** Absent where the server type fixes the disk. */
  rules?: DiskRules | null;
  /** Why there is no list, where the caller knows it. */
  noList?: string;
}

export function SizePicker({ size, onChange, location, list, rules, noList }: SizePickerProps) {
  const group = useId();
  const [filter, setFilter] = useState<SizeFilter>(NO_FILTER);
  const { types, reading, refusal } = list;
  const rows = useMemo(() => rowsAt(types, location.trim()), [types, location]);
  const { shown, others } = shownRows(rows, filter, size.serverType);
  const chosen = rows.find(({ type }) => type.name === size.serverType);
  const narrow = (change: Partial<SizeFilter>) => setFilter((prev) => ({ ...prev, ...change }));
  const withDisk = types.some((type) => type.diskGb);
  const least = (steps: readonly number[], values: number[], unit: string) => [
    ["0", "Any"] as const,
    ...stepsUpTo(steps, values).map((step) => [String(step), `${step}${unit} or more`] as const),
  ];
  const architectures = [...new Set(types.map((type) => type.architecture))].sort();
  const cpus = (Object.keys(CPU_KINDS) as CpuKind[]).filter((kind) =>
    types.some((type) => type.cpu === kind),
  );

  return (
    <div className="size-picker" role="group" aria-label="VM size">
      <TextField
        label="Server type"
        value={size.serverType}
        note={
          rows.length > 0
            ? "Choose a type in the list, or enter the name of another type of the vendor."
            : "Enter the name of a type of the vendor."
        }
        onChange={(serverType) => onChange({ ...size, serverType })}
      />
      {rows.length > 0 && (
        <>
          <div className="size-picker__filters" role="group" aria-label="Filter the server types">
            <TextField
              label="Name contains"
              value={filter.text}
              onChange={(text) => narrow({ text })}
            />
            <SelectField
              label="Processors"
              value={String(filter.cores)}
              options={least(CORES, types.map((type) => type.cores), "")}
              onChange={(cores) => narrow({ cores: Number(cores) })}
            />
            <SelectField
              label="Memory"
              value={String(filter.memoryGb)}
              options={least(MEMORY_GB, types.map((type) => type.memoryGb), " GB")}
              onChange={(memoryGb) => narrow({ memoryGb: Number(memoryGb) })}
            />
            {architectures.length > 1 && (
              <SelectField
                label="Architecture"
                value={filter.architecture}
                options={[["", "Any"], ...architectures.map((name) => [name, name] as const)]}
                onChange={(architecture) => narrow({ architecture })}
              />
            )}
            {cpus.length > 0 && (
              <SelectField
                label="Processor kind"
                value={filter.cpu}
                options={[["", "Any"], ...cpus.map((kind) => [kind, CPU_KINDS[kind]] as const)]}
                onChange={(cpu) => narrow({ cpu: cpu as CpuKind | "" })}
              />
            )}
          </div>
          <div
            className="size-picker__list"
            role="radiogroup"
            aria-label="Server types"
            data-disk={withDisk}
            data-cpu={cpus.length > 0}
          >
            <div className="size-row size-row--head" aria-hidden="true">
              <span />
              <span>Type</span>
              <span className="size-row__number">Processors</span>
              {cpus.length > 0 && <span className="size-row__wide">Kind</span>}
              <span className="size-row__number">Memory</span>
              {withDisk && <span className="size-row__number">Disk</span>}
              <span className="size-row__wide">Architecture</span>
              <span className="size-row__number">Price</span>
            </div>
            {shown.map((row) => (
              <Row
                key={row.type.name}
                row={row}
                group={group}
                withDisk={withDisk}
                withCpu={cpus.length > 0}
                checked={row.type.name === size.serverType}
                onChoose={() => onChange({ ...size, serverType: row.type.name })}
              />
            ))}
          </div>
        </>
      )}
      <p className="t-ui-xs" role="status">
        {reading
          ? "Reading the server types and their prices…"
          : refusal
            ? "The server types could not be read, so there is no list."
            : rows.length > 0
              ? [
                  others > 0 && `${others} more types match. Use the filters to see them.`,
                  shown.length === 0 && "No type matches these filters.",
                  rules && "The prices are without the disk.",
                ]
                  .filter(Boolean)
                  .join(" ")
              : (noList ?? "")}
      </p>
      {chosen?.type.extraCost && (
        <p className="t-ui-xs">
          {size.serverType} is a burstable type. The vendor bills long use of its processors in
          addition to this price.
        </p>
      )}
      {rules && size.disk && (
        <DiskFields disk={size.disk} rules={rules} onChange={(disk) => onChange({ ...size, disk })} />
      )}
    </div>
  );
}

interface RowProps {
  row: SizeRow;
  group: string;
  withDisk: boolean;
  withCpu: boolean;
  checked: boolean;
  onChoose: () => void;
}

function Row({ row, group, withDisk, withCpu, checked, onChoose }: RowProps) {
  const { type, hourly, offered, elsewhere } = row;
  const price = hourly === null ? "" : formatHourly(hourly, type.currency);
  const cpu = type.cpu ? CPU_KINDS[type.cpu].toLowerCase() : "";
  const absent = elsewhere.length > 0 ? `Only in ${elsewhere.join(", ")}` : "Not available";
  return (
    <label className="size-row" data-selected={checked} data-offered={offered}>
      <input
        type="radio"
        name={group}
        checked={checked}
        disabled={!offered}
        aria-label={[
          type.name,
          `${type.cores} ${cpu} processors`.replace("  ", " "),
          `${type.memoryGb} GB of memory`,
          type.diskGb ? `${type.diskGb} GB disk` : "",
          type.architecture,
          price,
          offered ? "" : absent,
        ]
          .filter(Boolean)
          .join(", ")}
        onChange={onChoose}
      />
      <span className="size-row__name">
        {type.name}
        <span className="size-row__note size-row__narrow">
          {[type.architecture, cpu].filter(Boolean).join(", ")}
        </span>
        {!offered && <span className="size-row__note">{absent}</span>}
      </span>
      <span className="size-row__number">{type.cores}</span>
      {withCpu && <span className="size-row__wide">{cpu}</span>}
      <span className="size-row__number">{type.memoryGb} GB</span>
      {withDisk && <span className="size-row__number">{type.diskGb ? `${type.diskGb} GB` : ""}</span>}
      <span className="size-row__wide">{type.architecture}</span>
      <span className="size-row__number">{price}</span>
    </label>
  );
}

interface DiskFieldsProps {
  disk: DiskSize;
  rules: DiskRules;
  onChange: (disk: DiskSize) => void;
}

/** RXU-FR-RSQP: an empty speed is the base speed of the vendor. */
function DiskFields({ disk, rules, onChange }: DiskFieldsProps) {
  return (
    <div className="compute-form__row">
      <NumberField
        label={`Disk (${rules.gb.min} to ${rules.gb.max} GB)`}
        min={rules.gb.min}
        max={rules.gb.max}
        value={disk.gb}
        onChange={(gb) => onChange({ ...disk, gb })}
      />
      {rules.iops && (
        <OptionalNumberField
          label="Disk IOPS"
          limits={rules.iops}
          value={disk.iops}
          onChange={(iops) => onChange({ ...disk, iops })}
        />
      )}
      {rules.throughputMib && (
        <OptionalNumberField
          label="Disk throughput, MiB/s"
          limits={rules.throughputMib}
          value={disk.throughputMib}
          onChange={(throughputMib) => onChange({ ...disk, throughputMib })}
        />
      )}
    </div>
  );
}
