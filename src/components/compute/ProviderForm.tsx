/**
 * The form of one compute provider (RXU-FR-FORM, RXU-FR-BNKL, RXU-FR-SECR).
 */
import { useCallback, useState, type FormEvent } from "react";

import type {
  ComputeProvider,
  ComputeProviderInput,
  DestroyWhen,
  ProviderKind,
} from "../../types/compute";
import { AwsFields } from "./AwsFields";
import { DESTROY_WHEN } from "./computeText";
import {
  initialInput,
  NumberField,
  SelectField,
  TextField,
  type KindFieldsProps,
  type Patch,
} from "./formFields";
import { HetznerFields } from "./HetznerFields";
import { SshFields } from "./SshFields";

interface ProviderFormProps {
  kind: ProviderKind;
  /** The record that is edited. Absent for a new one. */
  provider?: ComputeProvider;
  busy: boolean;
  error: string | null;
  onSubmit: (input: ComputeProviderInput) => void;
  onCancel: () => void;
}

const FIELDS: Record<ProviderKind, (props: KindFieldsProps) => React.ReactNode> = {
  ssh: SshFields,
  hetzner: HetznerFields,
  aws: AwsFields,
};
const TITLES: Record<ProviderKind, [name: string, label: string]> = {
  ssh: ["SSH host", "Build server"],
  hetzner: ["Hetzner provider", "Hetzner"],
  aws: ["AWS provider", "AWS"],
};

export function ProviderForm({ kind, provider, busy, error, onSubmit, onCancel }: ProviderFormProps) {
  const [input, setInput] = useState(() => initialInput(kind, provider));
  const patch: Patch = useCallback(
    (change) =>
      setInput((prev) => ({ ...prev, ...(typeof change === "function" ? change(prev) : change) })),
    [],
  );
  const Fields = FIELDS[kind];
  const [name, example] = TITLES[kind];
  // RXU-FR-EWSH: a new AWS provider needs a sign-in, and each one a role.
  const ready =
    kind !== "aws" ||
    (Boolean(input.signInId || provider) && Boolean(input.aws?.accountId && input.aws.roleName));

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
      aria-label={`${provider ? "Edit" : "Add"} ${name}`}
      onSubmit={submit}
    >
      <TextField
        label="Label"
        first
        value={input.label}
        placeholder={example}
        onChange={(label) => patch({ label })}
      />
      <Fields input={input} patch={patch} provider={provider} />
      {kind !== "ssh" && (
        <SelectField
          label="Destroy the VM"
          value={input.destroyWhen}
          options={DESTROY_WHEN}
          note="The idle timeout and the maximum lifetime apply with each choice. A VM that has no turn ends after the idle timeout, also while a pull request waits."
          onChange={(destroyWhen) => patch({ destroyWhen: destroyWhen as DestroyWhen })}
        />
      )}
      <div className="compute-form__row">
        <NumberField
          label="Idle timeout (minutes)"
          value={input.idleTimeoutMinutes}
          max={1440}
          onChange={(idleTimeoutMinutes) => patch({ idleTimeoutMinutes })}
        />
        <NumberField
          label="Maximum lifetime (minutes)"
          value={input.maxLifetimeMinutes}
          max={1440}
          onChange={(maxLifetimeMinutes) => patch({ maxLifetimeMinutes })}
        />
        <NumberField
          label="Maximum VMs"
          value={input.maxMachines}
          max={20}
          onChange={(maxMachines) => patch({ maxMachines })}
        />
      </div>
      {error && (
        <p className="docker-alert" role="alert">
          {error}
        </p>
      )}
      <div className="docker-actions">
        <button
          type="submit"
          className="btn btn--primary"
          disabled={busy || !input.label.trim() || !ready}
        >
          Save
        </button>
        <button type="button" className="btn btn--ghost" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </form>
  );
}
