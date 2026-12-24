/**
 * The fields that the forms of the compute providers share.
 */
import { useId, type ReactNode } from "react";

import type { ComputeProvider, ComputeProviderInput, ProviderKind } from "../../types/compute";

type Change = Partial<ComputeProviderInput>;
/** Change some values of the form, from the values that it has then. */
export type Patch = (change: Change | ((prev: ComputeProviderInput) => Change)) => void;

export interface KindFieldsProps {
  input: ComputeProviderInput;
  patch: Patch;
  /** The record that is edited. Absent for a new one. */
  provider?: ComputeProvider;
}

/** The values that a new provider starts with (CPV-FR-DFLT, AWP-FR-WQQT). */
const DEFAULTS: Record<ProviderKind, [type: string, location: string, image: string]> = {
  ssh: ["", "", ""],
  hetzner: ["cx33", "fsn1", "docker-ce"],
  aws: ["m7i-flex.xlarge", "us-east-1", "ubuntu-24.04"],
};

export function initialInput(kind: ProviderKind, provider?: ComputeProvider): ComputeProviderInput {
  const [serverType, location, image] = DEFAULTS[kind];
  return {
    id: provider?.id,
    kind,
    label: provider?.label ?? "",
    host: provider?.host ?? "",
    port: provider?.port ?? 22,
    user: provider?.user ?? "",
    serverType: provider?.serverType || serverType,
    location: provider?.location || location,
    image: provider?.image || image,
    destroyWhen: provider?.destroyWhen ?? "merged",
    idleTimeoutMinutes: provider?.idleTimeoutMinutes ?? 30,
    maxLifetimeMinutes: provider?.maxLifetimeMinutes ?? 480,
    maxMachines: provider?.maxMachines ?? 2,
    aws:
      kind === "aws"
        ? (provider?.aws ?? {
            startUrl: "",
            ssoRegion: "us-east-1",
            accountId: "",
            accountName: "",
            roleName: "",
            diskGb: 80,
            subnetId: "",
          })
        : undefined,
  };
}

interface FieldProps<T> {
  label: string;
  value: T;
  onChange: (value: T) => void;
}

export function TextField({
  label,
  value,
  onChange,
  placeholder,
  first,
  optional,
  secret,
  note,
}: FieldProps<string> & {
  placeholder?: string;
  first?: boolean;
  optional?: boolean;
  secret?: boolean;
  note?: ReactNode;
}) {
  const id = useId();
  return (
    <div className="docker-field">
      <label className="t-label" htmlFor={id}>
        {label}
        {optional && <span className="docker-field__optional"> (optional)</span>}
      </label>
      <input
        id={id}
        className={secret ? "input input--mono" : "input"}
        type={secret ? "password" : "text"}
        autoComplete="off"
        autoFocus={first}
        spellCheck={false}
        value={value}
        placeholder={placeholder}
        aria-describedby={note ? `${id}-note` : undefined}
        onChange={(e) => onChange(e.target.value)}
      />
      {note && (
        <p className="t-ui-xs" id={`${id}-note`}>
          {note}
        </p>
      )}
    </div>
  );
}

export function NumberField({
  label,
  value,
  onChange,
  min = 1,
  max,
}: FieldProps<number> & { min?: number; max: number }) {
  const id = useId();
  return (
    <div className="docker-field">
      <label className="t-label" htmlFor={id}>
        {label}
      </label>
      <input
        id={id}
        className="input"
        type="number"
        min={min}
        max={max}
        value={value || ""}
        onChange={(e) => onChange(Number(e.target.value) || 0)}
      />
    </div>
  );
}

export function SelectField({
  label,
  value,
  onChange,
  options,
  note,
}: FieldProps<string> & {
  options: ReadonlyArray<readonly [value: string, text: string]>;
  note?: string;
}) {
  const id = useId();
  return (
    <div className="docker-field">
      <label className="t-label" htmlFor={id}>
        {label}
      </label>
      <select
        id={id}
        className="input"
        value={value}
        aria-describedby={note ? `${id}-note` : undefined}
        onChange={(e) => onChange(e.target.value)}
      >
        {options.map(([key, text]) => (
          <option key={key} value={key}>
            {text}
          </option>
        ))}
      </select>
      {note && (
        <p className="t-ui-xs" id={`${id}-note`}>
          {note}
        </p>
      )}
    </div>
  );
}
