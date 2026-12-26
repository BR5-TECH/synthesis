/**
 * The fields that the forms of the compute providers share.
 */
import { useId, type ReactNode } from "react";

import type {
  ComputeProvider,
  ComputeProviderInput,
  KindFacts,
  Limits,
  ProviderKind,
} from "../../types/compute";
import { KIND_LABELS } from "./computeText";

type Change = Partial<ComputeProviderInput>;
/** Change some values of the form, from the values that it has then. */
export type Patch = (change: Change | ((prev: ComputeProviderInput) => Change)) => void;

export interface KindFieldsProps {
  input: ComputeProviderInput;
  patch: Patch;
  /** The record that is edited. Absent for a new one. */
  provider?: ComputeProvider;
  /** The SSH hosts that a connection can go through. */
  jumpHosts: readonly ComputeProvider[];
}

/** `facts` holds what a new provider starts with (CPV-FR-DFLT, MSZ-FR-PPCK). */
export function initialInput(
  kind: ProviderKind,
  provider?: ComputeProvider,
  facts?: KindFacts,
): ComputeProviderInput {
  return {
    id: provider?.id,
    kind,
    label: provider?.label ?? "",
    host: provider?.host ?? "",
    port: provider?.port ?? 22,
    user: provider?.user ?? "",
    serverType: provider?.serverType || (facts?.serverType ?? ""),
    disk: provider ? provider.disk : facts?.disk,
    location: provider?.location || (facts?.location ?? ""),
    image: provider?.image || (facts?.image ?? ""),
    destroyWhen: provider?.destroyWhen ?? "merged",
    idleTimeoutMinutes: provider?.idleTimeoutMinutes ?? 30,
    maxLifetimeMinutes: provider?.maxLifetimeMinutes ?? 480,
    maxMachines: provider?.maxMachines ?? 2,
    maxRuns: provider?.maxRuns ?? null,
    // A record of an earlier version has no sign-in, and it has a stored key.
    auth: provider ? (provider.auth ?? "stored_key") : "automatic",
    keyPath: provider?.keyPath ?? "",
    jumpHostId: provider?.jumpHostId ?? null,
    proxyCommand: provider?.proxyCommand ?? null,
    aws:
      kind === "aws"
        ? (provider?.aws ?? {
            startUrl: "",
            ssoRegion: "us-east-1",
            accountId: "",
            accountName: "",
            roleName: "",
            subnetId: "",
          })
        : undefined,
  };
}

/** The name of the vendor, and a number where another provider has it. */
export function freeLabel(facts: KindFacts, providers: readonly ComputeProvider[]): string {
  const name = KIND_LABELS[facts.kind];
  const used = new Set(providers.map((one) => one.label));
  for (let count = 1; ; count += 1) {
    const label = count === 1 ? name : `${name} ${count}`;
    if (!used.has(label)) return label;
  }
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
  suggestions,
}: FieldProps<string> & {
  placeholder?: string;
  first?: boolean;
  optional?: boolean;
  secret?: boolean;
  note?: ReactNode;
  /** Known values, for a field that accepts another one too. */
  suggestions?: ReadonlyArray<readonly [value: string, text: string]>;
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
        list={suggestions && `${id}-list`}
        onChange={(e) => onChange(e.target.value)}
      />
      {suggestions && (
        <datalist id={`${id}-list`}>
          {suggestions.map(([key, text]) => (
            <option key={key} value={key} label={text} />
          ))}
        </datalist>
      )}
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
  placeholder,
}: FieldProps<number> & { min?: number; max: number; placeholder?: string }) {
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
        placeholder={placeholder}
        value={value || ""}
        onChange={(e) => onChange(Number(e.target.value) || 0)}
      />
    </div>
  );
}

/** A number that the author can leave out. The lowest value is the default. */
export function OptionalNumberField({
  label,
  value,
  onChange,
  limits,
}: FieldProps<number | null | undefined> & { limits: Limits }) {
  const id = useId();
  return (
    <div className="docker-field">
      <label className="t-label" htmlFor={id}>
        {`${label} (${limits.min} to ${limits.max})`}
        <span className="docker-field__optional"> (optional)</span>
      </label>
      <input
        id={id}
        className="input"
        type="number"
        min={limits.min}
        max={limits.max}
        placeholder={`Base speed, ${limits.min}`}
        value={value ?? ""}
        onChange={(e) => onChange(e.target.value ? Number(e.target.value) : null)}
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
        className="select"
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
