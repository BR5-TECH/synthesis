/**
 * The form of one compute provider (RXU-FR-FORM, RXU-FR-SECR).
 */
import { useId, useState, type FormEvent } from "react";

import type {
  ComputeProvider,
  ComputeProviderInput,
  DestroyWhen,
  ProviderKind,
} from "../../types/compute";
import { DESTROY_WHEN } from "./computeText";
import { ServerTypeField } from "./ServerTypeField";

interface ProviderFormProps {
  kind: ProviderKind;
  /** The record that is edited. Absent for a new one. */
  provider?: ComputeProvider;
  busy: boolean;
  error: string | null;
  onSubmit: (input: ComputeProviderInput) => void;
  onCancel: () => void;
}

/** CPV-FR-DFLT: the values a new provider starts with. */
function initial(kind: ProviderKind, provider?: ComputeProvider): ComputeProviderInput {
  return {
    id: provider?.id,
    kind,
    label: provider?.label ?? "",
    host: provider?.host ?? "",
    port: provider?.port ?? 22,
    user: provider?.user ?? "",
    serverType: provider?.serverType || "cx33",
    location: provider?.location || "fsn1",
    image: provider?.image || "docker-ce",
    destroyWhen: provider?.destroyWhen ?? "merged",
    idleTimeoutMinutes: provider?.idleTimeoutMinutes ?? 30,
    maxLifetimeMinutes: provider?.maxLifetimeMinutes ?? 480,
    maxMachines: provider?.maxMachines ?? 2,
    maxRuns: provider?.maxRuns ?? null,
    secret: "",
    passphrase: "",
  };
}

type TextKey = "label" | "host" | "user" | "location" | "image";
type NumberKey =
  | "port"
  | "idleTimeoutMinutes"
  | "maxLifetimeMinutes"
  | "maxMachines"
  | "maxRuns";

export function ProviderForm({ kind, provider, busy, error, onSubmit, onCancel }: ProviderFormProps) {
  const [input, setInput] = useState(() => initial(kind, provider));
  const id = useId();
  const ssh = kind === "ssh";

  const text = (key: TextKey, label: string, placeholder?: string, first?: boolean) => (
    <div className="docker-field">
      <label className="t-label" htmlFor={`${id}-${key}`}>
        {label}
      </label>
      <input
        id={`${id}-${key}`}
        className="input"
        autoFocus={first}
        value={input[key]}
        placeholder={placeholder}
        onChange={(e) => setInput((prev) => ({ ...prev, [key]: e.target.value }))}
      />
    </div>
  );

  const number = (key: NumberKey, label: string, max: number, placeholder?: string) => (
    <div className="docker-field">
      <label className="t-label" htmlFor={`${id}-${key}`}>
        {label}
      </label>
      <input
        id={`${id}-${key}`}
        className="input"
        type="number"
        min={1}
        max={max}
        placeholder={placeholder}
        value={input[key] || ""}
        onChange={(e) => setInput((prev) => ({ ...prev, [key]: Number(e.target.value) || 0 }))}
      />
    </div>
  );

  const stored = provider ? `Stored: ${provider.maskedHint}. Leave empty to keep it.` : undefined;

  const submit = (event: FormEvent) => {
    event.preventDefault();
    onSubmit({
      ...input,
      secret: input.secret?.trim() ? input.secret : undefined,
      passphrase: input.passphrase || undefined,
    });
  };

  return (
    <form
      className="compute-form"
      aria-label={`${provider ? "Edit" : "Add"} ${ssh ? "SSH host" : "Hetzner provider"}`}
      onSubmit={submit}
    >
      {text("label", "Label", ssh ? "Build server" : "Hetzner", true)}
      {ssh ? (
        <>
          <div className="compute-form__row">
            {text("host", "Host", "build.example.com")}
            {number("port", "Port", 65535)}
            {text("user", "User", "agent")}
          </div>
          <div className="docker-field">
            <label className="t-label" htmlFor={`${id}-secret`}>
              Private key
            </label>
            <textarea
              id={`${id}-secret`}
              className="textarea input--mono compute-form__key"
              rows={4}
              spellCheck={false}
              value={input.secret}
              placeholder={stored ?? "-----BEGIN OPENSSH PRIVATE KEY-----"}
              onChange={(e) => setInput((prev) => ({ ...prev, secret: e.target.value }))}
            />
          </div>
          <div className="docker-field">
            <label className="t-label" htmlFor={`${id}-passphrase`}>
              Passphrase <span className="docker-field__optional">(optional)</span>
            </label>
            <input
              id={`${id}-passphrase`}
              className="input"
              type="password"
              autoComplete="off"
              value={input.passphrase}
              onChange={(e) => setInput((prev) => ({ ...prev, passphrase: e.target.value }))}
            />
          </div>
        </>
      ) : (
        <>
          <div className="docker-field">
            <label className="t-label" htmlFor={`${id}-secret`}>
              API token
            </label>
            <input
              id={`${id}-secret`}
              className="input input--mono"
              type="password"
              autoComplete="off"
              value={input.secret}
              placeholder={stored}
              onChange={(e) => setInput((prev) => ({ ...prev, secret: e.target.value }))}
            />
          </div>
          <div className="compute-form__row">
            {text("location", "Location")}
            {text("image", "Image")}
          </div>
          <ServerTypeField
            kind={kind}
            providerId={provider?.id ?? null}
            secret={input.secret ?? ""}
            location={input.location}
            value={input.serverType}
            onChange={(serverType) => setInput((prev) => ({ ...prev, serverType }))}
          />
          <div className="docker-field">
            <label className="t-label" htmlFor={`${id}-destroy-when`}>
              Destroy the VM
            </label>
            <select
              id={`${id}-destroy-when`}
              className="input"
              value={input.destroyWhen}
              aria-describedby={`${id}-destroy-note`}
              onChange={(e) =>
                setInput((prev) => ({ ...prev, destroyWhen: e.target.value as DestroyWhen }))
              }
            >
              {DESTROY_WHEN.map(([value, text]) => (
                <option key={value} value={value}>
                  {text}
                </option>
              ))}
            </select>
            <p className="t-ui-xs" id={`${id}-destroy-note`}>
              The idle timeout and the maximum lifetime apply with each choice. A VM that has no
              turn ends after the idle timeout, also while a pull request waits.
            </p>
          </div>
        </>
      )}
      {/* RXU-FR-FORM: a host that the author has costs nothing here and does not end. */}
      {ssh ? (
        <div className="compute-form__row">
          {number("maxRuns", "Runs at one time (optional)", 99, "No limit")}
        </div>
      ) : (
      <div className="compute-form__row">
        {number("idleTimeoutMinutes", "Idle timeout (minutes)", 1440)}
        {number("maxLifetimeMinutes", "Maximum lifetime (minutes)", 1440)}
        {number("maxMachines", "Maximum VMs", 20)}
      </div>
      )}
      {error && (
        <p className="docker-alert" role="alert">
          {error}
        </p>
      )}
      <div className="docker-actions">
        <button type="submit" className="btn btn--primary" disabled={busy || !input.label.trim()}>
          Save
        </button>
        <button type="button" className="btn btn--ghost" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </form>
  );
}
