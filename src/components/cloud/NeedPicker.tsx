/**
 * What the author needs of a VM: three sliders, the location, and the processor
 * (`../../../specifications/ui/MPU-move-project-ui.md` MPU-FR-PPCD).
 */
import { useId, useRef } from "react";

import type { CpuKind, HostNeed } from "../../types";
import {
  ARCHITECTURES,
  AREAS,
  CPU_CHOICES,
  NEED_PARTS,
  partText,
  stepsWith,
  type NeedPart,
} from "./needModel";

interface NeedPickerProps {
  need: HostNeed;
  /** What stands beside the title: where the values come from. */
  note: string;
  onChange: (change: Partial<HostNeed>) => void;
  /** Absent where a VM changes its size. */
  onLikeThisComputer?: () => void;
  /** A VM that exists keeps its location and its processor. */
  isFixedPlace?: boolean;
  /** A disk that exists cannot shrink. */
  leastDiskGb?: number;
}

export function NeedPicker({
  need,
  note,
  onChange,
  onLikeThisComputer,
  isFixedPlace = false,
  leastDiskGb = 0,
}: NeedPickerProps) {
  // A value that is no stop stays a stop, so that the slider does not jump under
  // the pointer.
  const extra = useRef<Record<NeedPart, Set<number>>>({
    cpus: new Set(),
    memoryGb: new Set(),
    diskGb: new Set(),
  });
  const id = useId();
  return (
    <div className="need" role="group" aria-labelledby={`${id}-title`}>
      <div className="need__head">
        <span className="need__title" id={`${id}-title`}>
          I need at least
        </span>
        <span className="need__note">{note}</span>
        {onLikeThisComputer && (
          <button type="button" className="btn btn--default btn--sm" onClick={onLikeThisComputer}>
            Like this computer
          </button>
        )}
      </div>
      <div>
        {NEED_PARTS.map(([part, label]) => {
          const value = need[part];
          extra.current[part].add(value);
          const all = stepsWith(part, extra.current[part]);
          const steps = part === "diskGb" ? all.filter((gb) => gb >= leastDiskGb) : all;
          return (
            <label key={part} className="need__slider">
              <span className="need__label">{label}</span>
              <input
                type="range"
                min={0}
                max={steps.length - 1}
                step={1}
                value={steps.indexOf(value)}
                aria-valuetext={part === "cpus" ? `${value} CPUs` : partText(part, value)}
                onChange={(event) => onChange({ [part]: steps[Number(event.target.value)] })}
              />
              <output className="need__value">{partText(part, value)}</output>
            </label>
          );
        })}
      </div>
      {!isFixedPlace && (
        <div className="need__choices">
          <Choice
            label="Location"
            value={need.area}
            options={AREAS}
            onChange={(area) => onChange({ area })}
          />
          <Choice
            label="Processor"
            value={need.architecture ?? ""}
            options={ARCHITECTURES}
            onChange={(architecture) => onChange({ architecture: architecture || undefined })}
          />
          {need.cpu && <CpuChoice need={need} onChange={onChange} />}
        </div>
      )}
    </div>
  );
}

export function CpuChoice({ need, onChange }: Pick<NeedPickerProps, "need" | "onChange">) {
  return (
    <Choice
      label="CPU type"
      value={need.cpu ?? ""}
      options={CPU_CHOICES}
      onChange={(cpu) => onChange({ cpu: (cpu || undefined) as CpuKind | undefined })}
    />
  );
}

interface ChoiceProps {
  label: string;
  value: string;
  options: readonly (readonly [string, string])[];
  onChange: (value: string) => void;
}

export function Choice({ label, value, options, onChange }: ChoiceProps) {
  return (
    <label className="need__choice">
      {label}
      <select
        className="select select--sm"
        value={value}
        onChange={(event) => onChange(event.target.value)}
      >
        {options.map(([key, text]) => (
          <option key={key} value={key}>
            {text}
          </option>
        ))}
      </select>
    </label>
  );
}
